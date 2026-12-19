// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use librehup_media_core::{
    FollowerId, Media, MediaAction, MediaSessionId, NowPlaying, PackageName, PlaybackState, Player,
    SourceApp, TransportAction,
};
use librehup_media_sessions::{
    Candidate, Control, DeviceSessionChange, DeviceSessions, Feed, PausedByVehicleStore, Route,
    SessionKey, SessionMetadata, SessionPlayback, SessionTag, VehicleMedia,
};

pub(crate) const VLC: &str = "org.videolan.vlc";
pub(crate) const PODCASTS: &str = "de.danoeh.antennapod";
pub(crate) const RADIO: &str = "org.example.radio";

pub(crate) const TRANSPORT: [MediaAction; 6] = [
    MediaAction::Play,
    MediaAction::Pause,
    MediaAction::SkipToNext,
    MediaAction::SkipToPrevious,
    MediaAction::FastForward,
    MediaAction::Rewind,
];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Binding(pub(crate) u8);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Refused;

#[derive(Clone, Default)]
pub(crate) struct Disk {
    saved: Rc<RefCell<Option<BTreeSet<SessionKey>>>>,
    refuses: Rc<Cell<bool>>,
}

impl Disk {
    pub(crate) fn saved(&self) -> BTreeSet<SessionKey> {
        self.saved.borrow().clone().unwrap_or_default()
    }

    pub(crate) fn refuse_saves(&self) {
        self.refuses.set(true);
    }
}

impl PausedByVehicleStore for Disk {
    type Error = Refused;

    fn read(&mut self) -> Result<BTreeSet<SessionKey>, Refused> {
        Ok(self.saved())
    }

    fn save(&mut self, paused: &BTreeSet<SessionKey>) -> Result<(), Refused> {
        if self.refuses.get() {
            return Err(Refused);
        }
        *self.saved.borrow_mut() = Some(paused.clone());
        Ok(())
    }
}

pub(crate) fn package(name: &str) -> PackageName {
    PackageName::new(name)
}

pub(crate) fn label(name: &str) -> &'static str {
    match name {
        VLC => "VLC",
        PODCASTS => "AntennaPod",
        RADIO => "Radio",
        _ => panic!("{name} is no app of the device"),
    }
}

pub(crate) fn source_app(name: &str) -> SourceApp {
    SourceApp {
        package: package(name),
        label: label(name).to_owned(),
        icon: None,
    }
}

pub(crate) fn session_key(name: &str, tag: &str) -> SessionKey {
    SessionKey {
        package: package(name),
        feed: Feed::MediaSession(SessionTag::new(tag)),
    }
}

pub(crate) fn track_key(name: &str) -> SessionKey {
    SessionKey {
        package: package(name),
        feed: Feed::SdkTrack,
    }
}

pub(crate) fn titled(title: &str) -> SessionMetadata {
    SessionMetadata {
        title: Some(title.to_owned()),
        artist: None,
        album: None,
        cover: None,
        duration: None,
    }
}

pub(crate) fn in_state(state: PlaybackState) -> SessionPlayback {
    SessionPlayback {
        state: Some(state),
        position: None,
        actions: TRANSPORT.into_iter().collect(),
    }
}

struct SdkTrack {
    binding: Binding,
    source: SourceApp,
    player: Player,
    actions: BTreeSet<MediaAction>,
}

pub(crate) struct Device {
    pub(crate) sessions: DeviceSessions,
    pub(crate) handed: BTreeSet<MediaSessionId>,
    pub(crate) follower: FollowerId,
    tracks: Vec<SdkTrack>,
    next_session: i64,
    by_key: BTreeMap<SessionKey, MediaSessionId>,
}

impl Device {
    pub(crate) fn new() -> Self {
        let mut sessions = DeviceSessions::default();
        let follower = sessions.follow();
        Self {
            sessions,
            handed: BTreeSet::new(),
            follower,
            tracks: Vec::new(),
            next_session: 0,
            by_key: BTreeMap::new(),
        }
    }

    pub(crate) fn follow_again(&mut self) {
        self.follower = self.sessions.follow();
        self.handed.clear();
        self.next_session = 0;
        self.by_key.clear();
    }

    pub(crate) fn stop_following(&mut self) {
        self.sessions.stop_following();
        self.handed.clear();
        self.tracks.clear();
        self.by_key.clear();
    }

    pub(crate) fn follow(&mut self, name: &str, tag: &str) -> MediaSessionId {
        self.next_session += 1;
        let session = MediaSessionId::new(self.follower, self.next_session);
        self.sessions.apply(DeviceSessionChange::Followed {
            session,
            source: source_app(name),
            tag: SessionTag::new(tag),
        });
        let _earlier_session_of_the_key_is_replaced =
            self.by_key.insert(session_key(name, tag), session);
        session
    }

