// SPDX-License-Identifier: GPL-3.0-only
use std::hash::Hash;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Backdrop, BoundsMotion, Corners, Dp, FinitePoint, Glass, Material, Modifier,
    NodeRef, NonNegative, NonNegativeDp, Point, Presence, Stroke, Transition, Tween, Ui, constant,
};
use librehup_screens_controls::motion::{
    BAR_DOCK, CROSSFADE, GEOMETRY, PIECE_SLIDE, PRESENCE, gone_by, moving_piece,
};
use librehup_screens_controls::{Taps, pill};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{Clock, Side};

use crate::discs::Outer;
use crate::fit::MiddleFit;
use crate::icons::Icons;
use crate::metrics::{DEPTH, MARGIN, MOST_HOME_SLOTS, THICKNESS};
use crate::part::Part;
use crate::slots::slots_shown;
use crate::{
    ISLAND_GLASS_KEY, IslandGlass, ScreenEdge, TaskbarAction, TaskbarMenu, TaskbarMode,
    TaskbarSettings, TaskbarState,
};

const GLASS: Backdrop = constant!(Backdrop::glass(
    Dp::new(4.0),
    Glass {
        refraction: constant!(NonNegativeDp::try_new(Dp::new(24.0))),
        dispersion: constant!(NonNegativeDp::try_new(Dp::new(0.5))),
        rim: constant!(NonNegative::try_new(0.24)),
    },
));

const GLASS_BORDER_WIDTH: NonNegativeDp = constant!(NonNegativeDp::try_new(Dp::new(1.0)));

pub(crate) struct Island<'a, A> {
    pub theme: &'a VehicleTheme,
    pub icons: &'a Icons,
    pub menu: &'a TaskbarMenu<A>,
    pub taps: &'a Taps<TaskbarAction<A>>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Piece {
    Discs,
    LockIndicator,
    HomeSlots,
    Media,
    Status,
}

