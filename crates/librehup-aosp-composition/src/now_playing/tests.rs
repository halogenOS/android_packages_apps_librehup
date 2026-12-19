// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::io;
use std::num::NonZeroU32;
use std::os::fd::OwnedFd;
use std::sync::LazyLock;

use lavashell_core::prelude::Image;
use librehup_aap_playback::{AlbumArt, Playback};
use librehup_media_core::{
    Cover, CoverId, CoverImage, Media, MediaAction, NowPlaying, PackageName, Picture,
    PlaybackState, Player, SourceApp,
};
use librehup_media_sessions::{Feed, SessionKey, SessionTag};
use librehup_screens_taskbar::{MediaApp, ShownTrack};
use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy};
use librehup_shell_model::ProviderId;

use super::{
    ArtFit, CoverReader, CoverRequest, CoverSource, Covers, Shown, ShownMedia, make,
    media_app_for_provider,
};

const COVER: CoverId = CoverId::new(7);
static NO_ACTIONS: BTreeSet<MediaAction> = BTreeSet::new();
static SOURCE: LazyLock<SourceApp> = LazyLock::new(|| SourceApp {
    package: PackageName::new("org.example.music"),
    label: "Music".to_owned(),
    icon: None,
});

#[derive(Debug, Eq, PartialEq)]
enum Made {
    Picture,
    AlbumArt(ArtFit),
}

#[derive(Debug, Eq, PartialEq)]
struct Unreadable;

struct FakeReader {
    made: Vec<Made>,
    pictures: Vec<Image>,
    art_length: usize,
    unreadable: bool,
}

impl CoverReader for FakeReader {
    type Error = Unreadable;

    fn picture(&mut self, _: OwnedFd) -> Result<Image, Unreadable> {
        self.made.push(Made::Picture);
        if self.unreadable {
            return Err(Unreadable);
        }
        let picture = Image::encoded(Vec::new(), 1, 1);
        self.pictures.push(picture.clone());
        Ok(picture)
    }

    fn album_art(&mut self, _: &Image, fit: ArtFit) -> Result<Option<Vec<u8>>, Unreadable> {
        self.made.push(Made::AlbumArt(fit));
        Ok(Some(vec![1; self.art_length]))
    }
}

fn music() -> SessionKey {
    SessionKey {
        package: PackageName::new("org.example.music"),
        feed: Feed::SdkTrack,
    }
}

fn radio() -> SessionKey {
    SessionKey {
        package: PackageName::new("org.example.radio"),
        feed: Feed::MediaSession(SessionTag::new("radio")),
    }
}

fn picture() -> Picture {
    let side = NonZeroU32::MIN;
    Picture::new(vec![0x89, b'P', b'N', b'G'], side, side)
}

fn side(pixels: u32) -> Option<NonZeroU32> {
    let side = NonZeroU32::new(pixels);
    assert!(side.is_some(), "a test side is zero");
    side
}

fn track(state: PlaybackState, title: &str, cover: Option<CoverId>) -> io::Result<Player> {
    let cover = match cover {
        Some(id) => {
            let (image, _nothing_is_written) = io::pipe()?;
            Some(Cover {
                id,
                image: CoverImage::Descriptor(OwnedFd::from(image)),
            })
        }
        None => None,
    };
    Ok(Player::Loaded {
        state: Some(state),
        media: Media {
            title: Some(title.to_owned()),
            artist: Some("Elin Marquardt & Kammerensemble Leipzig".to_owned()),
            album: Some("Stille Wasser".to_owned()),
            cover,
            progress: None,
        },
    })
}

fn with_picture_cover(title: &str) -> Player {
    Player::Loaded {
        state: Some(PlaybackState::Playing),
        media: Media {
            title: Some(title.to_owned()),
            artist: None,
            album: None,
            cover: Some(Cover {
                id: COVER,
                image: CoverImage::Picture(picture()),
            }),
            progress: None,
        },
    }
}

fn playing(player: &Player) -> NowPlaying<'_> {
    NowPlaying::of(player, &NO_ACTIONS, &SOURCE)
}

