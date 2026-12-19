// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::platform::LAYOUT_DIRECTION;
use lavashell_core::prelude::{Align, Dp, Insets, LayoutDirection, Modifier, Ui};
use librehup_screens_controls::{compose_icon, compose_text};
use librehup_settings_core::HourCycle;

use crate::action::DeviceAction;
use crate::controls::{
    ButtonAction, Device, DiscButton, DiscFace, IconButton, compose_disc_button,
};
use crate::copy;
use crate::metrics::{
    HEADER, HEADER_BUTTONS_GAP, HEADER_BUTTONS_SHIFT, HEADER_HORIZONTAL, HEADER_ICON, MESSAGE_TOP,
    PANEL_HORIZONTAL, STATUS_ICON_GAP, TITLE_TOP,
};
use crate::part::Part;
use crate::presentation::{Presentation, Status};
use crate::state::Connection;

impl Device<'_> {
    pub(crate) fn compose_header(
        &self,
        ui: &mut Ui,
        connection: &Connection,
        presentation: &Presentation<'_>,
        hour_cycle: HourCycle,
    ) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let header = Modifier::new()
            .fill_max_width()
            .padding_xy(PANEL_HORIZONTAL + HEADER_HORIZONTAL, Dp::ZERO);
        ui.column(header, |ui| {
            let top = Modifier::new()
                .fill_max_width()
                .height(HEADER)
                .align_items(Align::Center);
            ui.row(top, |ui| {
                self.compose_status(ui, presentation.status, hour_cycle);
                let shift = match ui.local(&LAYOUT_DIRECTION) {
                    LayoutDirection::LeftToRight => HEADER_BUTTONS_SHIFT,
                    LayoutDirection::RightToLeft => Dp::ZERO - HEADER_BUTTONS_SHIFT,
                };
                let buttons = Modifier::new()
                    .offset(shift, Dp::ZERO)
                    .gap(HEADER_BUTTONS_GAP);
                ui.row(buttons, |ui| {
                    if presentation.refresh.is_some() {
                        let refresh = IconButton {
                            action: ButtonAction::RefreshVehicles,
                            icon: HEADER_ICON,
                            disc: self.theme.spacing.touch,
                            face: DiscFace::Filled(colors.surface_container_highest),
                            ink: colors.on_surface_variant,
                        };
                        self.compose_icon_button(ui, refresh);
                    }
                    self.compose_settings_button(ui);
                    self.compose_diagnostics_button(ui);
                });
            });
            let below = |top| {
                Modifier::new().insets(Insets {
                    top,
                    ..Insets::default()
                })
            };
            let title = copy::title(self.words, connection);
            let title_style = typography.display_small;
            compose_text(ui, title, title_style, colors.on_surface, below(TITLE_TOP));
            let message = copy::message(self.words, connection);
            let message_style = typography.body_medium;
            let color = colors.on_surface_variant;
            compose_text(ui, message, message_style, color, below(MESSAGE_TOP));
            if matches!(connection, Connection::NotConnected(_)) {
                self.compose_about_link(ui);
            }
        });
    }

    fn compose_settings_button(&self, ui: &mut Ui) {
        let colors = self.theme.colors;
        compose_disc_button(
            ui,
            DiscButton {
                glyph: self.icons.settings,
                tag: Part::SettingsOpen.tag(),
                name: self.words.settings_title,
                icon: HEADER_ICON,
                disc: self.theme.spacing.touch,
                face: DiscFace::Filled(colors.surface_container_highest),
                ink: colors.on_surface_variant,
            },
            self.taps.on(DeviceAction::OpenSettings),
        );
    }

    fn compose_status(&self, ui: &mut Ui, status: Status, hour_cycle: HourCycle) {
        let colors = self.theme.colors;
        let (mark, color) = match status {
            Status::AppName => (None, colors.on_surface_variant),
            Status::Step { .. } => (None, colors.primary),
            Status::Since(_) => (Some(self.icons.clock), colors.primary),
            Status::NotConnected => (Some(self.icons.alert), colors.error),
        };
        let label = Modifier::new()
            .weight(1.0)
            .align_items(Align::Center)
            .gap(STATUS_ICON_GAP);
        ui.row(label, |ui| {
            if let Some(mark) = mark {
                compose_icon(ui, mark, HEADER_ICON, color, Modifier::new());
            }
            let text = copy::status_label(self.words, status, hour_cycle);
            let style = self.theme.typography.label_medium;
            compose_text(ui, text, style, color, Modifier::new());
        });
    }
}
