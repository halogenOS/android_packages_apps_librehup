// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod about;
mod action;
mod action_bar;
mod app_access;
mod app_icons;
mod app_search;
mod controls;
mod copy;
mod diagnostics;
mod error;
mod header;
mod icons;
mod live_status;
mod metrics;
mod overview;
mod panel;
mod part;
mod presentation;
mod rows;
mod settings;
mod state;
mod words;

pub use action::DeviceAction;
pub use error::DeviceScreenError;
use lavashell_components::UiExt;
use lavashell_core::prelude::{INTERACTION_STYLE, Insets, Keyframes, Modifier, Radians, State, Ui};
use librehup_screens_controls::{Taps, whole};
use librehup_screens_theme::DeviceTheme;
pub use librehup_wireless_wait::LiveStatus;
pub use settings::SettingsScreen;
pub use state::{
    AppAccessStatus, AutomaticStart, Connecting, Connection, ConnectionStart, DeviceState,
    IdleSurroundings, ManagedAppsState, NearbyDevicesAsk, SafeModeStatus, SecuritySettingsStatus,
    UsbApproval, VehicleCertificate,
};

use controls::Device;
use icons::Icons;
use metrics::{SCREEN_BOTTOM, SCREEN_TOP};
use presentation::Presentation;
use words::Words;

pub struct DeviceScreen {
    icons: Icons,
    loader_turn: Keyframes<Radians>,
    about: State<bool>,
    diagnostics: State<bool>,
}

impl DeviceScreen {
    /// # Errors
    /// Returns an error when the icons of the screen cannot be decoded, or when the turn of the
    /// loader is not a valid animation.
    pub fn new() -> Result<Self, DeviceScreenError> {
        let icons = Icons::decode().map_err(DeviceScreenError::DecodeIcons)?;
        let loader_turn = overview::loader_turn().map_err(DeviceScreenError::LoaderTurn)?;
        Ok(Self {
            icons,
            loader_turn,
            about: State::new(false),
            diagnostics: State::new(false),
        })
    }

    #[must_use]
    pub fn has_open_dialog(&self) -> bool {
        self.diagnostics.get() || self.about.get()
    }

    pub fn dismiss_open_dialog(&self) {
        if self.diagnostics.get() {
            self.diagnostics.set(false);
        } else if self.about.get() {
            self.about.set(false);
        }
    }

    pub fn compose(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        state: &DeviceState,
        taps: &Taps<DeviceAction>,
    ) {
        let device = Device {
            theme,
            icons: &self.icons,
            loader_turn: &self.loader_turn,
            taps,
            words: Words::of(state.language),
            about: self.about.clone(),
            diagnostics: self.diagnostics.clone(),
        };
        let presentation = Presentation::of(&state.connection, &state.live_status);
        let page = theme.spacing.page;
        let screen = Modifier::new()
            .fill_max_width()
            .fill_max_height()
            .background(theme.colors.surface)
            .insets(state.system_bars)
            .insets(Insets {
                top: SCREEN_TOP,
                right: page,
                bottom: SCREEN_BOTTOM,
                left: page,
            })
            .gap(theme.spacing.gap);
        ui.provide(&INTERACTION_STYLE, theme.interaction_style(), |ui| {
            ui.stack(whole(), |ui| {
                ui.column(screen, |ui| {
                    device.compose_panel(ui, state, &presentation);
                    device.compose_action_bar(ui, presentation.actions);
                });
                if !matches!(state.connection, Connection::NotConnected(_)) {
                    device.about.set_if_changed(false);
                }
                device.compose_about_dialog(ui, state.system_bars);
                device.compose_diagnostics_dialog(ui, state);
            });
        });
    }
}

#[cfg(test)]
mod tests;