fn album_art_for(player: &Player, pixels: u32) -> Vec<Made> {
    side(pixels)
        .map(|side| {
            Made::AlbumArt(ArtFit {
                side,
                room: Playback::album_art_room(playing(player)),
            })
        })
        .into_iter()
        .collect()
}

fn asked(request: Option<Result<CoverRequest, io::Error>>) -> Option<CoverRequest> {
    request.map(|request| {
        request.unwrap_or_else(|error| panic!("cannot duplicate the descriptor: {error}"))
    })
}

fn art(length: usize) -> AlbumArt {
    AlbumArt::new(vec![1; length])
}

struct Vehicle {
    covers: Covers,
    reader: FakeReader,
}

impl Vehicle {
    fn new() -> Self {
        Self {
            covers: Covers::default(),
            reader: FakeReader {
                made: Vec::new(),
                pictures: Vec::new(),
                art_length: 3,
                unreadable: false,
            },
        }
    }

    fn show(&mut self, key: &SessionKey, player: &Player, side: Option<NonZeroU32>) -> Shown {
        let media = ShownMedia {
            key,
            playing: playing(player),
            app: MediaApp::OpensFullScreen,
        };
        self.covers.show(Some(media), side)
    }

    fn answer(&mut self, request: Option<CoverRequest>) -> Vec<Unreadable> {
        request.map_or_else(Vec::new, |request| {
            let made = make(&mut self.reader, request);
            self.covers.made(made)
        })
    }

    fn show_made(&mut self, key: &SessionKey, player: &Player, side: Option<NonZeroU32>) -> Shown {
        let request = asked(self.show(key, player, side).request);
        assert_eq!(self.answer(request), []);
        self.show(key, player, side)
    }

    fn made(&mut self) -> Vec<Made> {
        std::mem::take(&mut self.reader.made)
    }

    fn taskbar(&self, player: &Player, picture: Option<usize>) -> Option<ShownTrack> {
        let picture = picture.and_then(|index| self.reader.pictures.get(index).cloned());
        ShownTrack::of(playing(player), picture, None, MediaApp::OpensFullScreen)
    }
}

#[test]
fn a_cover_shows_as_its_picture_in_the_taskbar_and_as_album_art_on_the_vehicle() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "check147-de-2min", Some(COVER))?;

    let before = vehicle.show(&music(), &song, side(480));
    assert_eq!(before.taskbar, vehicle.taskbar(&song, None));
    assert_eq!(before.album_art, None);
    let request = asked(before.request);
    assert!(
        matches!(
            &request,
            Some(CoverRequest {
                source: CoverSource::Descriptor(_),
                fit: Some(_),
                ..
            })
        ),
        "{request:?}"
    );
    assert_eq!(vehicle.answer(request), []);

    let shown = vehicle.show(&music(), &song, side(480));

    let mut made = vec![Made::Picture];
    made.extend(album_art_for(&song, 480));
    assert_eq!(vehicle.made(), made);
    assert_eq!(shown.taskbar, vehicle.taskbar(&song, Some(0)));
    assert_eq!(shown.album_art, Some(art(3)));
    assert!(shown.request.is_none());
    Ok(())
}

#[test]
fn the_pictures_are_asked_for_once_while_they_are_made() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;
    assert!(vehicle.show(&music(), &song, side(480)).request.is_some());

    let again = vehicle.show(&music(), &song, side(480));

    assert!(again.request.is_none());
    Ok(())
}

#[test]
fn the_pictures_of_a_cover_are_made_once_while_the_app_sends_it_again() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;
    let _first = vehicle.show_made(&music(), &song, side(480));
    let _made_first = vehicle.made();

    let paused = track(PlaybackState::Paused, "Song", Some(COVER))?;
    let shown = vehicle.show(&music(), &paused, side(480));

    assert!(shown.request.is_none());
    assert_eq!(vehicle.made(), []);
    assert_eq!(shown.taskbar, vehicle.taskbar(&paused, Some(0)));
    assert_eq!(shown.album_art, Some(art(3)));
    Ok(())
}

