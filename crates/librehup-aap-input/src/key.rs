// SPDX-License-Identifier: GPL-3.0-only
use librehup_media_core::MediaAction;
use ndk_sys::{
    AKEYCODE_BACK, AKEYCODE_MEDIA_FAST_FORWARD, AKEYCODE_MEDIA_NEXT, AKEYCODE_MEDIA_PAUSE,
    AKEYCODE_MEDIA_PLAY, AKEYCODE_MEDIA_PLAY_PAUSE, AKEYCODE_MEDIA_PREVIOUS, AKEYCODE_MEDIA_REWIND,
};

const NOW_PLAYING_KEYCODE: u32 = 65_537;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Media(MediaAction),
    Back,
    NowPlaying,
    Other(u32),
}

impl From<u32> for Key {
    fn from(code: u32) -> Self {
        match code {
            AKEYCODE_MEDIA_PLAY_PAUSE => Self::Media(MediaAction::PlayPause),
            AKEYCODE_MEDIA_NEXT => Self::Media(MediaAction::SkipToNext),
            AKEYCODE_MEDIA_PREVIOUS => Self::Media(MediaAction::SkipToPrevious),
            AKEYCODE_MEDIA_PLAY => Self::Media(MediaAction::Play),
            AKEYCODE_MEDIA_PAUSE => Self::Media(MediaAction::Pause),
            AKEYCODE_MEDIA_REWIND => Self::Media(MediaAction::Rewind),
            AKEYCODE_MEDIA_FAST_FORWARD => Self::Media(MediaAction::FastForward),
            AKEYCODE_BACK => Self::Back,
            NOW_PLAYING_KEYCODE => Self::NowPlaying,
            other => Self::Other(other),
        }
    }
}
