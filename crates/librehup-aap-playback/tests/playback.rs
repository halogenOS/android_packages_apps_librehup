// SPDX-License-Identifier: GPL-3.0-only
#[path = "playback/vehicle.rs"]
mod vehicle;

use std::collections::BTreeSet;
use std::time::Duration;

use librehup_aap_playback::{AlbumArt, ClockReading, Playback, PlaybackEvent, PlaybackService};
use librehup_aap_protocol::{Message, Outbox, Service};
use librehup_media_core::{
    Media, NowPlaying, PackageName, PlaybackState, Player, Progress, SourceApp,
};
use vehicle::{
    Channel, Listed, Metadata, PAUSED, PLAYING, SOURCE, STOPPED, Sent, Vehicle, channel,
    listing_playback, offer, status, status_without_source,
};

const READ_AT: ClockReading = ClockReading {
    device: Duration::from_millis(100_500),
    session: Duration::from_secs(10),
};

fn progress(duration: u64, position_ms: u64, speed: f32) -> Progress {
    Progress::new(
        Duration::from_secs(duration),
        Duration::from_millis(position_ms),
        Duration::from_secs(100),
        speed,
    )
    .unwrap_or_else(|| panic!("speed {speed} is not finite"))
}

fn source_named(label: &str) -> SourceApp {
    SourceApp {
        package: PackageName::new("org.example.concerts"),
        label: label.to_owned(),
        icon: None,
    }
}

fn source() -> SourceApp {
    source_named(SOURCE)
}

fn player(state: Option<PlaybackState>, progress: Option<Progress>) -> Player {
    Player::Loaded {
        state,
        media: Media {
            title: Some("check147-de-2min".to_owned()),
            artist: Some("Elin Marquardt & Kammerensemble Leipzig".to_owned()),
            album: Some("Stille Wasser".to_owned()),
            cover: None,
            progress,
        },
    }
}

fn playback_of(player: &Player, album_art: Option<AlbumArt>) -> Playback {
    Playback::of(
        NowPlaying::of(player, &BTreeSet::new(), &source()),
        album_art,
        READ_AT,
    )
}

fn playing(progress: Progress) -> Playback {
    playback_of(&player(Some(PlaybackState::Playing), Some(progress)), None)
}

fn at(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

#[test]
fn the_first_offer_that_lists_the_service_is_selected() {
    let sensors = Channel {
        id: 2,
        sensor: Some(Listed {}),
        media_playback: None,
    };
    let offers = [
        offer(channel(2), &sensors),
        offer(channel(5), &listing_playback(5)),
        offer(channel(6), &listing_playback(6)),
    ];

    let selected = PlaybackService::select(&offers).map(|(channel, _)| channel);

    assert_eq!(selected, Some(channel(5)));
    assert!(PlaybackService::select(&offers[..1]).is_none());
}

#[test]
fn a_refused_open_is_reported() {
    let Some((channel, mut service)) =
        PlaybackService::select(&[offer(channel(6), &listing_playback(6))])
    else {
        panic!("the listed media playback service was not selected");
    };
    let mut out = Outbox::new(channel);

    service.refused(&mut out);

    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, [PlaybackEvent::OpenRefused]);
}

#[test]
fn a_playing_track_sends_its_metadata_then_its_position_at_the_command() {
    let mut vehicle = Vehicle::opened();
    let player = player(
        Some(PlaybackState::Playing),
        Some(progress(120, 47_000, 1.0)),
    );
    let album_art = AlbumArt::new(vec![0x89, b'P', b'N', b'G']);

    let sent = vehicle.show(playback_of(&player, Some(album_art)), at(10_200));

    assert_eq!(
        sent,
        [
            Sent::Metadata(Metadata {
                title: Some("check147-de-2min".to_owned()),
                artist: Some("Elin Marquardt & Kammerensemble Leipzig".to_owned()),
                album: Some("Stille Wasser".to_owned()),
                album_art: Some(vec![0x89, b'P', b'N', b'G']),
                duration_seconds: Some(120),
            }),
            status(PLAYING, Some(47)),
        ]
    );
    assert_eq!(vehicle.deadline(), Some(at(10_500)));
}

