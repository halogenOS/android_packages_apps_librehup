// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::constant;
use lavashell_core::prelude::{Dp, NonNegativeDp};
use librehup_screens_controls::{MenuStyle, menu_backdrop};

pub(crate) const MARGIN: Dp = Dp::new(16.0);
pub(crate) const TASKBAR_GAP: Dp = Dp::new(8.0);
pub(crate) const CORNERS: Dp = Dp::new(24.0);
pub(crate) const ROW: Dp = Dp::new(64.0);
pub(crate) const COLUMN: Dp = Dp::new(300.0);
pub(crate) const DISC_INSET: Dp = Dp::new(8.0);
pub(crate) const DISC: Dp = Dp::new(48.0);
pub(crate) const GLYPH: Dp = Dp::new(32.0);
pub(crate) const DISC_TO_NAME: Dp = Dp::new(16.0);
pub(crate) const NAME_TO_ROW_END: Dp = Dp::new(12.0);
pub(crate) const MENU_CORNERS: Dp = Dp::new(16.0);
pub(crate) const MENU_PADDING: Dp = Dp::new(6.0);
pub(crate) const MENU_ENTRY: Dp = Dp::new(52.0);
pub(crate) const MENU_ENTRY_INSET: Dp = Dp::new(16.0);
pub(crate) const MENU_GLYPH: Dp = Dp::new(24.0);
pub(crate) const MENU_GLYPH_TO_LABEL: Dp = Dp::new(10.0);
pub(crate) const MENU_STYLE: MenuStyle = MenuStyle {
    post: Dp::new(16.0),
    post_width: Dp::new(16.0),
    fuse: Dp::new(8.0),
    radius: MENU_CORNERS,
    padding: MENU_PADDING,
    margin: Dp::new(6.0),
    disc_column: DISC,
    backdrop: constant!(menu_backdrop(
        Dp::new(12.0),
        constant!(NonNegativeDp::try_new(Dp::new(20.0))),
    )),
};
pub(crate) const OPEN_APP: Dp = Dp::new(56.0);
pub(crate) const CLOSE_OPEN_APP: Dp = Dp::new(44.0);
pub(crate) const CLOSE_GLYPH: Dp = Dp::new(20.0);
pub(crate) const LOCK_GLYPH: Dp = Dp::new(20.0);
pub(crate) const OPEN_APP_TO_CLOSE: Dp = Dp::new(2.0);
pub(crate) const BETWEEN_OPEN_APPS: Dp = Dp::new(12.0);
