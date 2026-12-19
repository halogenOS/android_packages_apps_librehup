// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::{LazyItems, UiExt};
use lavashell_core::prelude::{Align, Dp, Modifier, Ui};
use librehup_screens_controls::{compose_text, whole};
use librehup_templated_apps::{
    Loadable, LongMessageTemplate, MediaPlaybackTemplate, MessageBody, MessageTemplate,
    PaneTemplate,
};

use crate::draw::{ActionLook, Draw, IconRole};
use crate::metrics::LARGE_ROW_IMAGE;

impl Draw<'_> {
    pub(super) fn pane_template(&self, ui: &mut Ui, pane: &PaneTemplate) {
        self.header(ui, &pane.header, pane.action_strip.as_ref());
        match &pane.pane {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(content) => self.pane(ui, content),
        }
    }

    pub(super) fn message_template(&self, ui: &mut Ui, message: &MessageTemplate) {
        self.header(ui, &message.header, message.action_strip.as_ref());
        match &message.body {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(body) => self.message_body(ui, body),
        }
        self.centered_actions(ui, &message.actions);
    }

    fn message_body(&self, ui: &mut Ui, body: &MessageBody) {
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        let column = (Modifier::new().fill_max_width().weight(1.0))
            .gap(spacing.gap)
            .align_items(Align::Center);
        ui.column(column, |ui| {
            ui.space(Modifier::new());
            if let Some(icon) = &body.icon {
                self.icon(
                    ui,
                    icon,
                    LARGE_ROW_IMAGE,
                    IconRole::Picture,
                    colors.surface,
                    colors.on_surface,
                );
            }
            let (style, ink) = (typography.title_medium, colors.on_surface);
            compose_text(ui, body.message.clone(), style, ink, Modifier::new());
            if let Some(debug) = &body.debug_message {
                let (style, ink) = (typography.body_medium, colors.on_surface_variant);
                compose_text(ui, debug.clone(), style, ink, Modifier::new());
            }
            ui.space(Modifier::new());
        });
    }

    fn centered_actions(&self, ui: &mut Ui, actions: &[librehup_templated_apps::Action]) {
        let row = Modifier::new().fill_max_width().align_items(Align::Center);
        ui.row(row, |ui| {
            ui.space(Modifier::new());
            self.actions(ui, actions, ActionLook::Body);
            ui.space(Modifier::new());
        });
    }

    pub(super) fn long_message_template(&self, ui: &mut Ui, message: &LongMessageTemplate) {
        self.header(ui, &message.header, message.action_strip.as_ref());
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let text = LazyItems::sections(&[()]);
        self.scrolling(ui, "long-message", text, Dp::ZERO, |ui, _| {
            let (style, ink) = (typography.body_large, colors.on_surface);
            compose_text(ui, message.message.clone(), style, ink, Modifier::new());
        });
        self.centered_actions(ui, &message.actions);
    }

    pub(super) fn media_playback_template(&self, ui: &mut Ui, media: &MediaPlaybackTemplate) {
        self.page_header(ui, media.header.as_ref(), None);
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let column = whole().align_items(Align::Center);
        ui.column(column, |ui| {
            ui.space(Modifier::new());
            let (style, ink) = (typography.title_medium, colors.on_surface_variant);
            compose_text(ui, self.text.words.now_playing, style, ink, Modifier::new());
            ui.space(Modifier::new());
        });
    }
}
