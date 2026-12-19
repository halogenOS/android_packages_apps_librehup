// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{Debug, Formatter};
use std::time::Duration;

use librehup_aap_registry::ServiceCommand;
use librehup_media_core::{NowPlaying, PlaybackState};

use crate::position::Position;
use crate::wire::{self, whole_seconds};

#[derive(Eq, PartialEq)]
pub struct AlbumArt(Vec<u8>);

impl AlbumArt {
    #[must_use]
    pub const fn new(encoded: Vec<u8>) -> Self {
        Self(encoded)
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Debug for AlbumArt {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AlbumArt")
            .field("length", &self.0.len())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockReading {
    pub device: Duration,
    pub session: Duration,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Playback {
    state: VehicleState,
    source: Option<String>,
    metadata: Metadata,
    position: Option<Position>,
}

impl ServiceCommand for Playback {
    const SERVICE: &'static str = "media playback service";
}

impl Playback {
    #[must_use]
    pub fn of(
        now_playing: NowPlaying<'_>,
        album_art: Option<AlbumArt>,
        read_at: ClockReading,
    ) -> Self {
        let metadata = Metadata::of(now_playing, album_art);
        match now_playing {
            NowPlaying::NoMedia => Self {
                state: VehicleState::Stopped,
                source: None,
                metadata,
                position: None,
            },
            NowPlaying::Loaded {
                state,
                media,
                source,
                ..
            } => {
                let moving = state == Some(PlaybackState::Playing);
                Self {
                    state: VehicleState::of(state),
                    source: Some(source.label.clone()),
                    metadata,
                    position: media
                        .progress
                        .map(|progress| Position::of(&progress, moving, read_at)),
                }
            }
        }
    }

    #[must_use]
    pub fn album_art_room(now_playing: NowPlaying<'_>) -> usize {
        wire::album_art_room(&Metadata::of(now_playing, None))
    }

    pub(crate) const fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    pub(crate) fn source(&self) -> Option<&str> {
        self.source.as_deref()
    }

    pub(crate) fn status_at(&self, now: Duration) -> Status {
        Status {
            state: self.state,
            seconds: self
                .position
                .and_then(|position| whole_seconds(position.at(now))),
        }
    }

    pub(crate) fn next_second_after(&self, sent: Status) -> Option<Duration> {
        let next = Duration::from_secs(u64::from(sent.seconds?) + 1);
        self.position?.reaching(next)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum VehicleState {
    Stopped,
    Playing,
    Paused,
}

impl VehicleState {
    const fn of(state: Option<PlaybackState>) -> Self {
        match state {
            Some(PlaybackState::Stopped | PlaybackState::Error) => Self::Stopped,
            Some(state) if state.is_active() => Self::Playing,
            Some(_) | None => Self::Paused,
        }
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct Metadata {
    pub(crate) title: Option<String>,
    pub(crate) artist: Option<String>,
    pub(crate) album: Option<String>,
    pub(crate) duration: Option<Duration>,
    pub(crate) album_art: Option<AlbumArt>,
}

impl Metadata {
    fn of(now_playing: NowPlaying<'_>, album_art: Option<AlbumArt>) -> Self {
        match now_playing {
            NowPlaying::NoMedia => Self::default(),
            NowPlaying::Loaded { media, .. } => Self {
                title: media.title.clone(),
                artist: media.artist.clone(),
                album: media.album.clone(),
                duration: media.progress.map(|progress| progress.duration()),
                album_art,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Status {
    pub(crate) state: VehicleState,
    pub(crate) seconds: Option<u32>,
}
