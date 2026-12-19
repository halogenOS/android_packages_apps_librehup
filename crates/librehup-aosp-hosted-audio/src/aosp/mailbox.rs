// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::mpsc::RecvError;
use std::time::Duration;

use librehup_aosp_host::{AlreadyRegistered, NotRegistered, Observer, Reply};
use librehup_hosted_apps::BindingId;
use librehup_hosted_audio::{
    Converter, Count, HostedAudio, Malformed, MixLayer, Opened, Position, Refusal, SentFormat,
    StreamCall, StreamId,
};

use crate::aosp::codes::OpenRefusalCode;
use crate::aosp::memory::MappedRing;

pub struct AppAudioCall(Call);

pub(crate) enum Call {
    Open {
        binding: BindingId,
        format: SentFormat,
        layer: MixLayer,
        answer: Reply<Result<Opened, OpenRefusalCode>>,
    },
    Ring {
        stream: StreamId,
        memory: MappedRing,
        recorded: Reply<()>,
    },
    Stream {
        stream: StreamId,
        call: StreamCall,
        recorded: Reply<()>,
    },
    ChangeFormat {
        stream: StreamId,
        position: Result<Position, Malformed>,
        format: SentFormat,
        recorded: Reply<()>,
    },
    Flush {
        stream: StreamId,
        generation: Reply<Option<Count>>,
    },
}

impl AppAudioCall {
    pub fn record<C: Converter>(self, audio: &mut HostedAudio<MappedRing, C>, now: Duration) {
        match self.0 {
            Call::Open {
                binding,
                format,
                layer,
                answer,
            } => answer.send(
                audio
                    .open(binding, format, layer, now)
                    .map_err(refusal_code),
            ),
            Call::Ring {
                stream,
                memory,
                recorded,
            } => {
                audio.ring(stream, memory, now);
                recorded.send(());
            }
            Call::Stream {
                stream,
                call,
                recorded,
            } => {
                audio.call(stream, call, now);
                recorded.send(());
            }
            Call::ChangeFormat {
                stream,
                position,
                format,
                recorded,
            } => {
                audio.change_format(stream, position, format, now);
                recorded.send(());
            }
            Call::Flush { stream, generation } => generation.send(audio.flush(stream, now)),
        }
    }
}

const fn refusal_code(refusal: Refusal) -> OpenRefusalCode {
    match refusal {
        Refusal::Gone => OpenRefusalCode::Gone,
        Refusal::Unsupported(_) | Refusal::Unconvertible => OpenRefusalCode::UnsupportedFormat,
    }
}

static MAILBOX: Observer<AppAudioCall> = Observer::new("the hosted app audio");

/// # Errors
/// Returns an error when a mailbox is already registered.
pub fn observe(
    post: impl Fn(AppAudioCall) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    MAILBOX.register(post)
}

pub(crate) fn ask<T>(call: impl FnOnce(Reply<T>) -> Call) -> Result<T, Unrecorded> {
    let mut unposted = Ok(());
    let reply = librehup_aosp_host::ask(
        |posted| unposted = MAILBOX.notify(AppAudioCall(posted)),
        call,
    );
    unposted.map_err(Unrecorded::NoMailbox)?;
    reply.map_err(Unrecorded::Dropped)
}

#[derive(Debug)]
pub(crate) enum Unrecorded {
    NoMailbox(NotRegistered),
    Dropped(RecvError),
}

impl Display for Unrecorded {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NoMailbox(_) => "no mailbox receives the hosted app audio",
            Self::Dropped(_) => "the hosted app audio dropped the call without recording it",
        })
    }
}

impl StdError for Unrecorded {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::NoMailbox(error) => Some(error),
            Self::Dropped(error) => Some(error),
        }
    }
}