#[test]
fn while_playing_the_position_is_sent_again_at_each_whole_second() {
    let mut vehicle = Vehicle::opened();
    let _first = vehicle.show(playing(progress(120, 47_000, 1.0)), at(10_000));

    assert_eq!(vehicle.advance(at(10_500)), [status(PLAYING, Some(48))]);
    assert_eq!(vehicle.deadline(), Some(at(11_500)));
    assert_eq!(vehicle.advance(at(13_700)), [status(PLAYING, Some(51))]);
    assert_eq!(vehicle.deadline(), Some(at(14_500)));
}

#[test]
fn the_speed_of_the_track_sets_when_the_next_second_comes() {
    let mut vehicle = Vehicle::opened();

    let sent = vehicle.show(playing(progress(120, 46_500, 2.0)), at(10_000));

    assert_eq!(sent.last(), Some(&status(PLAYING, Some(47))));
    assert_eq!(vehicle.deadline(), Some(at(10_250)));
}

#[test]
fn the_next_second_is_sent_at_the_first_nanosecond_that_reaches_it() {
    let mut vehicle = Vehicle::opened();
    let _first = vehicle.show(playing(progress(120, 47_000, 1.1)), at(10_000));
    let Some(deadline) = vehicle.deadline() else {
        panic!("a playing track has no next second");
    };

    let just_before = deadline.saturating_sub(Duration::from_nanos(1));
    assert_eq!(vehicle.advance(just_before), []);
    assert_eq!(vehicle.deadline(), Some(deadline));
    assert_eq!(vehicle.advance(deadline), [status(PLAYING, Some(48))]);
}

#[test]
fn a_speed_that_does_not_move_forward_holds_the_position() {
    for speed in [-1.0, 0.0, f32::MIN_POSITIVE / 2.0] {
        let mut vehicle = Vehicle::opened();

        let sent = vehicle.show(playing(progress(120, 47_000, speed)), at(60_000));

        assert_eq!(sent.last(), Some(&status(PLAYING, Some(47))), "{speed}");
        assert_eq!(vehicle.deadline(), None, "{speed}");
    }
}

#[test]
fn a_speed_past_the_end_of_the_track_sends_its_end_and_no_further_second() {
    let mut vehicle = Vehicle::opened();

    let sent = vehicle.show(playing(progress(120, 47_000, 3.0e7)), at(10_000));

    assert_eq!(sent.last(), Some(&status(PLAYING, Some(120))));
    assert_eq!(vehicle.deadline(), None);
}

#[test]
fn the_position_stops_at_the_end_of_the_track() {
    let mut vehicle = Vehicle::opened();
    let _first = vehicle.show(playing(progress(48, 47_000, 1.0)), at(10_000));

    assert_eq!(vehicle.advance(at(10_500)), [status(PLAYING, Some(48))]);
    assert_eq!(vehicle.deadline(), None);

    let past_the_end = vehicle.show(playing(progress(48, 50_000, 1.0)), at(20_000));
    assert_eq!(past_the_end, []);
}

#[test]
fn every_state_of_the_app_shows_as_one_of_the_three_states_of_the_vehicle() {
    let states = [
        (Some(PlaybackState::Playing), PLAYING, Some(at(10_500))),
        (Some(PlaybackState::Buffering), PLAYING, None),
        (Some(PlaybackState::Connecting), PLAYING, None),
        (Some(PlaybackState::SkippingToPrevious), PLAYING, None),
        (Some(PlaybackState::SkippingToNext), PLAYING, None),
        (Some(PlaybackState::Paused), PAUSED, None),
        (None, PAUSED, None),
        (Some(PlaybackState::Stopped), STOPPED, None),
        (Some(PlaybackState::Error), STOPPED, None),
    ];

    for (state, shown, deadline) in states {
        let mut vehicle = Vehicle::opened();
        let player = player(state, Some(progress(120, 47_000, 1.0)));

        let sent = vehicle.show(playback_of(&player, None), at(10_000));

        assert_eq!(sent.last(), Some(&status(shown, Some(47))), "{state:?}");
        assert_eq!(vehicle.deadline(), deadline, "{state:?}");
    }
}

