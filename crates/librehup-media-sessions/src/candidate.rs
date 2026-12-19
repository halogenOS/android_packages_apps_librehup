// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use librehup_media_core::{
    Media, MediaAction, MediaSessionId, NowPlaying, PlaybackState, SourceApp,
};

use crate::{Feed, SessionKey};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route<A> {
    Track(A),
    Session(MediaSessionId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Supply {
    SdkTrack,
    HandedSession,
    ListedSession,
}

impl Supply {
    const fn precedence(self) -> u8 {
        match self {
            Self::SdkTrack => 2,
            Self::HandedSession => 1,
            Self::ListedSession => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Candidate<'a, A> {
    key: SessionKey,
    route: Route<A>,
    supply: Supply,
    state: Option<PlaybackState>,
    media: &'a Media,
    actions: &'a BTreeSet<MediaAction>,
    source: &'a SourceApp,
}

impl<'a, A> Candidate<'a, A> {
    #[must_use]
    pub fn sdk_track(route: A, playing: NowPlaying<'a>) -> Option<Self> {
        let NowPlaying::Loaded {
            state,
            media,
            actions,
            source,
        } = playing
        else {
            return None;
        };
        Some(Self {
            key: SessionKey {
                package: source.package.clone(),
                feed: Feed::SdkTrack,
            },
            route: Route::Track(route),
            supply: Supply::SdkTrack,
            state,
            media,
            actions,
            source,
        })
    }

    pub(crate) const fn session(
        key: SessionKey,
        session: MediaSessionId,
        supply: Supply,
        playing: SessionPlaying<'a>,
    ) -> Self {
        Self {
            key,
            route: Route::Session(session),
            supply,
            state: playing.state,
            media: playing.media,
            actions: playing.actions,
            source: playing.source,
        }
    }

    #[must_use]
    pub const fn key(&self) -> &SessionKey {
        &self.key
    }

    #[must_use]
    pub const fn playing(&self) -> NowPlaying<'a> {
        NowPlaying::Loaded {
            state: self.state,
            media: self.media,
            actions: self.actions,
            source: self.source,
        }
    }

    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.state.is_some_and(PlaybackState::is_active)
    }

    pub(crate) const fn precedence(&self) -> u8 {
        self.supply.precedence()
    }
}

impl<A: Copy> Candidate<'_, A> {
    #[must_use]
    pub const fn route(&self) -> Route<A> {
        self.route
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SessionPlaying<'a> {
    pub(crate) state: Option<PlaybackState>,
    pub(crate) media: &'a Media,
    pub(crate) actions: &'a BTreeSet<MediaAction>,
    pub(crate) source: &'a SourceApp,
}
