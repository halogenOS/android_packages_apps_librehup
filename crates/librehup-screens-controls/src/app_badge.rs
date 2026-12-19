// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, Icon, Modifier, Ui};
use librehup_screens_theme::VehicleColors;

use crate::{compose_centered, compose_icon, pill};

pub const BADGE_DISC: Dp = Dp::new(20.0);
pub const BADGE_GLYPH: Dp = Dp::new(12.0);
pub const BADGE_BORDER: Dp = Dp::new(1.5);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppBadge {
    TemplatedApp,
}

#[must_use]
pub fn accessible_app_name(name: &str, badge: Option<AppBadge>) -> String {
    match badge {
        Some(AppBadge::TemplatedApp) => format!("{name}, vehicle app"),
        None => name.to_owned(),
    }
}

pub fn compose_disc_badge(
    ui: &mut Ui,
    disc: Dp,
    icon: &'static Icon,
    colors: &VehicleColors,
    tag: String,
) {
    let badge = Modifier::new()
        .tag(tag)
        .size(BADGE_DISC, BADGE_DISC)
        .offset(disc - BADGE_DISC, Dp::ZERO)
        .clip(pill(BADGE_DISC))
        .background(colors.primary)
        .border(colors.surface, BADGE_BORDER, pill(BADGE_DISC));
    compose_centered(ui, badge, |ui| {
        compose_icon(ui, icon, BADGE_GLYPH, colors.on_primary, Modifier::new());
    });
}
