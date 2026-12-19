// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod playback;
mod position;
mod wire;

use std::convert::Infallible;
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_registry::ServiceEvent;
use prost::Message as _;

pub use playback::{AlbumArt, ClockReading, Playback};

use playback::Status;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaybackEvent {
    Opened,
    OpenRefused,
}

impl ServiceEvent for PlaybackEvent {}

#[derive(Default)]
pub struct PlaybackService {
    shown: Option<Shown>,
}

struct Shown {
    playback: Playback,
    status: Status,
}

impl PlaybackService {
    #[must_use]
    pub fn select(offers: &[Offer]) -> Option<(ChannelId, Self)> {
        offers
            .iter()
            .find(|offer| {
                wire::Channel::decode(offer.record.as_slice())
                    .is_ok_and(|descriptor| descriptor.media_playback.is_some())
            })
            .map(|offer| (offer.channel, Self::default()))
    }

    fn show(
        &mut self,
        playback: Playback,
        shown: Option<Status>,
        now: Duration,
        out: &mut Outbox<PlaybackEvent>,
    ) {
        let status = playback.status_at(now);
        if shown != Some(status) {
            out.send(wire::STATUS, wire::encode_status(status, playback.source()));
        }
        self.shown = Some(Shown { playback, status });
    }
}

impl Service for PlaybackService {
    type Command = Playback;
    type Event = PlaybackEvent;
    type Error = Infallible;

    fn opened(
        &mut self,
        _now: Duration,
        out: &mut Outbox<PlaybackEvent>,
    ) -> Result<(), Infallible> {
        out.emit(PlaybackEvent::Opened);
        Ok(())
    }

    fn refused(&mut self, out: &mut Outbox<PlaybackEvent>) {
        out.emit(PlaybackEvent::OpenRefused);
    }

    fn receive(
        &mut self,
        _message: &Message,
        _now: Duration,
        _out: &mut Outbox<PlaybackEvent>,
    ) -> Result<(), Infallible> {
        Ok(())
    }

    fn command(
        &mut self,
        playback: Playback,
        now: Duration,
        out: &mut Outbox<PlaybackEvent>,
    ) -> Result<(), Infallible> {
        let shown = self.shown.take();
        if shown
            .as_ref()
            .is_none_or(|shown| shown.playback.metadata() != playback.metadata())
        {
            out.send(wire::METADATA, wire::encode_metadata(playback.metadata()));
        }
        let sent = shown
            .filter(|shown| shown.playback.source() == playback.source())
            .map(|shown| shown.status);
        self.show(playback, sent, now, out);
        Ok(())
    }

    fn deadline(&self) -> Option<Duration> {
        let shown = self.shown.as_ref()?;
        shown.playback.next_second_after(shown.status)
    }

    fn advance(
        &mut self,
        now: Duration,
        out: &mut Outbox<PlaybackEvent>,
    ) -> Result<(), Infallible> {
        if let Some(Shown { playback, status }) = self.shown.take() {
            self.show(playback, Some(status), now, out);
        }
        Ok(())
    }
}
