// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, FontRole, FontWeight};
use librehup_screens_theme::TypeStyle;

pub(crate) const CORNERS: Dp = Dp::new(20.0);
pub(crate) const ROW_HEIGHT: Dp = Dp::new(64.0);
pub(crate) const ROW_IMAGE: Dp = Dp::new(40.0);
pub(crate) const SMALL_ROW_IMAGE: Dp = Dp::new(24.0);
pub(crate) const LARGE_ROW_IMAGE: Dp = Dp::new(64.0);
pub(crate) const BUTTON: Dp = Dp::new(56.0);
pub(crate) const STRIP_BUTTON: Dp = Dp::new(56.0);
pub(crate) const GRID_ITEM: Dp = Dp::new(128.0);
pub(crate) const GRID_IMAGE: Dp = Dp::new(64.0);
pub(crate) const PANEL_WIDTH: Dp = Dp::new(400.0);
pub(crate) const TURN_PANEL_WIDTH: Dp = Dp::new(340.0);
pub(crate) const MANEUVER: Dp = Dp::new(56.0);
pub(crate) const MANEUVER_GLYPH: Dp = Dp::new(40.0);
pub(crate) const LANE: Dp = Dp::new(28.0);
pub(crate) const ALERT_WIDTH: Dp = Dp::new(480.0);
pub(crate) const ALERT_TIMEOUT: Dp = Dp::new(4.0);
pub(crate) const KEY: Dp = Dp::new(64.0);
pub(crate) const FIELD_HEIGHT: Dp = Dp::new(56.0);
pub(crate) const TAB_HEIGHT: Dp = Dp::new(56.0);
pub(crate) const SPINNER: Dp = Dp::new(48.0);
pub const CARD_WIDTH: Dp = Dp::new(320.0);

pub(crate) const DISTANCE: TypeStyle =
    TypeStyle::new(FontRole::Display, 32.0, FontWeight::SEMI_BOLD);
pub(crate) const ROAD: TypeStyle = TypeStyle::new(FontRole::Title, 22.0, FontWeight::MEDIUM);
pub(crate) const PHONE_NUMBER: TypeStyle =
    TypeStyle::new(FontRole::Display, 32.0, FontWeight::MEDIUM);
pub(crate) const KEY_SYMBOL: TypeStyle = TypeStyle::new(FontRole::Title, 26.0, FontWeight::MEDIUM);
