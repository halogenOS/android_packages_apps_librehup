// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::rc::Rc;

use lavashell_core::prelude::{Derived, Dp, Insets, NumberError, Rect, View};
use librehup_hosted_windows::WindowRole;
use librehup_screens_taskbar::{ScreenEdge, TaskbarDock};
use librehup_screens_vehicle_home::{CardFrames, CardPlace, FixedFrame, fixed_frame};
use librehup_shell_insets::{Covering, Edge, Layer, PixelWindowInsets, Shape, window_insets};
use librehup_shell_model::{AppStack, CardId, HostedApp, PageNumber, ShellWindow, WindowState};

use crate::compose::Inputs;
use crate::keyboard::{VehicleKeyboard, WindowPresence};
use crate::taskbar::layer_dock;
use crate::video::{Projection, between};
use crate::{ShellApp, VehiclePart};

pub(crate) const INCLUDED_PAGE: PageNumber = PageNumber::new(0);

pub(crate) const ACTIVITY_PAGE: PageNumber = PageNumber::new(0);

pub(crate) const TEMPLATED_APP_PAGE: PageNumber = PageNumber::new(0);

#[derive(Clone, Debug, PartialEq)]
pub struct HostedWindowFrame {
    pub window: ShellWindow<HostedApp>,
    pub role: WindowRole,
    pub frame: FixedFrame,
    pub insets: PixelWindowInsets,
    pub shown: bool,
}

pub(crate) fn hosted_window(
    windows: &WindowState<ShellApp>,
    window: ShellWindow<ShellApp>,
) -> Option<ShellWindow<HostedApp>> {
    match window {
        ShellWindow::Home(ShellApp::Hosted(app)) => {
            app.draws_own_windows().then_some(ShellWindow::Home(app))
        }
        ShellWindow::Page {
            app: ShellApp::Hosted(app),
            page,
        } => (app.draws_own_windows()).then_some(ShellWindow::Page { app, page }),
        ShellWindow::Card(card) => {
            let hosted = matches!(
                windows.app_of(&ShellWindow::Card(card.clone())),
                Some(ShellApp::Hosted(app)) if app.draws_own_windows()
            );
            hosted.then_some(ShellWindow::Card(card))
        }
        ShellWindow::Home(ShellApp::Included(_))
        | ShellWindow::Page {
            app: ShellApp::Included(_),
            ..
        } => None,
    }
}

pub(crate) fn presence(
    windows: &WindowState<ShellApp>,
    window: &ShellWindow<HostedApp>,
    unlock_overlay_shown: bool,
) -> WindowPresence {
    let window = window.clone().map_app(ShellApp::Hosted);
    if windows.is_shown(&window) && !windows.launcher_shown() && !unlock_overlay_shown {
        WindowPresence::Shown
    } else if windows.is_open(&window) {
        WindowPresence::Covered
    } else {
        WindowPresence::Closed
    }
}

pub struct HostedWindowFrames {
    inputs: Inputs,
    card_frames: Derived<CardFrames>,
    keyboard: Rc<VehicleKeyboard>,
    drawn_cards: BTreeMap<CardId, Rect>,
}

impl HostedWindowFrames {
    pub(crate) const fn new(
        inputs: Inputs,
        card_frames: Derived<CardFrames>,
        keyboard: Rc<VehicleKeyboard>,
    ) -> Self {
        Self {
            inputs,
            card_frames,
            keyboard,
            drawn_cards: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn density_dpi(&self) -> NonZeroU32 {
        self.inputs.projection.peek_with(Projection::dpi)
    }

    /// # Errors
    /// Returns an error when the insets of a window do not convert to pixels of the vehicle.
    pub fn frames_in(&mut self, drawn: &View) -> Result<Vec<HostedWindowFrame>, NumberError> {
        let frames = self.card_frames.get();
        if drawn.bounds_of(&VehiclePart::Cards.tag()).is_some() {
            self.drawn_cards = (frames.fixed())
                .filter_map(|(card, _)| Some((card.clone(), drawn.bounds_of(&card.to_string())?)))
                .collect();
        }
        let projection = self.inputs.projection.peek();
        let room = ScreenRoom {
            projection: &projection,
            edge: self.inputs.screen_edge(),
            keyboard: self.keyboard.resting_cover(),
            unlock_overlay_shown: self.inputs.unlock.is_open(),
            session_locked: self.inputs.session_locked.peek(),
            cards: CardRoom {
                place: self.inputs.card_place(),
                area: self.inputs.card_area(),
                frames: &frames,
                drawn: &self.drawn_cards,
            },
        };
        self.inputs
            .windows
            .peek_with(|windows| room.hosted_frames(windows))
    }
}

struct ScreenRoom<'a> {
    projection: &'a Projection,
    edge: ScreenEdge,
    keyboard: Option<Dp>,
    unlock_overlay_shown: bool,
    session_locked: bool,
    cards: CardRoom<'a>,
}

struct CardRoom<'a> {
    place: CardPlace,
    area: Rect,
    frames: &'a CardFrames,
    drawn: &'a BTreeMap<CardId, Rect>,
}