#[test]
fn album_art_is_made_again_only_for_a_larger_room() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let _first = vehicle.show_made(
        &music(),
        &track(PlaybackState::Playing, "Song", Some(COVER))?,
        side(480),
    );
    let _made_first = vehicle.made();

    let longer = track(PlaybackState::Playing, "A longer song", Some(COVER))?;
    let smaller_room = vehicle.show(&music(), &longer, side(480));
    assert!(smaller_room.request.is_none());
    assert_eq!(smaller_room.album_art, Some(art(3)));

    let shorter = track(PlaybackState::Playing, "S", Some(COVER))?;
    let larger_room = vehicle.show_made(&music(), &shorter, side(480));
    assert_eq!(vehicle.made(), album_art_for(&shorter, 480));
    assert_eq!(larger_room.album_art, Some(art(3)));
    Ok(())
}

#[test]
fn album_art_is_made_again_once_it_no_longer_fits_or_for_another_side() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;
    vehicle.reader.art_length = Playback::album_art_room(playing(&song));
    let _first = vehicle.show_made(&music(), &song, side(480));
    let _made_first = vehicle.made();

    let longer = track(PlaybackState::Playing, "A longer song", Some(COVER))?;
    let _does_not_fit = vehicle.show_made(&music(), &longer, side(480));
    assert_eq!(vehicle.made(), album_art_for(&longer, 480));

    let _smaller_display = vehicle.show_made(&music(), &longer, side(240));
    assert_eq!(vehicle.made(), album_art_for(&longer, 240));
    Ok(())
}

#[test]
fn album_art_waits_for_a_side_and_is_made_from_the_picture_read_before() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;

    let without_side = vehicle.show_made(&music(), &song, None);
    assert_eq!(vehicle.made(), [Made::Picture]);
    assert_eq!(without_side.album_art, None);

    let request = asked(vehicle.show(&music(), &song, side(480)).request);
    assert!(
        matches!(
            &request,
            Some(CoverRequest {
                source: CoverSource::Picture(_),
                ..
            })
        ),
        "{request:?}"
    );
    assert_eq!(vehicle.answer(request), []);
    let with_side = vehicle.show(&music(), &song, side(480));
    assert_eq!(vehicle.made(), album_art_for(&song, 480));
    assert_eq!(with_side.album_art, Some(art(3)));
    Ok(())
}

#[test]
fn the_same_cover_id_sent_by_another_app_is_another_cover() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;
    let _first = vehicle.show_made(&music(), &song, side(480));
    let _made_first = vehicle.made();

    let station = track(PlaybackState::Playing, "Station", Some(COVER))?;
    let shown = vehicle.show_made(&radio(), &station, side(480));

    let mut made = vec![Made::Picture];
    made.extend(album_art_for(&station, 480));
    assert_eq!(vehicle.made(), made);
    assert_eq!(shown.taskbar, vehicle.taskbar(&station, Some(1)));
    Ok(())
}

#[test]
fn a_cover_shown_again_after_another_track_is_read_again() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;
    let _first = vehicle.show_made(&music(), &song, None);
    let interlude = track(PlaybackState::Playing, "Interlude", None)?;
    let _without_cover = vehicle.show_made(&music(), &interlude, None);
    let _made_before = vehicle.made();

    let _again = vehicle.show_made(&music(), &song, None);

    assert_eq!(vehicle.made(), [Made::Picture]);
    Ok(())
}

#[test]
fn pictures_made_for_a_cover_no_longer_shown_are_dropped() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;
    let late = asked(vehicle.show(&music(), &song, side(480)).request);
    let station = track(PlaybackState::Playing, "Station", Some(COVER))?;
    let _switched = vehicle.show(&radio(), &station, side(480));

    assert_eq!(vehicle.answer(late), []);

    let shown = vehicle.show(&radio(), &station, side(480));
    assert_eq!(shown.taskbar, vehicle.taskbar(&station, None));
    assert_eq!(shown.album_art, None);
    Ok(())
}

