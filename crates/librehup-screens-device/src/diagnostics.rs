// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Modifier, Ui};
use librehup_wireless_wait::LiveStatus;

use crate::action::DeviceAction;
use crate::controls::{
    Button, ButtonAction, ButtonSize, Device, DialogCard, DialogKind, DiscButton, DiscFace,
    Emphasis, compose_disc_button,
};
use crate::live_status::format_live_status_diagnostics;
use crate::metrics::HEADER_ICON;
use crate::part::Part;
use crate::state::{Connection, DeviceState, SafeModeStatus};

impl Device<'_> {
    pub(crate) fn compose_diagnostics_button(&self, ui: &mut Ui) {
        let colors = self.theme.colors;
        let open = self.diagnostics.action(|shown| *shown = true);
        compose_disc_button(
            ui,
            DiscButton {
                glyph: self.icons.diagnostics,
                tag: Part::DiagnosticsOpen.tag(),
                name: self.words.diagnostics_title,
                icon: HEADER_ICON,
                disc: self.theme.spacing.touch,
                face: DiscFace::Filled(colors.surface_container_highest),
                ink: colors.on_surface_variant,
            },
            open,
        );
    }

    pub(crate) fn compose_diagnostics_dialog(&self, ui: &mut Ui, state: &DeviceState) {
        let mut details = Vec::new();
        match state.safe_mode {
            SafeModeStatus::Off => {}
            SafeModeStatus::ActiveSession => {
                details.push(self.words.safe_mode_session_active.to_owned());
            }
            SafeModeStatus::Override => {
                details.push(self.words.safe_mode_active.to_owned());
            }
        }
        if state.live_status != LiveStatus::INITIAL {
            details.extend(format_live_status_diagnostics(
                self.words,
                &state.live_status,
            ));
        }
        let card = DialogCard {
            kind: DialogKind::Diagnostics,
            title: self.words.diagnostics_title,
            body: self.words.diagnostics_body,
            details: &details,
            dialog_part: Part::DiagnosticsDialog,
            close_part: Part::DiagnosticsClose,
        };
        let safe_mode_action = match state.safe_mode {
            SafeModeStatus::Override => Some(ButtonAction::ExitSafeMode),
            SafeModeStatus::Off
                if matches!(
                    state.connection,
                    Connection::NotConnected(_) | Connection::Failed { .. }
                ) =>
            {
                Some(ButtonAction::ConnectInSafeMode)
            }
            SafeModeStatus::ActiveSession | SafeModeStatus::Off => None,
        };
        self.compose_dialog_card(ui, &card, &self.diagnostics, state.system_bars, |ui| {
            let closing_share = self.diagnostics.clone();
            let mut share_logs = self.taps.on(DeviceAction::ShareLogs);
            let share = Button {
                action: ButtonAction::ShareLogs,
                emphasis: Emphasis::Filled,
                size: ButtonSize::Small,
            };
            self.compose_button_on_tap(ui, share, Modifier::new(), move || {
                closing_share.set(false);
                share_logs();
            });

            if let Some(action) = safe_mode_action {
                let closing_safe = self.diagnostics.clone();
                let mut trigger_safe = self.taps.on(action.action());
                let safe_mode = Button {
                    action,
                    emphasis: Emphasis::Tonal,
                    size: ButtonSize::Small,
                };
                self.compose_button_on_tap(ui, safe_mode, Modifier::new(), move || {
                    closing_safe.set(false);
                    trigger_safe();
                });
            }
        });
    }
}
