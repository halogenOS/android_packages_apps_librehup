// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::constant;
use lavashell_core::prelude::{Dp, NonNegativeDp, Size};
use librehup_screens_controls::{MenuStyle, menu_backdrop};

pub(crate) const THICKNESS: Dp = Dp::new(80.0);
pub(crate) const MARGIN: Dp = Dp::new(16.0);
pub(crate) const WELL_INSET: Dp = Dp::new(8.0);
pub(crate) const WELL: Dp = Dp::new(THICKNESS.get() - WELL_INSET.get() * 2.0);
pub(crate) const DEPTH: Dp = Dp::new(THICKNESS.get() + MARGIN.get() * 2.0);

pub(crate) const STATUS_GAP: Dp = Dp::new(12.0);
pub(crate) const CLOCK: Dp = Dp::new(64.0);
pub(crate) const BATTERY: Dp = Dp::new(24.0);
pub(crate) const BATTERY_RAIL: Dp = Dp::new(20.0);
pub(crate) const BATTERY_GAP: Dp = Dp::new(6.0);
pub(crate) const BATTERY_RAIL_GAP: Dp = Dp::new(2.0);

pub(crate) const IDENTITY_DISC: Dp = Dp::new(48.0);
pub(crate) const TITLE_MIN: Dp = Dp::new(88.0);
pub(crate) const TITLE_SHORTEST: Dp = Dp::new(160.0);
pub(crate) const TITLE_LONGEST: Dp = Dp::new(272.0);
pub(crate) const TITLE_INSET: Dp = Dp::new(4.0);
pub(crate) const BAR_PLAY: Dp = Dp::new(80.0);
pub(crate) const MEDIA_CONTROLS: Dp =
    Dp::new(MARGIN.get() * 2.0 + WELL.get() * 3.0 + BAR_PLAY.get());
pub(crate) const MEDIA_COMPACT: Dp = Dp::new(MARGIN.get() * 2.0 + WELL.get() + BAR_PLAY.get());
pub(crate) const MEDIA_RAIL: Dp = Dp::new(MARGIN.get() * 2.0 + WELL.get() * 2.0);
pub(crate) const PLAY_PILL: Size = Size::new(Dp::new(64.0), Dp::new(48.0));
pub(crate) const MEDIA_GLYPH: Dp = Dp::new(32.0);

pub(crate) const DISC: Dp = Dp::new(48.0);
pub(crate) const BACK_DISC: Dp = Dp::new(56.0);
pub(crate) const DISC_OVERLAP: Dp = Dp::new(8.0);
pub(crate) const DISC_GLYPH: Dp = Dp::new(32.0);
pub(crate) const LOCK_GLYPH: Dp = Dp::new(24.0);
pub(crate) const LOCK_LABEL_GAP: Dp = Dp::new(12.0);
pub(crate) const BELT: Dp = Dp::new(4.0);

pub(crate) const SIGNAL: Dp = Dp::new(24.0);
pub(crate) const SIGNAL_RAIL: Dp = Dp::new(20.0);
pub(crate) const SIGNAL_NOTCH_RIGHT: Dp = Dp::new(13.0);
pub(crate) const SIGNAL_NOTCH_RIGHT_RAIL: Dp = Dp::new(10.5);
pub(crate) const SIGNAL_TAG_TOP: Dp = Dp::new(1.0);

pub(crate) const MOST_HOME_SLOTS: usize = 4;
pub(crate) const HOME_SLOT: Dp = WELL;
pub(crate) const HOME_SLOT_DISC: Dp = Dp::new(48.0);
pub(crate) const HOME_SLOT_RING: Dp = Dp::new(4.0);

pub(crate) const MENU_ENTRY: Dp = Dp::new(68.0);
pub(crate) const MENU_ENTRY_INSET: Dp = Dp::new(16.0);
pub(crate) const MENU_GLYPH: Dp = Dp::new(24.0);
pub(crate) const MENU_GLYPH_TO_LABEL: Dp = Dp::new(12.0);

pub(crate) const MENU_STYLE: MenuStyle = MenuStyle {
    post: Dp::new(16.0),
    post_width: Dp::new(16.0),
    fuse: Dp::new(8.0),
    radius: Dp::new(16.0),
    padding: Dp::new(6.0),
    margin: Dp::new(8.0),
    disc_column: Dp::new(64.0),
    backdrop: constant!(menu_backdrop(
        Dp::new(16.0),
        constant!(NonNegativeDp::try_new(Dp::new(24.0))),
    )),
};
