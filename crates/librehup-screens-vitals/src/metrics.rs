// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, FontRole, FontWeight};
use librehup_screens_theme::TypeStyle;

pub(crate) const CORNER_BUTTON: Dp = Dp::new(48.0);
pub(crate) const CORNERS: Dp = Dp::new(16.0);

pub(crate) const PANEL_SHARE: f64 = 0.4345;
pub(crate) const PANEL_NARROWEST: Dp = Dp::new(260.0);
pub(crate) const PANEL_WIDEST: Dp = Dp::new(440.0);
pub(crate) const PANEL_PADDING_X: Dp = Dp::new(24.0);
pub(crate) const PANEL_PADDING_Y: Dp = Dp::new(22.0);
pub(crate) const SPEED_TO_GEAR: Dp = Dp::new(16.0);
pub(crate) const SPEED_WIDTH: f64 = 1.75;
pub(crate) const GEAR_BOX: Dp = Dp::new(88.0);

pub(crate) const TILE_NARROWEST: Dp = Dp::new(150.0);
pub(crate) const COLUMNS: u16 = 3;
pub(crate) const ROWS: u16 = 3;
pub(crate) const TILE_PADDING: Dp = Dp::new(12.0);
pub(crate) const FIGURE_TO_UNIT: Dp = Dp::new(6.0);
pub(crate) const FIGURES_TO_BAR: Dp = Dp::new(14.0);
pub(crate) const FUEL_BAR: Dp = Dp::new(4.0);
pub(crate) const FUEL_BAR_NARROWEST: Dp = Dp::new(24.0);
pub(crate) const POSITION_COMPACT: Dp = Dp::new(170.0);
pub(crate) const COORDINATES_TO_DETAILS: Dp = Dp::new(10.0);
pub(crate) const DETAIL_GAP: Dp = Dp::new(2.0);
pub(crate) const DETAIL_GLYPH: Dp = Dp::new(18.0);
pub(crate) const GLYPH_TO_DETAIL: Dp = Dp::new(6.0);

pub(crate) const SPEED: TypeStyle = TypeStyle::new(FontRole::Display, 168.0, FontWeight::MEDIUM);
pub(crate) const GEAR_MARK: TypeStyle =
    TypeStyle::new(FontRole::Display, 48.0, FontWeight::SEMI_BOLD);
pub(crate) const TILE_FIGURE: TypeStyle =
    TypeStyle::new(FontRole::Display, 36.0, FontWeight::MEDIUM);
pub(crate) const TILE_WORDS: TypeStyle = TypeStyle::new(FontRole::Label, 16.0, FontWeight::MEDIUM);
pub(crate) const COORDINATE: TypeStyle = TypeStyle::new(FontRole::Title, 24.0, FontWeight::MEDIUM);
pub(crate) const NARROW_COORDINATE: TypeStyle =
    TypeStyle::new(FontRole::Title, 18.0, FontWeight::MEDIUM);
