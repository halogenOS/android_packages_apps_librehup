// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::time::Duration;

use librehup_media_core::{Cover, Media, MediaAction, PlaybackState, Player, Progress};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub struct HostedTrack {
    pub player: Player,
    pub actions: BTreeSet<MediaAction>,
}

#[derive(Debug)]
pub struct SentTrack {
    pub state: SentState,
    pub media: Option<SentMedia>,
    pub actions: BTreeSet<MediaAction>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SentState {
    NoMedia,
    Playback(PlaybackState),
    Unknown,
}

#[derive(Debug)]
pub struct SentMedia {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<Cover>,
    pub progress: Option<SentProgress>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SentProgress {
    pub duration_ms: i64,
    pub position_ms: i64,
    pub taken_at_ms: i64,
    pub speed: f32,
}

impl From<SentTrack> for HostedTrack {
    fn from(sent: SentTrack) -> Self {
        let player = match (sent.state, sent.media.map(convert_media)) {
            (SentState::NoMedia, _) | (_, None) => Player::NoMedia,
            (SentState::Playback(state), Some(media)) => Player::Loaded {
                state: Some(state),
                media,
            },
            (SentState::Unknown, Some(media)) => Player::Loaded { state: None, media },
        };
        Self {
            player,
            actions: sent.actions,
        }
    }
}

fn convert_media(sent: SentMedia) -> Media {
    Media {
        title: sent.title,
        artist: sent.artist,
        album: sent.album,
        cover: sent.cover,
        progress: sent.progress.and_then(convert_progress),
    }
}

fn convert_progress(sent: SentProgress) -> Option<Progress> {
    let millis = |value: i64| u64::try_from(value).ok().map(Duration::from_millis);
    Progress::new(
        millis(sent.duration_ms)?,
        millis(sent.position_ms)?,
        millis(sent.taken_at_ms)?,
        sent.speed,
    )
}
