// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use librehup_media_core::{
    Cover, FollowerId, Media, MediaAction, MediaSessionId, PlaybackState, Progress, SourceApp,
};

use crate::candidate::{SessionPlaying, Supply};
use crate::{Candidate, Feed, SessionKey, SessionTag};

static UNDESCRIBED: Media = Media {
    title: None,
    artist: None,
    album: None,
    cover: None,
    progress: None,
};

static NO_ACTIONS: BTreeSet<MediaAction> = BTreeSet::new();

#[derive(Debug)]
pub enum DeviceSessionChange {
    Followed {
        session: MediaSessionId,
        source: SourceApp,
        tag: SessionTag,
    },
    Metadata {
        session: MediaSessionId,
        metadata: Option<SessionMetadata>,
    },
    Playback {
        session: MediaSessionId,
        playback: Option<SessionPlayback>,
    },
    Ended(MediaSessionId),
}

#[derive(Debug)]
pub struct SessionMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<Cover>,
    pub duration: Option<Duration>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionPlayback {
    pub state: Option<PlaybackState>,
    pub position: Option<PlaybackPosition>,
    pub actions: BTreeSet<MediaAction>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaybackPosition {
    pub elapsed: Duration,
    pub taken_at: Duration,
    pub speed: f32,
}

#[derive(Debug)]
pub struct DeviceSessions {
    last_follower: FollowerId,
    following: Option<FollowerId>,
    sessions: BTreeMap<MediaSessionId, DeviceSession>,
}

#[derive(Debug)]
struct DeviceSession {
    key: SessionKey,
    source: SourceApp,
    metadata: Option<Media>,
    duration: Option<Duration>,
    playback: Option<SessionPlayback>,
}

impl DeviceSessions {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            last_follower: FollowerId::new(0),
            following: None,
            sessions: BTreeMap::new(),
        }
    }

    pub fn follow(&mut self) -> FollowerId {
        let follower = self.last_follower.next();
        self.last_follower = follower;
        self.following = Some(follower);
        self.sessions.clear();
        follower
    }

    pub fn stop_following(&mut self) {
        self.following = None;
        self.sessions.clear();
    }

    pub fn apply(&mut self, change: DeviceSessionChange) {
        if self.following != Some(change.session().follower()) {
            return;
        }
        match change {
            DeviceSessionChange::Followed {
                session,
                source,
                tag,
            } => {
                let key = SessionKey {
                    package: source.package.clone(),
                    feed: Feed::MediaSession(tag),
                };
                let followed = DeviceSession {
                    key,
                    source,
                    metadata: None,
                    duration: None,
                    playback: None,
                };
                let _session_followed_again_starts_over = self.sessions.insert(session, followed);
            }
            DeviceSessionChange::Metadata { session, metadata } => {
                if let Some(followed) = self.sessions.get_mut(&session) {
                    followed.describe(metadata);
                }
            }
            DeviceSessionChange::Playback { session, playback } => {
                if let Some(followed) = self.sessions.get_mut(&session) {
                    followed.play(playback);
                }
            }
            DeviceSessionChange::Ended(session) => {
                let _ended_session_is_dropped = self.sessions.remove(&session);
            }
        }
    }

    pub fn candidates<'a, A: Copy>(
        &'a self,
        handed: &'a BTreeSet<MediaSessionId>,
    ) -> impl Iterator<Item = Candidate<'a, A>> {
        self.sessions.iter().filter_map(move |(session, followed)| {
            let supply = if handed.contains(session) {
                Supply::HandedSession
            } else {
                Supply::ListedSession
            };
            let playing = followed.playing()?;
            Some(Candidate::session(
                followed.key.clone(),
                *session,
                supply,
                playing,
            ))
        })
    }
}

impl Default for DeviceSessions {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceSessionChange {
    const fn session(&self) -> MediaSessionId {
        match self {
            Self::Followed { session, .. }
            | Self::Metadata { session, .. }
            | Self::Playback { session, .. }
            | Self::Ended(session) => *session,
        }
    }
}

impl DeviceSession {
    fn describe(&mut self, metadata: Option<SessionMetadata>) {
        self.duration = metadata.as_ref().and_then(|metadata| metadata.duration);
        self.metadata = metadata.map(|metadata| Media {
            title: metadata.title,
            artist: metadata.artist,
            album: metadata.album,
            cover: metadata.cover,
            progress: None,
        });
        self.measure_progress();
    }

    fn play(&mut self, playback: Option<SessionPlayback>) {
        self.playback = playback;
        self.measure_progress();
    }

    fn measure_progress(&mut self) {
        let position = (self.playback.as_ref()).and_then(|playback| playback.position);
        if let Some(media) = &mut self.metadata {
            media.progress = self.duration.zip(position).and_then(|(duration, at)| {
                Progress::new(duration, at.elapsed, at.taken_at, at.speed)
            });
        }
    }

    fn playing(&self) -> Option<SessionPlaying<'_>> {
        let media = match (&self.metadata, &self.playback) {
            (Some(media), _) => media,
            (None, Some(_)) => &UNDESCRIBED,
            (None, None) => return None,
        };
        Some(SessionPlaying {
            state: self.playback.as_ref().and_then(|playback| playback.state),
            media,
            actions: self
                .playback
                .as_ref()
                .map_or(&NO_ACTIONS, |playback| &playback.actions),
            source: &self.source,
        })
    }
}