#[test]
fn a_position_that_holds_is_not_moved_on_by_the_time_since_it_was_taken() {
    let mut vehicle = Vehicle::opened();
    let player = player(
        Some(PlaybackState::Buffering),
        Some(progress(120, 47_900, 1.0)),
    );

    let sent = vehicle.show(playback_of(&player, None), at(60_000));

    assert_eq!(sent.last(), Some(&status(PLAYING, Some(47))));
}

#[test]
fn no_media_stops_the_vehicle_and_clears_the_metadata_it_shows() {
    let mut vehicle = Vehicle::opened();
    let _first = vehicle.show(playing(progress(120, 47_000, 1.0)), at(10_000));
    let no_media = Playback::of(NowPlaying::NoMedia, Some(AlbumArt::new(vec![1])), READ_AT);

    let sent = vehicle.show(no_media, at(11_000));

    assert_eq!(
        sent,
        [
            Sent::Metadata(Metadata {
                title: Some(String::new()),
                artist: Some(String::new()),
                album: Some(String::new()),
                album_art: None,
                duration_seconds: None,
            }),
            status_without_source(STOPPED),
        ]
    );
    assert_eq!(vehicle.deadline(), None);
}

#[test]
fn a_track_without_names_album_art_or_progress_leaves_them_out() {
    let mut vehicle = Vehicle::opened();
    let player = Player::Loaded {
        state: Some(PlaybackState::Playing),
        media: Media {
            title: Some("Radio".to_owned()),
            artist: None,
            album: None,
            cover: None,
            progress: None,
        },
    };

    let sent = vehicle.show(playback_of(&player, None), at(10_000));

    assert_eq!(
        sent,
        [
            Sent::Metadata(Metadata {
                title: Some("Radio".to_owned()),
                artist: Some(String::new()),
                album: Some(String::new()),
                album_art: None,
                duration_seconds: None,
            }),
            status(PLAYING, None),
        ]
    );
    assert_eq!(vehicle.deadline(), None);
}

#[test]
fn only_the_message_whose_contents_changed_is_sent_again() {
    let mut vehicle = Vehicle::opened();
    let paused = |position_ms| {
        playback_of(
            &player(
                Some(PlaybackState::Paused),
                Some(progress(120, position_ms, 1.0)),
            ),
            None,
        )
    };
    let _first = vehicle.show(paused(47_000), at(10_000));

    assert_eq!(vehicle.show(paused(47_600), at(10_100)), []);

    let renamed = Player::Loaded {
        state: Some(PlaybackState::Paused),
        media: Media {
            title: Some("check148".to_owned()),
            artist: None,
            album: None,
            cover: None,
            progress: Some(progress(120, 47_000, 1.0)),
        },
    };
    let sent = vehicle.show(playback_of(&renamed, None), at(10_200));
    assert!(matches!(sent.as_slice(), [Sent::Metadata(_)]), "{sent:?}");

    let resumed = vehicle.show(playing(progress(120, 47_000, 1.0)), at(10_300));
    assert!(matches!(
        resumed.as_slice(),
        [Sent::Metadata(_), Sent::Status(_)]
    ));
}

fn metadata_length(player: &Player, length: usize) -> usize {
    let playback = playback_of(player, Some(AlbumArt::new(vec![0; length])));
    match Vehicle::opened().body_lengths(playback, at(10_000)).first() {
        Some(&metadata) => metadata,
        None => panic!("no metadata was sent"),
    }
}

fn titled(title: String) -> Player {
    Player::Loaded {
        state: Some(PlaybackState::Playing),
        media: Media {
            title: Some(title),
            artist: None,
            album: None,
            cover: None,
            progress: None,
        },
    }
}

