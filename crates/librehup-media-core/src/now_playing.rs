// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use crate::{Media, MediaAction, PlaybackState, Player, SourceApp};

#[derive(Clone, Copy, Debug)]
pub enum NowPlaying<'a> {
    NoMedia,
    Loaded {
        state: Option<PlaybackState>,
        media: &'a Media,
        actions: &'a BTreeSet<MediaAction>,
        source: &'a SourceApp,
    },
}

impl<'a> NowPlaying<'a> {
    #[must_use]
    pub const fn of(
        player: &'a Player,
        actions: &'a BTreeSet<MediaAction>,
        source: &'a SourceApp,
    ) -> Self {
        match player {
            Player::NoMedia => Self::NoMedia,
            Player::Loaded { state, media } => Self::Loaded {
                state: *state,
                media,
                actions,
                source,
            },
        }
    }

    #[must_use]
    pub fn action(&self, wanted: MediaAction) -> Option<MediaAction> {
        match *self {
            Self::Loaded { state, actions, .. } => wanted.offered_in(state, actions),
            Self::NoMedia => Some(wanted),
        }
    }
}
