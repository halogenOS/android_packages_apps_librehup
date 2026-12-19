// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use librehup_aosp_host::ApplicationError;
use librehup_aosp_hosted_audio::AudioCallError;
use librehup_hosted_audio::StreamFailure;
use librehup_vehicle_audio::UnplayableFormat;

use crate::vehicle_services::CommandFailure;

#[derive(Debug)]
pub enum HostedAudioFailure {
    Unplayable(UnplayableFormat),
    Platform(ApplicationError<jni::errors::Error>),
    AttachThread(jni::errors::Error),
    Command(CommandFailure),
    Tell(AudioCallError),
    Stream(StreamFailure<librehup_audio_convert::ResamplerUnaddressable>),
    Clock(TryFromIntError),
    Stopped,
}

impl Display for HostedAudioFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unplayable(_) => "the vehicle plays no hosted app audio",
            Self::Platform(_) => "cannot reach the hosted apps for their audio",
            Self::AttachThread(_) => "cannot attach the hosted app audio thread to the Java VM",
            Self::Command(_) => "cannot send the hosted app audio to the AAP session",
            Self::Tell(_) => "cannot pass an audio call to a hosted app",
            Self::Stream(_) => "an audio stream for the vehicle failed",
            Self::Clock(_) => "the hosted app audio stopped, since its clock cannot be read",
            Self::Stopped => "the hosted app audio stopped unexpectedly",
        })
    }
}

impl StdError for HostedAudioFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Unplayable(error) => Some(error),
            Self::Platform(error) => Some(error),
            Self::AttachThread(error) => Some(error),
            Self::Command(error) => Some(error),
            Self::Tell(error) => Some(error),
            Self::Stream(failure) => Some(failure),
            Self::Clock(error) => Some(error),
            Self::Stopped => None,
        }
    }
}