#[test]
fn album_art_of_the_room_is_the_largest_that_keeps_the_metadata_in_one_fragment() {
    let players = (16_230..16_260)
        .map(|length| titled("t".repeat(length)))
        .chain([
            titled("ä".repeat(Message::MAX_SINGLE_FRAGMENT_BODY)),
            player(
                Some(PlaybackState::Playing),
                Some(progress(120, 47_000, 1.0)),
            ),
        ]);

    for player in players {
        let room = Playback::album_art_room(NowPlaying::of(&player, &BTreeSet::new(), &source()));

        assert!(metadata_length(&player, room) <= Message::MAX_SINGLE_FRAGMENT_BODY);
        assert!(metadata_length(&player, room + 1) > Message::MAX_SINGLE_FRAGMENT_BODY);
    }
}

#[test]
fn a_name_longer_than_a_fragment_is_cut_at_a_character() {
    let long = "ä".repeat(Message::MAX_SINGLE_FRAGMENT_BODY);
    let mut vehicle = Vehicle::opened();

    let sent = vehicle.show(playback_of(&titled(long.clone()), None), at(10_000));

    let [
        Sent::Metadata(Metadata {
            title: Some(title), ..
        }),
        ..,
    ] = sent.as_slice()
    else {
        panic!("no metadata was sent: {sent:?}");
    };
    assert_ne!(title, "");
    assert!(long.starts_with(title.as_str()));
    assert!(title.len() < Message::MAX_SINGLE_FRAGMENT_BODY);
}

#[test]
fn the_status_names_the_app_in_field_2_as_its_source() {
    let mut vehicle = Vehicle::opened();
    let player = player(Some(PlaybackState::Paused), None);

    let bodies = vehicle.bodies(playback_of(&player, None), at(10_000));

    let Some(status) = bodies.last() else {
        panic!("no status was sent");
    };
    let length = u8::try_from(SOURCE.len())
        .unwrap_or_else(|_| panic!("{SOURCE} needs a longer length prefix"));
    let mut field = vec![0x12, length];
    field.extend_from_slice(SOURCE.as_bytes());
    assert_eq!(status.as_slice(), [&[0x08, 0x03][..], &field].concat());
}

#[test]
fn a_track_without_a_title_sends_an_empty_title_and_names_its_app() {
    let mut vehicle = Vehicle::opened();
    let player = Player::Loaded {
        state: Some(PlaybackState::Playing),
        media: Media {
            title: None,
            artist: Some("Southern Drift".to_owned()),
            album: None,
            cover: None,
            progress: None,
        },
    };

    let sent = vehicle.show(playback_of(&player, None), at(10_000));

    assert_eq!(
        sent,
        [
            Sent::Metadata(Metadata {
                title: Some(String::new()),
                artist: Some("Southern Drift".to_owned()),
                album: Some(String::new()),
                album_art: None,
                duration_seconds: None,
            }),
            status(PLAYING, None),
        ]
    );
}

#[test]
fn the_same_track_of_another_app_sends_the_status_again() {
    let mut vehicle = Vehicle::opened();
    let player = player(Some(PlaybackState::Paused), None);
    let _first = vehicle.show(playback_of(&player, None), at(10_000));
    let other = source_named("Konzerthaus");

    let sent = vehicle.show(
        Playback::of(
            NowPlaying::of(&player, &BTreeSet::new(), &other),
            None,
            READ_AT,
        ),
        at(10_100),
    );

    assert_eq!(
        sent,
        [Sent::Status(vehicle::Status {
            state: Some(PAUSED),
            source: Some("Konzerthaus".to_owned()),
            position_seconds: None,
        })]
    );
}

#[test]
fn a_source_name_longer_than_a_fragment_is_cut_at_a_character() {
    let long = "ä".repeat(Message::MAX_SINGLE_FRAGMENT_BODY);
    let named = source_named(&long);
    let player = player(Some(PlaybackState::Paused), None);
    let mut vehicle = Vehicle::opened();

    let sent = vehicle.show(
        Playback::of(
            NowPlaying::of(&player, &BTreeSet::new(), &named),
            None,
            READ_AT,
        ),
        at(10_000),
    );

    let Some(Sent::Status(vehicle::Status {
        source: Some(source),
        ..
    })) = sent.last()
    else {
        panic!("no status with a source was sent: {sent:?}");
    };
    assert_ne!(source, "");
    assert!(long.starts_with(source.as_str()));
    assert!(source.len() < Message::MAX_SINGLE_FRAGMENT_BODY);
}
