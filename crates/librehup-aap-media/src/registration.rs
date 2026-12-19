// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::error::Error as StdError;

use librehup_aap_control::{AudioFocus as VehicleAudioFocus, AudioFocusReleased, SoundRole};
use librehup_aap_protocol::ChannelId;
use librehup_aap_registry::{
    CommandKind, Discovery, Error, Event, FollowContext, Follower, Registration,
};

use crate::audio_kind::typed_sink;
use crate::{
    AudioCommand, AudioEvent, AudioFocus, AudioSink, AudioSinkKind, GuidanceAudio, MediaAudio,
    SystemAudio, VideoCommand, VideoError, VideoSink,
};

pub struct MediaRegistration;

enum Selected {
    Video(ChannelId, Box<VideoSink>),
    Audio(AudioSink),
}

impl Selected {
    fn channel(&self) -> ChannelId {
        match self {
            Self::Video(channel, _) => *channel,
            Self::Audio(sink) => sink.channel(),
        }
    }
}

impl<E> Registration<E> for MediaRegistration
where
    E: From<VideoError> + From<Infallible> + StdError + 'static,
{
    fn commands(&self) -> Vec<CommandKind> {
        [
            AudioSinkKind::Media,
            AudioSinkKind::Guidance,
            AudioSinkKind::System,
        ]
        .into_iter()
        .map(AudioSinkKind::command_kind)
        .chain([CommandKind::of::<VideoCommand>()])
        .collect()
    }

    fn open(&mut self, discovery: &mut Discovery<'_, E>) -> Result<(), Error<E>> {
        let mut media: Vec<_> = discovery
            .take_reserved::<VideoSink>()
            .map(|(channel, video)| Selected::Video(channel, Box::new(video)))
            .into_iter()
            .collect();
        media.extend(
            AudioSink::select(&discovery.offers())
                .into_iter()
                .map(|(_, sink)| Selected::Audio(sink)),
        );
        media.sort_by_key(Selected::channel);
        let mut sinks = Vec::new();
        for selected in media {
            match selected {
                Selected::Video(channel, video) => discovery.open(channel, *video)?,
                Selected::Audio(sink) => {
                    sinks.push((sink.kind(), sink.channel()));
                    open_sink(discovery, sink)?;
                }
            }
        }
        discovery.follow(FocusRelay { sinks, focus: None });
        Ok(())
    }
}

fn open_sink<E>(discovery: &mut Discovery<'_, E>, sink: AudioSink) -> Result<(), Error<E>>
where
    E: From<Infallible> + StdError + 'static,
{
    let channel = sink.channel();
    match sink.kind() {
        AudioSinkKind::Media => discovery.open(channel, typed_sink::<MediaAudio>(sink)),
        AudioSinkKind::Guidance => discovery.open(channel, typed_sink::<GuidanceAudio>(sink)),
        AudioSinkKind::System => discovery.open(channel, typed_sink::<SystemAudio>(sink)),
    }
}

struct FocusRelay {
    sinks: Vec<(AudioSinkKind, ChannelId)>,
    focus: Option<VehicleAudioFocus>,
}

impl FocusRelay {
    fn send<E: StdError + 'static>(
        context: &mut FollowContext<'_, E>,
        (sink, channel): (AudioSinkKind, ChannelId),
        focus: AudioFocus,
    ) -> Result<(), Error<E>> {
        context.send(channel, sink.command(AudioCommand::Focus(focus)))
    }

    fn send_to_all<E: StdError + 'static>(
        &self,
        context: &mut FollowContext<'_, E>,
        focus: impl Fn(AudioSinkKind) -> AudioFocus,
    ) -> Result<(), Error<E>> {
        self.sinks
            .iter()
            .try_for_each(|&(sink, channel)| Self::send(context, (sink, channel), focus(sink)))
    }

    fn opened(&self, event: &Event) -> Option<(AudioSinkKind, ChannelId)> {
        self.sinks
            .iter()
            .copied()
            .find(|(sink, _)| matches!(sink.event(event), Some(AudioEvent::Opened)))
    }
}

impl<E: StdError + 'static> Follower<E> for FocusRelay {
    fn follow(
        &mut self,
        event: &Event,
        context: &mut FollowContext<'_, E>,
    ) -> Result<(), Error<E>> {
        if let Some(&focus) = event.get::<VehicleAudioFocus>() {
            self.focus = Some(focus);
            return self.send_to_all(context, |sink| focus_for_sink(focus, sink));
        }
        if event.get::<AudioFocusReleased>().is_some() {
            self.focus = None;
            return self.send_to_all(context, |_| AudioFocus::Lost);
        }
        match (self.opened(event), self.focus) {
            (Some(sink), Some(focus)) => Self::send(context, sink, focus_for_sink(focus, sink.0)),
            _ => Ok(()),
        }
    }
}

fn focus_for_sink(focus: VehicleAudioFocus, sink: AudioSinkKind) -> AudioFocus {
    let role = match sink {
        AudioSinkKind::Media => SoundRole::Media,
        AudioSinkKind::Guidance => SoundRole::Guidance,
        AudioSinkKind::System => SoundRole::System,
    };
    if focus.allows(role) {
        AudioFocus::Held
    } else {
        AudioFocus::Lost
    }
}
