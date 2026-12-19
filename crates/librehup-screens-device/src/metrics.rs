// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, NonNegativeDp, constant};

pub(crate) const SCREEN_TOP: Dp = Dp::new(8.0);
pub(crate) const SCREEN_BOTTOM: Dp = Dp::new(12.0);

pub(crate) const PANEL_CORNERS: Dp = Dp::new(36.0);
pub(crate) const PANEL_HORIZONTAL: Dp = Dp::new(20.0);
pub(crate) const PANEL_TOP: Dp = Dp::new(12.0);
pub(crate) const PANEL_BOTTOM: Dp = Dp::new(20.0);
pub(crate) const CONTENT_TOP: Dp = Dp::new(20.0);

pub(crate) const HEADER: Dp = Dp::new(48.0);
pub(crate) const HEADER_HORIZONTAL: Dp = Dp::new(4.0);
pub(crate) const HEADER_ICON: Dp = Dp::new(20.0);
pub(crate) const HEADER_BUTTONS_GAP: Dp = Dp::new(8.0);
pub(crate) const HEADER_BUTTONS_SHIFT: Dp = Dp::new(12.0);
pub(crate) const STATUS_ICON_GAP: Dp = Dp::new(8.0);
pub(crate) const TITLE_TOP: Dp = Dp::new(4.0);
pub(crate) const MESSAGE_TOP: Dp = Dp::new(10.0);

pub(crate) const LIST_TOP: Dp = Dp::new(8.0);
pub(crate) const LIST_GAP: NonNegativeDp = constant!(NonNegativeDp::try_new(Dp::new(6.0)));
pub(crate) const ROW_CORNERS: Dp = Dp::new(24.0);
pub(crate) const ROW_MINIMUM: Dp = Dp::new(76.0);
pub(crate) const ROW_START: Dp = Dp::new(14.0);
pub(crate) const ROW_END: Dp = Dp::new(16.0);
pub(crate) const ROW_VERTICAL: Dp = Dp::new(12.0);
pub(crate) const ROW_CONTENT_GAP: Dp = Dp::new(14.0);
pub(crate) const ROW_LINES_GAP: Dp = Dp::new(2.0);
pub(crate) const ROW_DETAIL_TRACKING: f64 = 0.2;

pub(crate) const ACTIONS_GAP: Dp = Dp::new(10.0);
pub(crate) const LARGE_BUTTON: Dp = Dp::new(72.0);
pub(crate) const SMALL_BUTTON: Dp = Dp::new(56.0);
pub(crate) const BUTTON_HORIZONTAL: Dp = Dp::new(24.0);
pub(crate) const BUTTON_VERTICAL: Dp = Dp::new(8.0);
pub(crate) const BUTTON_ICON_GAP: Dp = Dp::new(12.0);
pub(crate) const OUTLINE: Dp = Dp::new(1.5);
pub(crate) const TEXT_BUTTON_HORIZONTAL: Dp = Dp::new(12.0);

pub(crate) const DIALOG_MARGIN: Dp = Dp::new(24.0);
pub(crate) const DIALOG_CORNERS: Dp = Dp::new(28.0);
pub(crate) const DIALOG_PADDING: Dp = Dp::new(24.0);
pub(crate) const DIALOG_GAP: Dp = Dp::new(16.0);

pub(crate) const SHORTEST_OVERVIEW: Dp = Dp::new(96.0);
pub(crate) const OVERVIEW_CORNERS: Dp = Dp::new(26.0);
pub(crate) const OVERVIEW_PADDING: Dp = Dp::new(6.0);
pub(crate) const LINE_CENTER: Dp = Dp::new(32.0);
pub(crate) const LINE_WIDTH: Dp = Dp::new(2.0);
pub(crate) const LINE_VERTICAL: Dp = Dp::new(8.0);
pub(crate) const LINE_MINIMUM: Dp = Dp::new(28.0);
pub(crate) const DASH: Dp = Dp::new(4.0);
pub(crate) const DASH_GAP: Dp = Dp::new(2.0);
pub(crate) const MARKER_TOP: Dp = Dp::new(8.0);
pub(crate) const MARKER_LABEL_GAP: Dp = Dp::new(14.0);
pub(crate) const HINT_TOP: Dp = Dp::new(8.0);
pub(crate) const HINT_END: Dp = Dp::new(16.0);
pub(crate) const BROKEN_LINK: Dp = Dp::new(28.0);
pub(crate) const BROKEN_LINK_BOTTOM: Dp = Dp::new(12.0);

pub(crate) const STAGE_GROUP_CORNERS: Dp = Dp::new(20.0);
pub(crate) const STAGE_GAP: Dp = Dp::new(2.0);
pub(crate) const STAGE_ROW: Dp = Dp::new(48.0);
pub(crate) const STAGE_ROW_VERTICAL: Dp = Dp::new(8.0);
pub(crate) const STAGE_ROW_END: Dp = Dp::new(18.0);
pub(crate) const STAGE_LABEL_GAP: Dp = Dp::new(14.0);
pub(crate) const STAGE_MARK: Dp = Dp::new(20.0);
pub(crate) const STAGE_DOT: Dp = Dp::new(12.0);
pub(crate) const STAGE_DIVIDER: Dp = Dp::new(1.0);

pub(crate) const VEHICLE_SCREEN_HORIZONTAL: Dp = Dp::new(18.0);
pub(crate) const VEHICLE_SCREEN_VERTICAL: Dp = Dp::new(14.0);
pub(crate) const VEHICLE_SCREEN_CAPTION: Dp = Dp::new(12.0);
pub(crate) const VEHICLE_SCREEN_ICON: Dp = Dp::new(28.0);
