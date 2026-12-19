// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_protocol::Message;
use prost::{Message as _, length_delimiter_len};

use crate::playback::{Metadata, Status, VehicleState};

pub(crate) const STATUS: u16 = 0x8001;
pub(crate) const METADATA: u16 = 0x8003;

#[derive(prost::Message)]
pub(crate) struct Channel {
    #[prost(message, optional, tag = "9")]
    pub(crate) media_playback: Option<Descriptor>,
}

#[derive(prost::Message)]
pub(crate) struct Descriptor {}

#[derive(prost::Message)]
struct MediaPlaybackStatus {
    #[prost(int32, optional, tag = "1")]
    state: Option<i32>,
    #[prost(string, optional, tag = "2")]
    source: Option<String>,
    #[prost(uint32, optional, tag = "3")]
    position_seconds: Option<u32>,
}

#[derive(prost::Message)]
struct MediaPlaybackMetadata {
    #[prost(string, optional, tag = "1")]
    title: Option<String>,
    #[prost(string, optional, tag = "2")]
    artist: Option<String>,
    #[prost(string, optional, tag = "3")]
    album: Option<String>,
    #[prost(bytes = "vec", optional, tag = "4")]
    album_art: Option<Vec<u8>>,
    #[prost(uint32, optional, tag = "6")]
    duration_seconds: Option<u32>,
}

pub(crate) fn encode_status(status: Status, source: Option<&str>) -> Vec<u8> {
    let mut message = MediaPlaybackStatus {
        state: Some(state_value(status.state)),
        source: source.map(str::to_owned),
        position_seconds: status.seconds,
    };
    if let Some(excess) = (message.encoded_len())
        .checked_sub(Message::MAX_SINGLE_FRAGMENT_BODY)
        .filter(|&excess| excess > 0)
        && let Some(source) = &mut message.source
    {
        let kept = source.len().saturating_sub(excess);
        source.truncate(source.floor_char_boundary(kept));
    }
    message.encode_to_vec()
}

pub(crate) fn encode_metadata(metadata: &Metadata) -> Vec<u8> {
    metadata_message(metadata).encode_to_vec()
}

pub(crate) fn album_art_room(metadata: &Metadata) -> usize {
    let empty_art = MediaPlaybackMetadata {
        album_art: Some(Vec::new()),
        ..metadata_message(metadata)
    };
    let free =
        Message::MAX_SINGLE_FRAGMENT_BODY - empty_art.encoded_len() + length_delimiter_len(0);
    let fewest = free - length_delimiter_len(free);
    (fewest + 1..=free)
        .rev()
        .find(|&art| art + length_delimiter_len(art) <= free)
        .unwrap_or(fewest)
}

fn metadata_message(metadata: &Metadata) -> MediaPlaybackMetadata {
    let mut message = MediaPlaybackMetadata {
        title: Some(metadata.title.clone().unwrap_or_default()),
        artist: Some(metadata.artist.clone().unwrap_or_default()),
        album: Some(metadata.album.clone().unwrap_or_default()),
        album_art: Some(Vec::new()),
        duration_seconds: metadata.duration.and_then(whole_seconds),
    };
    while let Some(excess) = message
        .encoded_len()
        .checked_sub(Message::MAX_SINGLE_FRAGMENT_BODY)
        .filter(|&excess| excess > 0)
        && let Some(longest) = [&mut message.title, &mut message.artist, &mut message.album]
            .into_iter()
            .flatten()
            .max_by_key(|name| name.len())
            .filter(|name| !name.is_empty())
    {
        longest.truncate(longest.floor_char_boundary(longest.len().saturating_sub(excess)));
    }
    message.album_art = metadata.album_art.as_ref().map(|art| art.bytes().to_vec());
    message
}

pub(crate) fn whole_seconds(duration: Duration) -> Option<u32> {
    u32::try_from(duration.as_secs()).ok()
}

const fn state_value(state: VehicleState) -> i32 {
    match state {
        VehicleState::Stopped => 1,
        VehicleState::Playing => 2,
        VehicleState::Paused => 3,
    }
}
