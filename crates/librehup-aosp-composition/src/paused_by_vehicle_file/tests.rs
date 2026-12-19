// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use librehup_media_core::PackageName;
use librehup_media_sessions::{Feed, PausedByVehicleStore, SessionKey, SessionTag};

use super::{PausedByVehicleError, PausedByVehicleFile};
use crate::private_file::tests::scratch_file;

fn session(package: &str, tag: &str) -> SessionKey {
    SessionKey {
        package: PackageName::new(package),
        feed: Feed::MediaSession(SessionTag::new(tag)),
    }
}

fn track(package: &str) -> SessionKey {
    SessionKey {
        package: PackageName::new(package),
        feed: Feed::SdkTrack,
    }
}

#[test]
fn a_missing_file_lists_no_session() {
    let mut file = PausedByVehicleFile(scratch_file("paused-by-vehicle-missing"));

    assert!(matches!(file.read(), Ok(paused) if paused.is_empty()));
}

#[test]
fn saved_sessions_read_back_and_replace_the_sessions_before_them() {
    let mut file = PausedByVehicleFile(scratch_file("paused-by-vehicle-saved"));
    let earlier = BTreeSet::from([track("de.danoeh.antennapod")]);
    let later = BTreeSet::from([
        session("org.videolan.vlc", "VLC"),
        session("org.videolan.vlc", "tag with \"quotes\" and = signs"),
        track("org.example.radio"),
    ]);

    for paused in [earlier, later, BTreeSet::new()] {
        assert!(file.save(&paused).is_ok());
        assert_eq!(file.read().ok(), Some(paused));
    }
}

#[test]
fn a_file_that_is_no_list_of_sessions_is_malformed() {
    let mut file = PausedByVehicleFile(scratch_file("paused-by-vehicle-malformed"));
    for text in [
        "session = 3",
        "[[session]]\nfeed = \"sdk-track\"",
        "[[session]]\npackage = \"org.videolan.vlc\"\nfeed = \"radio\"",
        "[[session]]\npackage = \"org.videolan.vlc\"\nfeed = \"media-session\"",
    ] {
        file.0
            .replace(text)
            .unwrap_or_else(|error| panic!("{error}"));

        let read = file.read();

        assert!(
            matches!(read, Err(PausedByVehicleError::Malformed(_))),
            "{text:?}"
        );
    }
}