    pub(crate) fn session(&self, name: &str, tag: &str) -> MediaSessionId {
        self.by_key
            .get(&session_key(name, tag))
            .copied()
            .unwrap_or_else(|| panic!("{name} has no session {tag}"))
    }

    pub(crate) fn plays(&mut self, name: &str, tag: &str, title: &str, state: PlaybackState) {
        let session = match self.by_key.get(&session_key(name, tag)) {
            Some(session) => *session,
            None => self.follow(name, tag),
        };
        self.sessions.apply(DeviceSessionChange::Metadata {
            session,
            metadata: Some(titled(title)),
        });
        self.set_state(name, tag, state);
    }

    pub(crate) fn set_state(&mut self, name: &str, tag: &str, state: PlaybackState) {
        let session = self.session(name, tag);
        self.sessions.apply(DeviceSessionChange::Playback {
            session,
            playback: Some(in_state(state)),
        });
    }

    pub(crate) fn end(&mut self, name: &str, tag: &str) {
        let session = self.session(name, tag);
        self.sessions.apply(DeviceSessionChange::Ended(session));
        let _ended_session_is_forgotten = self.by_key.remove(&session_key(name, tag));
    }

    pub(crate) fn hand(&mut self, name: &str, tag: &str) {
        let session = self.session(name, tag);
        let _handed_again_changes_nothing = self.handed.insert(session);
    }

    pub(crate) fn send_track(
        &mut self,
        binding: Binding,
        name: &str,
        title: &str,
        state: PlaybackState,
    ) {
        self.tracks.retain(|track| track.binding != binding);
        self.tracks.push(SdkTrack {
            binding,
            source: source_app(name),
            player: Player::Loaded {
                state: Some(state),
                media: Media {
                    title: Some(title.to_owned()),
                    artist: None,
                    album: None,
                    cover: None,
                    progress: None,
                },
            },
            actions: TRANSPORT.into_iter().collect(),
        });
    }

    pub(crate) fn candidates(&self) -> Vec<Candidate<'_, Binding>> {
        let tracks = self.tracks.iter().filter_map(|track| {
            let playing = NowPlaying::of(&track.player, &track.actions, &track.source);
            Candidate::sdk_track(track.binding, playing)
        });
        tracks
            .chain(self.sessions.candidates(&self.handed))
            .collect()
    }
}

pub(crate) struct Vehicle {
    pub(crate) device: Device,
    pub(crate) media: VehicleMedia<Disk>,
    pub(crate) disk: Disk,
}

impl Vehicle {
    pub(crate) fn new() -> Self {
        Self::reading(Disk::default())
    }

    pub(crate) fn reading(disk: Disk) -> Self {
        let mut media = VehicleMedia::new();
        assert!(media.open(disk.clone()).is_ok());
        Self {
            device: Device::new(),
            media,
            disk,
        }
    }

    pub(crate) fn follow(&mut self) {
        let candidates = self.device.candidates();
        assert!(self.media.follow(&candidates).is_ok());
    }

    pub(crate) fn disconnect(&mut self) {
        self.media.stop_following();
        self.device.stop_following();
        self.follow();
    }

    pub(crate) fn reconnect(&mut self) {
        self.device.follow_again();
    }

    pub(crate) fn press(&mut self, wanted: MediaAction) -> Vec<Control<Binding>> {
        self.follow();
        let candidates = self.device.candidates();
        let entries = self.media.entries(&candidates);
        let commanded = self.media.command(wanted, &entries);
        assert!(commanded.saved.is_ok());
        commanded.controls
    }

    pub(crate) fn tap_shown(&mut self, wanted: TransportAction) -> Option<Control<Binding>> {
        self.follow();
        let candidates = self.device.candidates();
        self.media.entries(&candidates).command_shown(wanted)
    }

    pub(crate) fn shown(&mut self) -> Option<(SessionKey, Option<String>)> {
        self.follow();
        let candidates = self.device.candidates();
        let entries = self.media.entries(&candidates);
        let shown = entries.shown()?;
        let NowPlaying::Loaded { media, .. } = shown.playing() else {
            panic!("a candidate without media is shown");
        };
        Some((shown.key().clone(), media.title.clone()))
    }

    pub(crate) fn shown_key(&mut self) -> Option<SessionKey> {
        self.shown().map(|(key, _)| key)
    }
}

pub(crate) fn to_session(
    device: &Device,
    name: &str,
    tag: &str,
    action: MediaAction,
) -> Control<Binding> {
    Control {
        route: Route::Session(device.session(name, tag)),
        action,
    }
}

pub(crate) const fn to_track(binding: Binding, action: MediaAction) -> Control<Binding> {
    Control {
        route: Route::Track(binding),
        action,
    }
}