impl Piece {
    fn shows_in<A>(self, state: &TaskbarState<A>) -> bool {
        match &state.mode {
            TaskbarMode::Locked { .. } => matches!(self, Self::LockIndicator | Self::Status),
            TaskbarMode::Interactive {
                home_slots, media, ..
            } => match self {
                Self::Discs | Self::Status => true,
                Self::LockIndicator => false,
                Self::HomeSlots => !home_slots.is_empty(),
                Self::Media => media.is_some(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Place {
    Piece(Piece),
    Room,
}

const BAR_MIDDLE: [Place; 3] = [
    Place::Piece(Piece::HomeSlots),
    Place::Room,
    Place::Piece(Piece::Media),
];
const RAIL_MIDDLE: [Place; 3] = [
    Place::Room,
    Place::Piece(Piece::Media),
    Place::Piece(Piece::HomeSlots),
];

struct IslandBody {
    axis: Axis,
    outer: Outer,
    middle_places: [Place; 3],
    border_clip: Modifier,
    piece_motion: Modifier,
    docked: bool,
    enabled: bool,
}

impl<A: Clone + Eq + Hash + 'static> Island<'_, A> {
    pub(crate) fn compose(
        &self,
        ui: &mut Ui,
        state: &TaskbarState<A>,
        settings: TaskbarSettings,
        glass: IslandGlass,
    ) {
        let edge = settings.screen_edge();
        let docked = edge.docks(state.mode.dock());
        let (axis, outer, middle_places) = match edge {
            ScreenEdge::Bottom => match settings.driver_side {
                Side::Left => (Axis::Horizontal, Outer::Start, BAR_MIDDLE),
                Side::Right => (Axis::Horizontal, Outer::End, reversed(BAR_MIDDLE)),
            },
            ScreenEdge::Left | ScreenEdge::Right => (Axis::Vertical, Outer::End, RAIL_MIDDLE),
        };
        let (margin, breadth, corners) = if docked {
            (Dp::ZERO, THICKNESS, Corners::all(Dp::ZERO))
        } else {
            (MARGIN, DEPTH, Corners::all(pill(THICKNESS)))
        };
        let island = Modifier::new()
            .weight(1.0)
            .then(across(axis, THICKNESS))
            .tag(Part::Island.tag())
            .material(self.glass(docked), corners);
        let reach = fill(axis)
            .then(across(axis, breadth))
            .align_items(Align::Center)
            .transition(entering_from(edge, glass));
        let piece_motion = Modifier::new().transition(piece_transition(edge, glass));
        let border_clip = match island_transition(edge, glass) {
            Some(transition) => filling().clip(corners).transition(transition),
            None => filling().clip(corners),
        };
        let compose_island = |ui: &mut Ui, enabled: bool| {
            self.compose_island_body(
                ui,
                IslandBody {
                    axis,
                    outer,
                    middle_places,
                    border_clip: border_clip.clone(),
                    piece_motion: piece_motion.clone(),
                    docked,
                    enabled,
                },
                state,
                settings,
            );
        };
        let end_spacer = |ui: &mut Ui| match axis {
            Axis::Horizontal => ui.spacer(margin, Dp::ZERO, Modifier::new()),
            Axis::Vertical => ui.spacer(Dp::ZERO, margin, Modifier::new()),
        };
        ui.layout(axis, reach, |ui| {
            end_spacer(ui);
            match glass {
                IslandGlass::Own => {
                    let own = if edge == ScreenEdge::Bottom {
                        island.transition(Transition::new(BAR_DOCK))
                    } else {
                        island
                    };
                    ui.stack(own, |ui| compose_island(ui, true));
                }
                IslandGlass::Shared | IslandGlass::HandedOff | IslandGlass::Returning { .. } => {
                    if let Some(transition) = shared_glass_transition(glass) {
                        let shared = island.transition(transition);
                        ui.shared(ISLAND_GLASS_KEY, shared, |ui| {
                            let enabled = !matches!(glass, IslandGlass::Returning { .. });
                            compose_island(ui, enabled);
                        });
                    }
                }
            }
            end_spacer(ui);
        });
    }

    fn compose_island_body(
        &self,
        ui: &mut Ui,
        body: IslandBody,
        state: &TaskbarState<A>,
        settings: TaskbarSettings,
    ) {
        let IslandBody {
            axis,
            outer,
            middle_places,
            border_clip,
            piece_motion,
            docked,
            enabled,
        } = body;
        let (island_room, driver_end, status_end) =
            (NodeRef::new(), NodeRef::new(), NodeRef::new());
        let fit = middle_fit(axis, (&island_room, &driver_end, &status_end), state);
        ui.stack(border_clip, |ui| {
            if docked {
                let hairline = Modifier::new()
                    .fill_max_width()
                    .height(GLASS_BORDER_WIDTH.get())
                    .transition(top_border_transition());
                ui.key(Part::TopBorder, hairline, |ui| {
                    ui.space(
                        Modifier::new()
                            .fill_max_width()
                            .height(GLASS_BORDER_WIDTH.get())
                            .background(self.theme.colors.glass_border)
                            .tag(Part::TopBorder.tag()),
                    );
                });
            }
        });
        ui.spacer(Dp::ZERO, Dp::ZERO, filling().node_ref(&island_room));
        let pieces = filling().align_items(Align::Center).enabled(enabled);
        let compose_driver = |ui: &mut Ui| {
            let piece = match state.mode {
                TaskbarMode::Interactive { .. } => Piece::Discs,
                TaskbarMode::Locked { .. } => Piece::LockIndicator,
            };
            ui.key(piece, piece_motion.clone().node_ref(&driver_end), |ui| {
                self.compose_piece(ui, piece, (axis, outer), state, settings, &fit);
            });
        };
        let compose_status = |ui: &mut Ui| {
            ui.key(
                Piece::Status,
                piece_motion.clone().node_ref(&status_end),
                |ui| {
                    self.compose_piece(ui, Piece::Status, (axis, outer), state, settings, &fit);
                },
            );
        };
        let compose_middle = |ui: &mut Ui| {
            let middle = Modifier::new()
                .weight(1.0)
                .then(across(axis, THICKNESS))
                .align_items(Align::Center);
            ui.layout(axis, middle, |ui| {
                for place in middle_places {
                    match place {
                        Place::Room => ui.space(Modifier::new()),
                        Place::Piece(piece) if piece.shows_in(state) => {
                            let motion = match piece {
                                Piece::HomeSlots => {
                                    piece_motion.clone().shown_when(fit.has_slots())
                                }
                                Piece::Media => piece_motion.clone().shown_when(fit.show_media()),
                                _ => piece_motion.clone(),
                            };
                            ui.key(piece, motion, |ui| {
                                self.compose_piece(ui, piece, (axis, outer), state, settings, &fit);
                            });
                        }
                        Place::Piece(_) => {}
                    }
                }
            });
        };
        ui.layout(axis, pieces, |ui| match outer {
            Outer::Start => {
                compose_driver(ui);
                compose_middle(ui);
                compose_status(ui);
            }
            Outer::End => {
                compose_status(ui);
                compose_middle(ui);
                compose_driver(ui);
            }
        });
    }

    fn compose_piece(
        &self,
        ui: &mut Ui,
        piece: Piece,
        (axis, outer): (Axis, Outer),
        state: &TaskbarState<A>,
        settings: TaskbarSettings,
        fit: &MiddleFit,
    ) {
        match (piece, &state.mode) {
            (Piece::Discs, TaskbarMode::Interactive { back, launcher, .. }) => {
                self.compose_discs(ui, axis, outer, *back, *launcher);
            }
            (Piece::LockIndicator, TaskbarMode::Locked { label }) => {
                self.compose_lock_indicator(ui, axis, outer, label);
            }
            (Piece::HomeSlots, TaskbarMode::Interactive { home_slots, .. }) => {
                let away = settings.screen_edge().piece_away();
                self.compose_home_slots(ui, (axis, outer), home_slots, away, fit);
            }
            (
                Piece::Media,
                TaskbarMode::Interactive {
                    media: Some(playing),
                    ..
                },
            ) => {
                self.compose_media_well(ui, axis, playing, fit);
            }
            (Piece::Status, _) => {
                let clock = settings.show_clock.then_some(Clock {
                    time: state.time,
                    hour_cycle: settings.hour_cycle,
                });
                self.compose_status(ui, axis, clock, state.device);
            }
            (Piece::Discs | Piece::LockIndicator | Piece::HomeSlots | Piece::Media, _) => {}
        }
    }

    fn glass(&self, docked: bool) -> Material {
        let colors = self.theme.colors;
        let glass = Material::new(colors.glass).backdrop(GLASS);
        let glass = if docked {
            glass
        } else {
            glass.border(Stroke::solid(colors.glass_border, GLASS_BORDER_WIDTH))
        };
        self.theme.elevation().floating(glass)
    }
}

fn entering_from(edge: ScreenEdge, glass: IslandGlass) -> Transition {
    let beyond = Presence::default().slide(edge.bar_away());
    match (edge, glass) {
        (ScreenEdge::Bottom, IslandGlass::Own) => Transition::new(BAR_DOCK).enter(beyond),
        _ => Transition {
            bounds: BoundsMotion::Instant,
            ..Transition::new(GEOMETRY).enter(beyond)
        },
    }
}

fn shared_glass_transition(glass: IslandGlass) -> Option<Transition> {
    match glass {
        IslandGlass::Shared => Some(Transition::new(BAR_DOCK)),
        IslandGlass::Returning { motion, .. } => Some(Transition::new(motion)),
        IslandGlass::Own | IslandGlass::HandedOff => None,
    }
}

fn island_transition(edge: ScreenEdge, glass: IslandGlass) -> Option<Transition> {
    match glass {
        IslandGlass::Own if edge == ScreenEdge::Bottom => Some(Transition::new(BAR_DOCK)),
        IslandGlass::Own => None,
        _ => shared_glass_transition(glass),
    }
}

fn top_border_transition() -> Transition {
    Transition::new(BAR_DOCK)
        .enter(Presence::fade())
        .exit(Presence::fade())
}

fn piece_transition(edge: ScreenEdge, glass: IslandGlass) -> Transition {
    let away = edge.piece_away();
    match glass {
        IslandGlass::Returning { content_after, .. } => {
            let enter = Tween {
                delay: content_after,
                ..CROSSFADE
            };
            let gone = gone_by(away);
            Transition {
                bounds: BoundsMotion::Instant,
                ..Transition::new(enter).enter(gone).exit_with(gone, PRESENCE)
            }
        }
        IslandGlass::Own | IslandGlass::Shared | IslandGlass::HandedOff => match edge {
            ScreenEdge::Bottom => {
                let gone = gone_by(away);
                Transition::new(BAR_DOCK)
                    .enter(gone)
                    .exit_with(gone, PRESENCE)
            }
            ScreenEdge::Left | ScreenEdge::Right => moving_piece(away),
        },
    }
}

impl ScreenEdge {
    const fn bar_away(self) -> FinitePoint {
        match self {
            Self::Bottom => constant!(FinitePoint::try_new(Point::new(Dp::ZERO, DEPTH))),
            Self::Left => constant!(FinitePoint::try_new(Point::new(
                Dp::new(-DEPTH.get()),
                Dp::ZERO
            ))),
            Self::Right => constant!(FinitePoint::try_new(Point::new(DEPTH, Dp::ZERO))),
        }
    }

    pub(crate) const fn piece_away(self) -> FinitePoint {
        match self {
            Self::Bottom => constant!(FinitePoint::try_new(Point::new(Dp::ZERO, PIECE_SLIDE))),
            Self::Left => constant!(FinitePoint::try_new(Point::new(
                Dp::new(-PIECE_SLIDE.get()),
                Dp::ZERO
            ))),
            Self::Right => constant!(FinitePoint::try_new(Point::new(PIECE_SLIDE, Dp::ZERO))),
        }
    }
}

fn middle_fit<A>(
    axis: Axis,
    (island, driver, status): (&NodeRef, &NodeRef, &NodeRef),
    state: &TaskbarState<A>,
) -> MiddleFit {
    let span = |node: &NodeRef| match axis {
        Axis::Horizontal => node.width(),
        Axis::Vertical => node.height(),
    };
    let available = span(island)
        .zip(&span(driver))
        .zip(&span(status))
        .map(|((island, driver), status)| (island - driver - status).max(Dp::ZERO));
    let (slot_count, has_media) = match &state.mode {
        TaskbarMode::Interactive {
            home_slots, media, ..
        } => (
            slots_shown(home_slots, MOST_HOME_SLOTS).len(),
            media.is_some(),
        ),
        TaskbarMode::Locked { .. } => (0, false),
    };
    MiddleFit::new(axis, &available, slot_count, has_media)
}

fn reversed<const N: usize>(mut places: [Place; N]) -> [Place; N] {
    places.reverse();
    places
}

fn fill(axis: Axis) -> Modifier {
    match axis {
        Axis::Horizontal => Modifier::new().fill_max_width(),
        Axis::Vertical => Modifier::new().fill_max_height(),
    }
}

pub(crate) fn across(axis: Axis, breadth: Dp) -> Modifier {
    match axis {
        Axis::Horizontal => Modifier::new().height(breadth),
        Axis::Vertical => Modifier::new().width(breadth),
    }
}

pub(crate) fn sized(axis: Axis, length: Dp, breadth: Dp) -> Modifier {
    match axis {
        Axis::Horizontal => Modifier::new().size(length, breadth),
        Axis::Vertical => Modifier::new().size(breadth, length),
    }
}

pub(crate) fn filling() -> Modifier {
    Modifier::new().fill_max_width().fill_max_height()
}

pub(crate) fn padding_along(axis: Axis, inset: Dp) -> Modifier {
    match axis {
        Axis::Horizontal => Modifier::new().padding_xy(inset, Dp::ZERO),
        Axis::Vertical => Modifier::new().padding_xy(Dp::ZERO, inset),
    }
}
