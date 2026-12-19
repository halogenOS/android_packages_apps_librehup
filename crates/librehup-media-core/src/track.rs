// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::fmt::{Debug, Formatter};
use std::iter;
use std::num::NonZeroU32;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::time::Duration;

use crate::TransportAction;

#[derive(Debug)]
pub enum Player {
    NoMedia,
    Loaded {
        state: Option<PlaybackState>,
        media: Media,
    },
}

impl Player {
    #[must_use]
    pub const fn has_media(&self) -> bool {
        matches!(self, Self::Loaded { .. })
    }

    #[must_use]
    pub const fn is_active(&self) -> bool {
        matches!(self, Self::Loaded { state: Some(state), .. } if state.is_active())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaybackState {
    Connecting,
    Buffering,
    Playing,
    Paused,
    Stopped,
    SkippingToPrevious,
    SkippingToNext,
    Error,
}

impl PlaybackState {
    #[must_use]
    pub const fn is_active(self) -> bool {
        match self {
            Self::Connecting
            | Self::Buffering
            | Self::Playing
            | Self::SkippingToPrevious
            | Self::SkippingToNext => true,
            Self::Paused | Self::Stopped | Self::Error => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MediaAction {
    Play,
    Pause,
    PlayPause,
    SkipToNext,
    SkipToPrevious,
    FastForward,
    Rewind,
}

impl MediaAction {
    #[must_use]
    pub fn offered_in(
        self,
        state: Option<PlaybackState>,
        actions: &BTreeSet<Self>,
    ) -> Option<Self> {
        let button = Self::from(TransportAction::play_or_pause(state));
        let stand_in = match self {
            Self::PlayPause => Some(button),
            _ => (self == button).then_some(Self::PlayPause),
        };
        iter::once(self)
            .chain(stand_in)
            .find(|action| actions.contains(action))
    }
}

#[derive(Debug)]
pub struct Media {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<Cover>,
    pub progress: Option<Progress>,
}

#[derive(Debug)]
pub struct Cover {
    pub id: CoverId,
    pub image: CoverImage,
}

#[derive(Debug)]
pub enum CoverImage {
    Descriptor(OwnedFd),
    Picture(Picture),
}

#[derive(Clone, Eq, PartialEq)]
pub struct Picture {
    encoded: Arc<[u8]>,
    width: NonZeroU32,
    height: NonZeroU32,
}

impl Picture {
    #[must_use]
    pub fn new(encoded: impl Into<Arc<[u8]>>, width: NonZeroU32, height: NonZeroU32) -> Self {
        Self {
            encoded: encoded.into(),
            width,
            height,
        }
    }

    #[must_use]
    pub const fn encoded(&self) -> &Arc<[u8]> {
        &self.encoded
    }

    #[must_use]
    pub const fn width(&self) -> NonZeroU32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> NonZeroU32 {
        self.height
    }
}

impl Debug for Picture {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Picture")
            .field("length", &self.encoded.len())
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CoverId(i64);

impl CoverId {
    #[must_use]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    duration: Duration,
    position: Duration,
    taken_at: Duration,
    speed: f32,
}

impl Progress {
    #[must_use]
    pub fn new(
        duration: Duration,
        position: Duration,
        taken_at: Duration,
        speed: f32,
    ) -> Option<Self> {
        speed.is_finite().then_some(Self {
            duration,
            position,
            taken_at,
            speed,
        })
    }

    #[must_use]
    pub const fn duration(&self) -> Duration {
        self.duration
    }

    #[must_use]
    pub const fn position(&self) -> Duration {
        self.position
    }

    #[must_use]
    pub const fn taken_at(&self) -> Duration {
        self.taken_at
    }

    #[must_use]
    pub const fn speed(&self) -> f32 {
        self.speed
    }
}
