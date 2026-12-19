// SPDX-License-Identifier: GPL-3.0-only
use std::iter;

use super::{H264Level, H265Level};

const fn h264_listed_after(level: H264Level) -> Option<H264Level> {
    match level {
        H264Level::Level1 => Some(H264Level::Level11),
        H264Level::Level11 => Some(H264Level::Level12),
        H264Level::Level12 => Some(H264Level::Level13),
        H264Level::Level13 => Some(H264Level::Level2),
        H264Level::Level2 => Some(H264Level::Level21),
        H264Level::Level21 => Some(H264Level::Level22),
        H264Level::Level22 => Some(H264Level::Level3),
        H264Level::Level3 => Some(H264Level::Level31),
        H264Level::Level31 => Some(H264Level::Level32),
        H264Level::Level32 => Some(H264Level::Level4),
        H264Level::Level4 => Some(H264Level::Level41),
        H264Level::Level41 => Some(H264Level::Level42),
        H264Level::Level42 => Some(H264Level::Level5),
        H264Level::Level5 => Some(H264Level::Level51),
        H264Level::Level51 => Some(H264Level::Level52),
        H264Level::Level52 => Some(H264Level::Level6),
        H264Level::Level6 => Some(H264Level::Level61),
        H264Level::Level61 => Some(H264Level::Level62),
        H264Level::Level62 => None,
    }
}

const fn h265_listed_after(level: H265Level) -> Option<H265Level> {
    match level {
        H265Level::Level1 => Some(H265Level::Level2),
        H265Level::Level2 => Some(H265Level::Level21),
        H265Level::Level21 => Some(H265Level::Level3),
        H265Level::Level3 => Some(H265Level::Level31),
        H265Level::Level31 => Some(H265Level::Level4),
        H265Level::Level4 => Some(H265Level::Level41),
        H265Level::Level41 => Some(H265Level::Level5),
        H265Level::Level5 => Some(H265Level::Level51),
        H265Level::Level51 => Some(H265Level::Level52),
        H265Level::Level52 => Some(H265Level::Level6),
        H265Level::Level6 => Some(H265Level::Level61),
        H265Level::Level61 => Some(H265Level::Level62),
        H265Level::Level62 => None,
    }
}

#[test]
fn all_lists_every_h264_level_once() {
    let chain: Vec<H264Level> =
        iter::successors(Some(H264Level::Level1), |level| h264_listed_after(*level))
            .take(H264Level::ALL.len() + 1)
            .collect();
    assert_eq!(chain, H264Level::ALL);
}

#[test]
fn all_lists_every_h265_level_once() {
    let chain: Vec<H265Level> =
        iter::successors(Some(H265Level::Level1), |level| h265_listed_after(*level))
            .take(H265Level::ALL.len() + 1)
            .collect();
    assert_eq!(chain, H265Level::ALL);
}
