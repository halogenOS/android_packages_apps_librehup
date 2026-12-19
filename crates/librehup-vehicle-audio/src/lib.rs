// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::time::Duration;

use librehup_aap_control::{AudioFocus, SoundRole};
use librehup_aap_media::{
    AudioCommand, AudioEvent, AudioFormat, AudioSinkKind, GuidanceAudio, MediaAudio, SinkKind,
    SystemAudio,
};
use librehup_aap_session::{Command, Event as SessionEvent};
use librehup_hosted_apps::BindingId;
use librehup_hosted_audio::{
    AudioCall, CapturedAudioDropped, Converter, Effect, HostedAudio, RingMemory, StreamFailure,
    StreamRing, VehicleAudioChannel, VehicleAudioCommand, VehicleAudioEvent, VehicleChannels,
    VehicleEncoding, VehicleFocus, VehicleFormat, VehicleFormats,
};
use librehup_projection_api::SessionId;

mod channels;
mod focus;
#[cfg(test)]
mod tests;

use crate::channels::Channels;
use crate::focus::SharedFocus;

pub trait AudioPort<E> {
    fn command(&mut self, command: Command) -> bool;

    fn tell(&mut self, binding: BindingId, call: AudioCall);

    fn report(&mut self, failure: StreamFailure<E>);

    fn report_dropped(&mut self, dropped: CapturedAudioDropped);
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VehicleAudioUpdate {
    Focus(AudioFocus),
    Channel {
        channel: VehicleAudioChannel,
        event: VehicleAudioEvent,
    },
}

pub struct HostedAudioRelay<R, C: Converter, P> {
    channels: Channels<HostedAudio<R, C>>,
    vehicle: Option<ConnectedVehicle<P>>,
}

struct ConnectedVehicle<P> {
    session: SessionId,
    port: P,
    focus: SharedFocus,
}

impl<R: StreamRing, C: Converter, P: AudioPort<C::Error>> HostedAudioRelay<R, C, P> {
    #[must_use]
    pub fn new(memory: RingMemory) -> Self {
        Self {
            channels: Channels::new(|_| HostedAudio::new(memory)),
            vehicle: None,
        }
    }

    pub fn audio(&mut self, channel: VehicleAudioChannel) -> &mut HostedAudio<R, C> {
        self.channels.get_mut(channel)
    }

    #[must_use]
    pub fn deadline(&self) -> Option<Duration> {
        self.channels
            .iter()
            .filter_map(|(_, audio)| audio.deadline())
            .min()
    }

    pub fn connect(&mut self, session: SessionId, port: P, now: Duration) {
        if let Some(earlier) = self.vehicle.as_ref().map(|vehicle| vehicle.session) {
            self.disconnect(earlier, now);
        }
        self.vehicle = Some(ConnectedVehicle {
            session,
            port,
            focus: SharedFocus::default(),
        });
    }

    pub fn disconnect(&mut self, session: SessionId, now: Duration) {
        if self.connected(session) {
            for (_, audio) in self.channels.iter_mut() {
                audio.vehicle(VehicleAudioEvent::Ended, now);
            }
            self.run(now);
            self.vehicle = None;
        }
    }

    pub fn vehicle(&mut self, session: SessionId, update: VehicleAudioUpdate, now: Duration) {
        let Some(vehicle) = self
            .vehicle
            .as_mut()
            .filter(|vehicle| vehicle.session == session)
        else {
            return;
        };
        match update {
            VehicleAudioUpdate::Focus(focus) => {
                vehicle.focus.grant(focus);
                for (channel, audio) in self.channels.iter_mut() {
                    audio.vehicle(VehicleAudioEvent::Focus(vehicle_focus(focus, channel)), now);
                }
            }
            VehicleAudioUpdate::Channel { channel, event } => {
                self.channels.get_mut(channel).vehicle(event, now);
            }
        }
    }

    pub fn resume_capture(&mut self, session: SessionId, now: Duration) {
        if self.connected(session) {
            self.audio(VehicleAudioChannel::Media).resume_capture(now);
        }
    }

    pub fn run(&mut self, now: Duration) {
        for (_, audio) in self.channels.iter_mut() {
            audio.advance(now);
        }
        let Some(vehicle) = &mut self.vehicle else {
            return;
        };
        while vehicle.relay_effects(&mut self.channels, now) {}
    }

