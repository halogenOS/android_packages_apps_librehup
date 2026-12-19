// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Backdrop, Dp, Icon, Material, Modifier, NonNegativeDp, Role, Semantics, Stroke,
    TextAlignment, Ui, constant,
};
use librehup_language::Language;
use librehup_screens_controls::{compose_centered, compose_icon, compose_tagged_text, pill, whole};
use librehup_screens_taskbar::{ScreenEdge, TaskbarDock};
use librehup_screens_theme::{TypeStyle, VehicleTheme};
use librehup_screens_vehicle_home::compose_backdrop;

use crate::VehiclePart;
use crate::words::Words;

const GATE_MARGIN: Dp = Dp::new(20.0);
const CARD_MAX_WIDTH: Dp = Dp::new(480.0);
const CARD_CORNERS: Dp = Dp::new(28.0);
const CARD_PADDING: Dp = Dp::new(28.0);
const CARD_GAP: Dp = Dp::new(12.0);
const ICON_DISC: Dp = Dp::new(64.0);
const ICON_GLYPH: Dp = Dp::new(32.0);
const CARD_BLUR: Backdrop = constant!(Backdrop::blur(Dp::new(16.0)));
const CARD_BORDER_WIDTH: NonNegativeDp = constant!(NonNegativeDp::try_new(Dp::new(1.0)));

pub(crate) fn compose_session_lock_gate(
    ui: &mut Ui,
    theme: &VehicleTheme,
    key_icon: &'static Icon,
    language: Language,
    in_content: &Modifier,
    edge: ScreenEdge,
) {
    let words = Words::of(language);
    let layer = whole()
        .tag(VehiclePart::SessionLockGate.tag())
        .semantics(Semantics {
            role: Some(Role::Dialog),
            name: Some(words.session_locked_title.to_owned()),
            ..Semantics::default()
        });
    ui.stack(layer, |ui| {
        compose_backdrop(ui, theme);
        let room = in_content
            .clone()
            .insets(edge.covered(TaskbarDock::Floating))
            .padding(GATE_MARGIN);
        compose_centered(ui, room, |ui| {
            compose_card(ui, theme, key_icon, words);
        });
    });
}

fn compose_card(ui: &mut Ui, theme: &VehicleTheme, key_icon: &'static Icon, words: &Words) {
    let colors = theme.colors;
    let typography = theme.typography;
    let centered = |style: TypeStyle| TypeStyle {
        alignment: TextAlignment::Center,
        ..style
    };
    let border = Stroke::solid(colors.glass_border, CARD_BORDER_WIDTH);
    let surface = Material::new(colors.glass)
        .backdrop(CARD_BLUR)
        .border(border);
    let card_material = theme.elevation().floating(surface);
    let card = Modifier::new()
        .tag(VehiclePart::SessionLockCard.tag())
        .max_width(CARD_MAX_WIDTH)
        .material(card_material, CARD_CORNERS)
        .clip(CARD_CORNERS);
    ui.scroll(Axis::Vertical, card, |ui| {
        let body = Modifier::new()
            .fill_max_width()
            .padding(CARD_PADDING)
            .align_items(Align::Center)
            .gap(CARD_GAP);
        ui.column(body, |ui| {
            let icon_disc = Modifier::new()
                .tag(VehiclePart::SessionLockIcon.tag())
                .size(ICON_DISC, ICON_DISC)
                .clip(pill(ICON_DISC))
                .background(colors.app_disc);
            compose_centered(ui, icon_disc, |ui| {
                compose_icon(
                    ui,
                    key_icon,
                    ICON_GLYPH,
                    colors.on_app_disc,
                    Modifier::new(),
                );
            });
            compose_tagged_text(
                ui,
                words.session_locked_title,
                centered(typography.headline_small.selected()),
                colors.on_surface,
                VehiclePart::SessionLockTitle.tag().to_owned(),
                Modifier::new().fill_max_width(),
            );
            compose_tagged_text(
                ui,
                words.session_locked_body,
                centered(typography.body_large),
                colors.on_surface_variant,
                VehiclePart::SessionLockBody.tag().to_owned(),
                Modifier::new().fill_max_width(),
            );
        });
    });
}
