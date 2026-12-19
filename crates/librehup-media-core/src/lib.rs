// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod now_playing;
mod source;
mod track;

pub use now_playing::NowPlaying;
pub use source::{FollowerId, MediaSessionId, PackageName, SourceApp};
pub use track::{
    Cover, CoverId, CoverImage, Media, MediaAction, Picture, PlaybackState, Player, Progress,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransportAction {
    Play,
    Pause,
    Next,
    Previous,
}

impl TransportAction {
    #[must_use]
    pub fn play_or_pause(state: Option<PlaybackState>) -> Self {
        if state.is_some_and(PlaybackState::is_active) {
            Self::Pause
        } else {
            Self::Play
        }
    }
}

impl From<TransportAction> for MediaAction {
    fn from(action: TransportAction) -> Self {
        match action {
            TransportAction::Play => Self::Play,
            TransportAction::Pause => Self::Pause,
            TransportAction::Next => Self::SkipToNext,
            TransportAction::Previous => Self::SkipToPrevious,
        }
    }
}