impl ScreenRoom<'_> {
    fn hosted_frames(
        &self,
        windows: &WindowState<ShellApp>,
    ) -> Result<Vec<HostedWindowFrame>, NumberError> {
        let home_coverings = self.coverings(layer_dock(Layer::Home));
        let app_coverings = self.coverings(layer_dock(Layer::Apps));
        let density = self.projection.density();
        let shown = self.projection.shown();
        let page_frame = hosted_page_frame(self.projection);
        let covered_by_gate = self.unlock_overlay_shown || self.session_locked;
        let home_shown = windows.shows_home() && !windows.launcher_shown() && !covered_by_gate;
        let framed = |window, role, frame, rect: Rect, layer, coverings: &[Covering], shown| {
            let insets = window_insets(rect, layer, coverings).in_pixels(density)?;
            Ok(HostedWindowFrame {
                window,
                role,
                frame,
                insets,
                shown,
            })
        };
        let home = (windows.home()).and_then(|home| {
            let window = hosted_window(windows, ShellWindow::Home(home.app().clone()))?;
            let frame = page_frame?;
            Some(framed(
                window,
                WindowRole::Home,
                frame,
                shown,
                Layer::Home,
                &home_coverings,
                home_shown,
            ))
        });
        let cards = self.cards.frames.fixed().filter_map(|(card, frame)| {
            let rect = *self.cards.drawn.get(card)?;
            let window = hosted_window(windows, ShellWindow::Card(card.clone()))?;
            let role = WindowRole::Card(card.name().clone());
            Some(framed(
                window,
                role,
                *frame,
                rect,
                Layer::Cards,
                &home_coverings,
                home_shown,
            ))
        });
        let pages = (windows.stacks_from_bottom().iter())
            .flat_map(AppStack::pages_from_bottom)
            .filter_map(|page| {
                let window = hosted_window(windows, page.window())?;
                let role = WindowRole::App(page.name().cloned());
                let on_top = windows.is_shown(&page.window()) && !covered_by_gate;
                Some(framed(
                    window,
                    role,
                    page_frame?,
                    shown,
                    Layer::Apps,
                    &app_coverings,
                    on_top,
                ))
            });
        home.into_iter().chain(cards).chain(pages).collect()
    }

    fn coverings(&self, dock: TaskbarDock) -> Vec<Covering> {
        let projection = self.projection;
        let (shown, content) = (projection.shown(), projection.content());
        let promised = promised_content(projection);
        let vehicle_edges = EDGES.into_iter().map(|edge| Covering {
            layer: Layer::Vehicle,
            shape: Shape::AlongEdge(edge),
            now: strip(shown, between(shown, content), edge),
            at_most: strip(shown, between(shown, promised), edge),
        });
        let vehicle_ui = projection.vehicle_ui().map(|part| Covering {
            layer: Layer::Vehicle,
            shape: Shape::Cutout,
            now: Some(part),
            at_most: Some(part),
        });
        let hides_bottom_taskbar =
            self.edge.shares_glass_with_keyboard() && self.keyboard.is_some();
        let taskbar = EDGES.into_iter().filter_map(|edge| {
            let bar = strip(content, self.edge.covered(dock), edge)?;
            let taskbar_shown = !(hides_bottom_taskbar && edge == Edge::Bottom);
            Some(Covering {
                layer: Layer::Chrome,
                shape: Shape::AlongEdge(edge),
                now: taskbar_shown.then_some(bar),
                at_most: Some(bar),
            })
        });
        let cards = self.cards.place.edge().map(|edge| Covering {
            layer: Layer::Cards,
            shape: Shape::AlongEdge(edge),
            now: (self.cards.frames.iter().next().is_some()).then_some(self.cards.area),
            at_most: Some(self.cards.area),
        });
        let keyboard = self.keyboard.and_then(|height| {
            let keyboard_room = Insets {
                bottom: height,
                ..Insets::default()
            };
            let room = content.inset(self.edge.keyboard_insets());
            strip(room, keyboard_room, Edge::Bottom).map(|panel| Covering {
                layer: Layer::Keyboard,
                shape: Shape::AlongEdge(Edge::Bottom),
                now: Some(panel),
                at_most: None,
            })
        });
        vehicle_edges
            .chain(vehicle_ui)
            .chain(taskbar)
            .chain(cards)
            .chain(keyboard)
            .collect()
    }
}

const EDGES: [Edge; 4] = [Edge::Top, Edge::Right, Edge::Bottom, Edge::Left];

fn promised_content(projection: &Projection) -> Rect {
    projection
        .stable_content()
        .unwrap_or_else(|| projection.content())
}

fn strip(rect: Rect, insets: Insets, edge: Edge) -> Option<Rect> {
    let strip = match edge {
        Edge::Top => Rect::new(rect.x, rect.y, rect.width, insets.top),
        Edge::Right => Rect::new(
            rect.x + rect.width - insets.right,
            rect.y,
            insets.right,
            rect.height,
        ),
        Edge::Bottom => Rect::new(
            rect.x,
            rect.y + rect.height - insets.bottom,
            rect.width,
            insets.bottom,
        ),
        Edge::Left => Rect::new(rect.x, rect.y, insets.left, rect.height),
    };
    (strip.width > Dp::ZERO && strip.height > Dp::ZERO).then_some(strip)
}

pub(crate) fn hosted_page_frame(projection: &Projection) -> Option<FixedFrame> {
    fixed_frame(projection.shown().size(), projection.density())
}
