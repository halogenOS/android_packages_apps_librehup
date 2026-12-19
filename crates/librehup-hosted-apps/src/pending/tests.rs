// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::sync::Arc;

use librehup_media_core::{MediaAction, Player};

use crate::{BindingId, HostedTrack, PendingTracks, TrackArrival};

const BINDING: BindingId = BindingId::new(1);

fn no_media(action_count: usize) -> HostedTrack {
    HostedTrack {
        player: Player::NoMedia,
        actions: [
            MediaAction::Play,
            MediaAction::Pause,
            MediaAction::SkipToNext,
        ]
        .into_iter()
        .take(action_count)
        .collect::<BTreeSet<_>>(),
    }
}

#[test]
fn tracks_sent_before_the_record_reads_them_post_one_arrival_with_the_newest() {
    let tracks = Arc::new(PendingTracks::default());

    let arrival = tracks.replace(BINDING, no_media(1));
    let later = tracks.replace(BINDING, no_media(2));

    assert!(later.is_none());
    let newest = arrival
        .and_then(TrackArrival::take)
        .unwrap_or_else(|| panic!("no pending track"));
    assert_eq!(newest.actions.len(), 2);
}

#[test]
fn a_track_after_the_record_read_the_last_one_posts_a_new_arrival() {
    let tracks = Arc::new(PendingTracks::default());
    let first = tracks.replace(BINDING, no_media(1));
    assert!(first.and_then(TrackArrival::take).is_some());

    let next = tracks.replace(BINDING, no_media(2));

    assert_eq!(next.map(|arrival| arrival.binding()), Some(BINDING));
}

#[test]
fn a_dropped_arrival_drops_its_pending_track() {
    let tracks = Arc::new(PendingTracks::default());
    drop(tracks.replace(BINDING, no_media(1)));

    let next = tracks.replace(BINDING, no_media(2));

    let pending = next
        .and_then(TrackArrival::take)
        .unwrap_or_else(|| panic!("no pending track"));
    assert_eq!(pending.actions.len(), 2);
}

#[test]
fn each_binding_has_its_own_pending_track() {
    let tracks = Arc::new(PendingTracks::default());
    let first = tracks.replace(BINDING, no_media(1));

    let other = tracks.replace(BindingId::new(2), no_media(2));

    assert!(first.is_some());
    assert_eq!(
        other.map(|arrival| arrival.binding()),
        Some(BindingId::new(2))
    );
}