    fn connected(&self, session: SessionId) -> bool {
        self.vehicle
            .as_ref()
            .is_some_and(|vehicle| vehicle.session == session)
    }
}

impl<P> ConnectedVehicle<P> {
    fn relay_effects<R: StreamRing, C: Converter>(
        &mut self,
        channels: &mut Channels<HostedAudio<R, C>>,
        now: Duration,
    ) -> bool
    where
        P: AudioPort<C::Error>,
    {
        let mut relayed = false;
        for (channel, audio) in channels.iter_mut() {
            for failure in audio.take_failures() {
                self.port.report(failure);
            }
            for dropped in audio.take_dropped() {
                self.port.report_dropped(dropped);
            }
            let effects = audio.take_effects();
            relayed |= !effects.is_empty();
            let mut delivered = true;
            for effect in effects {
                let sink = match effect {
                    Effect::Vehicle(VehicleAudioCommand::RequestFocus) => {
                        if let Some(granted) = self.focus.granted() {
                            audio.vehicle(
                                VehicleAudioEvent::Focus(vehicle_focus(granted, channel)),
                                now,
                            );
                        }
                        None
                    }
                    Effect::Vehicle(VehicleAudioCommand::ReleaseFocus) => None,
                    Effect::Vehicle(VehicleAudioCommand::Start(format)) => {
                        Some(AudioCommand::Start(audio_format(format)))
                    }
                    Effect::Vehicle(VehicleAudioCommand::Stop) => Some(AudioCommand::Stop),
                    Effect::Vehicle(VehicleAudioCommand::Frame { timestamp, bytes }) => {
                        Some(AudioCommand::Frame { timestamp, bytes })
                    }
                    Effect::App(binding, call) => {
                        self.port.tell(binding, call);
                        None
                    }
                };
                if let Some(command) = sink {
                    delivered = delivered && self.port.command(sink_kind(channel).command(command));
                }
            }
            if !delivered {
                audio.vehicle(VehicleAudioEvent::Ended, now);
            }
        }
        let wanted = channels
            .iter()
            .any(|(_, audio)| audio.requests_vehicle_focus());
        if let Some(command) = self.focus.follow(wanted) {
            relayed = true;
            if !self.port.command(Command::new(command)) {
                for (_, audio) in channels.iter_mut() {
                    audio.vehicle(VehicleAudioEvent::Ended, now);
                }
            }
        }
        relayed
    }
}

/// # Errors
/// Returns an error when librehup plays none of the formats that an audio channel accepts.
pub fn vehicle_audio_event(
    event: &SessionEvent,
) -> Result<Option<VehicleAudioUpdate>, UnplayableFormat> {
    if let Some(focus) = event.get::<AudioFocus>() {
        return Ok(Some(VehicleAudioUpdate::Focus(*focus)));
    }
    VehicleAudioChannel::ALL
        .into_iter()
        .find_map(|channel| Some((channel, sink_kind(channel).event(event)?)))
        .map_or(Ok(None), |(channel, event)| {
            Ok(channel_event(channel, event)?
                .map(|event| VehicleAudioUpdate::Channel { channel, event }))
        })
}

const fn sink_kind(channel: VehicleAudioChannel) -> AudioSinkKind {
    match channel {
        VehicleAudioChannel::Media => AudioSinkKind::Media,
        VehicleAudioChannel::Guidance => AudioSinkKind::Guidance,
        VehicleAudioChannel::System => AudioSinkKind::System,
    }
}

const fn sound_role(channel: VehicleAudioChannel) -> SoundRole {
    match channel {
        VehicleAudioChannel::Media => SoundRole::Media,
        VehicleAudioChannel::Guidance => SoundRole::Guidance,
        VehicleAudioChannel::System => SoundRole::System,
    }
}

const fn sink_service(channel: VehicleAudioChannel) -> &'static str {
    match channel {
        VehicleAudioChannel::Media => MediaAudio::SERVICE,
        VehicleAudioChannel::Guidance => GuidanceAudio::SERVICE,
        VehicleAudioChannel::System => SystemAudio::SERVICE,
    }
}

fn channel_event(
    channel: VehicleAudioChannel,
    event: &AudioEvent,
) -> Result<Option<VehicleAudioEvent>, UnplayableFormat> {
    Ok(match event {
        AudioEvent::FormatsAccepted { formats, credit } => {
            Some(VehicleAudioEvent::FormatsAccepted {
                formats: VehicleFormats::new(formats.iter().copied().filter_map(vehicle_format))
                    .ok_or_else(|| UnplayableFormat {
                        channel,
                        formats: formats.clone(),
                    })?,
                credit: *credit,
            })
        }
        AudioEvent::CreditReturned(packets) => Some(VehicleAudioEvent::CreditReturned(*packets)),
        AudioEvent::Disabled(_) => Some(VehicleAudioEvent::Ended),
        AudioEvent::Opened
        | AudioEvent::WritabilityChanged(_)
        | AudioEvent::PacketNotSent(_)
        | AudioEvent::Underflow => None,
    })
}

fn vehicle_format(format: AudioFormat) -> Option<VehicleFormat> {
    let encoding = match format.bit_depth {
        16 => VehicleEncoding::Pcm16,
        24 => VehicleEncoding::Pcm24Packed,
        _ => return None,
    };
    let channels = match format.channels {
        1 => VehicleChannels::Mono,
        2 => VehicleChannels::Stereo,
        _ => return None,
    };
    VehicleFormat::new(format.sample_rate, encoding, channels).ok()
}

fn audio_format(format: VehicleFormat) -> AudioFormat {
    AudioFormat {
        sample_rate: format.sample_rate(),
        bit_depth: match format.encoding() {
            VehicleEncoding::Pcm16 => 16,
            VehicleEncoding::Pcm24Packed => 24,
        },
        channels: match format.channels() {
            VehicleChannels::Mono => 1,
            VehicleChannels::Stereo => 2,
        },
    }
}

fn vehicle_focus(focus: AudioFocus, channel: VehicleAudioChannel) -> VehicleFocus {
    match focus {
        AudioFocus::Loss => VehicleFocus::Lost,
        AudioFocus::LossTransientCanDuck => VehicleFocus::Duck,
        focus if focus.allows(sound_role(channel)) => VehicleFocus::Gain,
        AudioFocus::Gain
        | AudioFocus::GainTransient
        | AudioFocus::LossTransient
        | AudioFocus::GainMediaOnly
        | AudioFocus::GainTransientGuidanceOnly => VehicleFocus::Transient,
    }
}

#[derive(Debug)]
pub struct UnplayableFormat {
    channel: VehicleAudioChannel,
    formats: Vec<AudioFormat>,
}

impl Display for UnplayableFormat {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "librehup plays none of the formats of the {} of the vehicle:",
            sink_service(self.channel)
        )?;
        for AudioFormat {
            sample_rate,
            bit_depth,
            channels,
        } in &self.formats
        {
            write!(
                formatter,
                " {sample_rate} Hz with {bit_depth} bits and {channels} channels;"
            )?;
        }
        Ok(())
    }
}

impl StdError for UnplayableFormat {}
