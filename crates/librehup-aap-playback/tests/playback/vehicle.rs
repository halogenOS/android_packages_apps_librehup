// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_playback::{Playback, PlaybackEvent, PlaybackService};
use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use prost::Message as _;

pub const STOPPED: i32 = 1;
pub const PLAYING: i32 = 2;
pub const PAUSED: i32 = 3;

const STATUS: u16 = 0x8001;
const METADATA: u16 = 0x8003;

#[derive(prost::Message)]
pub struct Channel {
    #[prost(uint32, required, tag = "1")]
    pub id: u32,
    #[prost(message, optional, tag = "2")]
    pub sensor: Option<Listed>,
    #[prost(message, optional, tag = "9")]
    pub media_playback: Option<Listed>,
}

#[derive(prost::Message)]
pub struct Listed {}

#[derive(PartialEq, prost::Message)]
pub struct Status {
    #[prost(int32, optional, tag = "1")]
    pub state: Option<i32>,
    #[prost(string, optional, tag = "2")]
    pub source: Option<String>,
    #[prost(uint32, optional, tag = "3")]
    pub position_seconds: Option<u32>,
}

#[derive(PartialEq, prost::Message)]
pub struct Metadata {
    #[prost(string, optional, tag = "1")]
    pub title: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub artist: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub album: Option<String>,
    #[prost(bytes = "vec", optional, tag = "4")]
    pub album_art: Option<Vec<u8>>,
    #[prost(uint32, optional, tag = "6")]
    pub duration_seconds: Option<u32>,
}

#[derive(Debug, PartialEq)]
pub enum Sent {
    Status(Status),
    Metadata(Metadata),
}

pub const SOURCE: &str = "Elbphilharmonie";

pub fn status(state: i32, position_seconds: Option<u32>) -> Sent {
    Sent::Status(Status {
        state: Some(state),
        source: Some(SOURCE.to_owned()),
        position_seconds,
    })
}

pub fn status_without_source(state: i32) -> Sent {
    Sent::Status(Status {
        state: Some(state),
        source: None,
        position_seconds: None,
    })
}

pub fn channel(number: u32) -> ChannelId {
    ChannelId::advertised(number).unwrap_or_else(|| panic!("channel {number} is not advertised"))
}

pub fn offer(channel_id: ChannelId, descriptor: &Channel) -> Offer {
    Offer {
        channel: channel_id,
        record: descriptor.encode_to_vec(),
    }
}

pub fn listing_playback(number: u32) -> Channel {
    Channel {
        id: number,
        sensor: None,
        media_playback: Some(Listed {}),
    }
}

pub struct Vehicle {
    service: PlaybackService,
    channel: ChannelId,
}

impl Vehicle {
    pub fn opened() -> Self {
        let channel = channel(6);
        let Some((selected, mut service)) =
            PlaybackService::select(&[offer(channel, &listing_playback(6))])
        else {
            panic!("the listed media playback service was not selected");
        };
        assert_eq!(selected, channel);
        let mut out = Outbox::new(channel);
        assert_eq!(service.opened(Duration::ZERO, &mut out), Ok(()));
        let (messages, events) = out.into_parts();
        assert_eq!(messages, []);
        assert_eq!(events, [PlaybackEvent::Opened]);
        Self { service, channel }
    }

    pub fn show(&mut self, playback: Playback, now: Duration) -> Vec<Sent> {
        let mut out = Outbox::new(self.channel);
        assert_eq!(self.service.command(playback, now, &mut out), Ok(()));
        self.sent(out)
    }

    pub fn body_lengths(&mut self, playback: Playback, now: Duration) -> Vec<usize> {
        self.bodies(playback, now).iter().map(Vec::len).collect()
    }

    pub fn bodies(&mut self, playback: Playback, now: Duration) -> Vec<Vec<u8>> {
        let mut out = Outbox::new(self.channel);
        assert_eq!(self.service.command(playback, now, &mut out), Ok(()));
        let (messages, events) = out.into_parts();
        assert_eq!(events, []);
        messages
            .iter()
            .map(|message| message.body().to_vec())
            .collect()
    }

    pub fn advance(&mut self, now: Duration) -> Vec<Sent> {
        let mut out = Outbox::new(self.channel);
        assert_eq!(self.service.advance(now, &mut out), Ok(()));
        self.sent(out)
    }

    pub fn deadline(&self) -> Option<Duration> {
        self.service.deadline()
    }

    fn sent(&self, out: Outbox<PlaybackEvent>) -> Vec<Sent> {
        let (messages, events) = out.into_parts();
        assert_eq!(events, []);
        messages
            .iter()
            .map(|message| self.decode(message))
            .collect()
    }

    fn decode(&self, message: &Message) -> Sent {
        assert_eq!(message.channel(), self.channel.number());
        assert!(message.is_encrypted());
        assert!(!message.is_control());
        let decoded = match message.id() {
            STATUS => Status::decode(message.body()).map(Sent::Status),
            METADATA => Metadata::decode(message.body()).map(Sent::Metadata),
            id => panic!("the vehicle got message {id:#06x}"),
        };
        decoded.unwrap_or_else(|error| panic!("the vehicle cannot read {message:?}: {error}"))
    }
}
