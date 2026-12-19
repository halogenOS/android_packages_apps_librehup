// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod docking;
mod hosted_fields;
mod look;

use std::cell::Cell;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::platform::KEYBOARD_PREFERENCES;
use lavashell_core::prelude::{
    AnimationError, Axis, Dp, KeyboardPreferences, Modifier, NonNegativeDp, NumberError, Size,
    State, Ui, VIEWPORT, Viewport,
};
use lavashell_keyboard::{
    IslandReturn, KEYBOARD_STYLE, Keyboard, KeyboardSettings, Layout, Placement, Target, UiKeyboard,
};
use librehup_hosted_windows::ShownField;
use librehup_language::Language;
use librehup_screens_controls::whole;
use librehup_screens_taskbar::{ISLAND_GLASS_KEY, IslandGlass, ScreenEdge, TaskbarDock};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{KeyboardPosition, KeyboardSettings as ChosenKeyboard};
use librehup_shell_model::{HostedApp, ShellWindow};
use librehup_vehicle_apps::DriverSide;

use docking::{Docking, pinched_position};
pub use hosted_fields::FieldRequests;
use hosted_fields::HostedFields;
pub(crate) use hosted_fields::WindowPresence;

const CLOSING_ISLAND_KEY: &str = "taskbar-island-closing";

pub(crate) type PositionRequests = Rc<dyn Fn(KeyboardPosition)>;

pub(crate) struct VehicleKeyboard {
    own_fields: Keyboard,
    hosted_fields: Keyboard,
    hosted: HostedFields,
    chosen: State<ChosenKeyboard>,
    shown: State<KeyboardSettings>,
    layout: State<&'static Layout>,
    docking: Rc<Docking>,
    panel_height: Cell<NonNegativeDp>,
}

impl VehicleKeyboard {
    pub(crate) fn new(
        chosen: ChosenKeyboard,
        language: Language,
        screen_height: Dp,
        requests: FieldRequests,
        positions: &PositionRequests,
    ) -> Result<Self, KeyboardError> {
        let panel_height = look::panel_height(screen_height).map_err(KeyboardError::Height)?;
        let shown = State::new(KeyboardSettings {
            layouts: look::chosen_layouts(&chosen),
            text: look::keyboard_text(language),
            icons: look::keyboard_icons().map_err(KeyboardError::Icons)?,
            panel_height,
        });
        let layout = State::new(look::initial_layout(&chosen).ok_or(KeyboardError::NoLayout)?);
        let docking = Rc::new(Docking::new(chosen.keyboard_position()));
        let hosted = HostedFields::new(requests);
        let made = |target: Target| {
            let keyboard = Keyboard::new(target, &shown, layout.clone(), docking.placement())?;
            let asked = Rc::clone(positions);
            keyboard.set_on_transform(move |input| {
                if let Some(position) = pinched_position(input) {
                    asked(position);
                }
            });
            Ok::<_, AnimationError>(keyboard)
        };
        Ok(Self {
            own_fields: made(Target::View).map_err(KeyboardError::Motion)?,
            hosted_fields: made(hosted.target()).map_err(KeyboardError::Motion)?,
            hosted,
            chosen: State::new(chosen),
            shown,
            layout,
            docking,
            panel_height: Cell::new(panel_height),
        })
    }

    pub(crate) fn choose(&self, chosen: ChosenKeyboard) {
        if self.chosen.peek() == chosen {
            return;
        }
        if let Some(preferred) = look::preferred_layout(&chosen) {
            self.layout.set_if_changed(preferred);
        }
        self.docking.choose(chosen.keyboard_position());
        let shown = self.shown.peek();
        (self.shown).set_if_changed(look::shown_settings(&chosen, &shown));
        self.chosen.set(chosen);
    }

    pub(crate) fn fit(&self, screen_height: Dp) -> Result<(), NumberError> {
        let panel_height = look::panel_height(screen_height)?;
        if self.panel_height.replace(panel_height) != panel_height {
            self.shown.update(|shown| shown.panel_height = panel_height);
        }
        Ok(())
    }

    pub(crate) fn arrange(&self, driver_side: DriverSide, margin: Dp) -> Result<(), NumberError> {
        self.docking.arrange(driver_side, margin)
    }

    pub(crate) fn show_field(&self, window: ShellWindow<HostedApp>, field: Option<ShownField>) {
        self.hosted.show(window, field);
    }

    pub(crate) fn follow_fields(
        &self,
        presence: impl Fn(&ShellWindow<HostedApp>) -> WindowPresence,
    ) {
        let typing_own_field = self.own_fields.session().is_some();
        self.hosted.follow(presence, typing_own_field);
        self.hosted.follow_keyboard(&self.hosted_fields);
    }