#[test]
fn a_cover_that_cannot_be_read_is_reported_once_and_the_track_shows_without_it() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    vehicle.reader.unreadable = true;
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;

    let request = asked(vehicle.show(&music(), &song, side(480)).request);
    assert_eq!(vehicle.answer(request), [Unreadable]);

    let shown = vehicle.show(&music(), &song, side(240));
    assert!(shown.request.is_none());
    assert_eq!(shown.taskbar, vehicle.taskbar(&song, None));
    assert_eq!(shown.album_art, None);
    Ok(())
}

#[test]
fn a_cover_sent_as_a_picture_is_made_into_album_art_without_reading_it() {
    let mut vehicle = Vehicle::new();
    let song = with_picture_cover("Cape Horn Lights");

    let request = asked(vehicle.show(&radio(), &song, side(480)).request);
    assert!(
        matches!(
            &request,
            Some(CoverRequest {
                source: CoverSource::Picture(_),
                ..
            })
        ),
        "{request:?}"
    );
    assert_eq!(vehicle.answer(request), []);
    let shown = vehicle.show(&radio(), &song, side(480));

    assert_eq!(vehicle.made(), album_art_for(&song, 480));
    assert_eq!(shown.album_art, Some(art(3)));
    assert_ne!(shown.taskbar, vehicle.taskbar(&song, None));
}

#[test]
fn the_app_icon_shows_without_a_cover_as_the_same_image_each_time() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let source = SourceApp {
        icon: Some(picture()),
        ..SOURCE.clone()
    };
    let song = track(PlaybackState::Playing, "Song", None)?;
    let shown = |vehicle: &mut Vehicle| {
        let media = ShownMedia {
            key: &music(),
            playing: NowPlaying::of(&song, &NO_ACTIONS, &source),
            app: MediaApp::OpensFullScreen,
        };
        vehicle.covers.show(Some(media), side(480)).taskbar
    };

    let first = shown(&mut vehicle);
    let again = shown(&mut vehicle);

    assert_eq!(first, again);
    assert_ne!(first, vehicle.taskbar(&song, None));
    assert_eq!(vehicle.made(), []);
    Ok(())
}

#[test]
fn no_media_hides_the_track_and_shows_no_album_art() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", Some(COVER))?;
    let _first = vehicle.show_made(&music(), &song, side(480));
    let _made_first = vehicle.made();

    let shown = vehicle.covers.show(None, side(480));

    assert!(shown.request.is_none());
    assert_eq!(vehicle.made(), []);
    assert_eq!(shown.taskbar, None);
    assert_eq!(shown.album_art, None);
    Ok(())
}

#[test]
fn the_taskbar_track_carries_whether_its_app_opens_full_screen() -> io::Result<()> {
    let mut vehicle = Vehicle::new();
    let song = track(PlaybackState::Playing, "Song", None)?;

    for app in [MediaApp::OpensFullScreen, MediaApp::StaysOnDevice] {
        let media = ShownMedia {
            key: &music(),
            playing: NowPlaying::of(&song, &NO_ACTIONS, &SOURCE),
            app,
        };
        let shown = vehicle.covers.show(Some(media), side(480)).taskbar;
        let playing = NowPlaying::of(&song, &NO_ACTIONS, &SOURCE);
        assert_eq!(shown, ShownTrack::of(playing, None, None, app));
    }
    Ok(())
}

#[test]
fn hidden_media_app_is_not_marked_openable_in_now_playing() {
    let provider = ProviderId::new("org.example.music/.Projected");
    let shown_policy = AppAccessPolicy::new();
    let locked_policy =
        AppAccessPolicy::new().with(AppAccessKey::provider(provider.clone()), AppAccess::Locked);
    let hidden_policy =
        AppAccessPolicy::new().with(AppAccessKey::provider(provider.clone()), AppAccess::Hidden);

    assert_eq!(
        media_app_for_provider(Some(&provider), &shown_policy),
        MediaApp::OpensFullScreen
    );
    assert_eq!(
        media_app_for_provider(Some(&provider), &locked_policy),
        MediaApp::OpensFullScreen
    );
    assert_eq!(
        media_app_for_provider(Some(&provider), &hidden_policy),
        MediaApp::StaysOnDevice
    );
    assert_eq!(
        media_app_for_provider(None, &shown_policy),
        MediaApp::StaysOnDevice
    );
}