    pub(crate) fn hide(&self) {
        self.own_fields.hide();
        self.hosted_fields.hide();
    }

    pub(crate) fn hide_shown(&self) -> bool {
        let shown: Vec<&Keyboard> = [&self.own_fields, &self.hosted_fields]
            .into_iter()
            .filter(|keyboard| keyboard.session().is_some())
            .collect();
        for keyboard in &shown {
            keyboard.hide();
        }
        !shown.is_empty()
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.own_fields.shown() || self.hosted_fields.shown()
    }

    pub(crate) fn has_active_field(&self) -> bool {
        self.is_shown()
            || self.own_fields.session().is_some()
            || self.hosted_fields.session().is_some()
            || self.hosted.has_session()
    }

    pub(crate) fn rests_hidden(&self) -> bool {
        self.own_fields.rests_hidden() && self.hosted_fields.rests_hidden()
    }

    fn full_cover(&self) -> Dp {
        let below = match self.docking.placement().peek() {
            Placement::FullWidth => Dp::ZERO,
            Placement::Docked(dock) => dock.margin.get(),
        };
        self.panel_height.get().get() + below
    }

    pub(crate) fn resting_cover(&self) -> Option<Dp> {
        self.is_shown().then(|| self.full_cover())
    }

    pub(crate) fn island_glass(
        &self,
        ui: &Ui,
        edge: ScreenEdge,
        dock: TaskbarDock,
        session_locked: bool,
    ) -> Result<IslandGlass, AnimationError> {
        if !edge.shares_glass_with_keyboard() {
            return Ok(IslandGlass::Own);
        }
        if session_locked {
            return Ok(IslandGlass::Shared);
        }
        if self.is_shown() {
            return Ok(IslandGlass::HandedOff);
        }
        if self.rests_hidden() {
            return Ok(IslandGlass::Shared);
        }
        let travel = (self.full_cover() - edge.covered(dock).bottom).max(Dp::ZERO);
        let distance = NonNegativeDp::saturating(travel).map_err(AnimationError::Value)?;
        let returning = IslandReturn::new(ui, distance)?;
        Ok(IslandGlass::Returning {
            motion: returning.glass,
            content_after: returning.content_after,
        })
    }

    pub(crate) fn compose(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        edge: ScreenEdge,
        dock: TaskbarDock,
        room: Size,
        panel: Modifier,
    ) {
        let preferences = self.chosen.with(|chosen| KeyboardPreferences {
            automatic_capitals: chosen.automatic_capitals(),
            key_preview: chosen.key_preview(),
        });
        let viewport = Viewport::new(room, ui.viewport().density);
        let keyboards = [&self.own_fields, &self.hosted_fields];
        let shared_island = edge.shares_glass_with_keyboard();
        let closed = edge.covered(dock).bottom;
        let both_shown = self.own_fields.shown() && self.hosted_fields.shown();
        let own_takes_island = !both_shown || self.own_fields.session().is_some();
        ui.provide(&VIEWPORT, viewport, |ui| {
            ui.provide(&KEYBOARD_STYLE, look::keyboard_style(theme), |ui| {
                ui.provide(&KEYBOARD_PREFERENCES, preferences, |ui| {
                    ui.layout(Axis::Vertical, whole(), |ui| {
                        ui.space(Modifier::new().weight(1.0));
                        ui.stack(panel.fill_max_width(), |ui| {
                            for (index, keyboard) in keyboards.into_iter().enumerate() {
                                if shared_island {
                                    let is_own = index == 0;
                                    let key = if !both_shown || (is_own == own_takes_island) {
                                        ISLAND_GLASS_KEY
                                    } else {
                                        CLOSING_ISLAND_KEY
                                    };
                                    ui.keyboard_from(keyboard, key, closed, Modifier::new());
                                } else {
                                    ui.keyboard(keyboard, Modifier::new());
                                }
                            }
                        });
                    });
                });
            });
        });
    }
}

#[derive(Debug)]
pub enum KeyboardError {
    Icons(lavashell_lucide::Error),
    Height(NumberError),
    Motion(AnimationError),
    NoLayout,
}

impl Display for KeyboardError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Icons(_) => "cannot decode an icon of the keyboard",
            Self::Height(_) => {
                "cannot compute a valid keyboard height from the vehicle screen height"
            }
            Self::Motion(_) => "cannot set up the motion of the keyboard",
            Self::NoLayout => "cannot find any shipped keyboard layout",
        })
    }
}

impl Error for KeyboardError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Icons(error) => Some(error),
            Self::Height(error) => Some(error),
            Self::Motion(error) => Some(error),
            Self::NoLayout => None,
        }
    }
}
