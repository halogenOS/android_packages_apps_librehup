// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::num::TryFromIntError;

use librehup_aosp_host::ApplicationError;
use librehup_aosp_playback_capture::{
    CaptureEnd, CaptureError, CaptureStartError, ConsentError, OfferError, VolumeError,
};
use librehup_aosp_screen::FactsError;
use librehup_aospcustom_direct_outputs::{BlankDeviceName, OpenError, PlayError, RegisterError};
use librehup_aosppriv_audio_policy::RerouteError;
use librehup_hosted_audio::{
    CaptureRefusal, CapturedAudioDropped, StreamFailure, VehicleAudioChannel,
};

use crate::media_volume_file::MediaVolumeError;
use crate::no_longer_asked_file::NoLongerAskedError;
use crate::storage::StorageError;

#[derive(Debug)]
pub enum PlaybackCaptureFailure {
    AudioPath(ApplicationError<jni::errors::Error>),
    DirectOutputsApi(ApplicationError<jni::errors::Error>),
    ShowOffer(OfferError<NoLongerAskedError>),
    RemoveOffer(ApplicationError<jni::errors::Error>),
    LocateFiles(StorageError),
    FilesNotLocated,
    ShareScreen(jni::errors::Error),
    CloseScreen(jni::errors::Error),
    OpenAppSettings(jni::errors::Error),
    StartAsking(io::Error),
    AskingStopped,
    Consent(ConsentError<NoLongerAskedError>),
    Open(CaptureError),
    AudioStopped,
    Refused(CaptureRefusal),
    Start(CaptureStartError<MediaVolumeError>),
    Read(jni::errors::Error),
    Dropped(CapturedAudioDropped),
    RestoreVolume(VolumeError<MediaVolumeError>),
    ReadDeviceNameLanguage(ApplicationError<FactsError>),
    DirectOutputDeviceName(BlankDeviceName),
    RegisterDirectOutputs(RegisterError),
    PlayDirectOutput(PlayError<OpenError, librehup_audio_convert::ResamplerUnaddressable>),
    DirectOutputStream(StreamFailure<librehup_audio_convert::ResamplerUnaddressable>),
    RerouteReadSize(TryFromIntError),
    Reroute {
        channel: VehicleAudioChannel,
        error: RerouteError,
    },
    RerouteEnded {
        channel: VehicleAudioChannel,
        end: CaptureEnd,
    },
}

impl Display for PlaybackCaptureFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::AudioPath(_) => {
                "cannot read whether librehup may route the audio that the device plays"
            }
            Self::DirectOutputsApi(_) => {
                "cannot read whether the device gives other apps direct outputs for the vehicle"
            }
            Self::ShowOffer(_) => "cannot show the offer to play the other apps' sound",
            Self::RemoveOffer(_) => "cannot remove the offer to play the other apps' sound",
            Self::LocateFiles(_) => "cannot locate the files that the playback capture uses",
            Self::FilesNotLocated => {
                "librehup has not located the files that the playback capture uses"
            }
            Self::ShareScreen(_) => "cannot save the consent screen to close it later",
            Self::CloseScreen(_) => "cannot close the consent screen",
            Self::OpenAppSettings(_) => "cannot open the app settings for librehup",
            Self::StartAsking(_) => "cannot start the thread that asks for the consent to capture",
            Self::AskingStopped => "the thread that asks for the consent to capture stopped",
            Self::Consent(_) => "asking for the consent to capture failed",
            Self::Open(_) => "cannot open the playback capture",
            Self::AudioStopped => "the hosted app audio stopped before the capture could open",
            Self::Refused(_) => "the hosted app audio did not open the captured stream",
            Self::Start(_) => "cannot start the playback capture",
            Self::Read(_) => "reading the playback capture failed",
            Self::Dropped(_) => "part of the playback capture did not reach the vehicle",
            Self::RestoreVolume(_) => "cannot put back the saved media volume",
            Self::ReadDeviceNameLanguage(_) => {
                "cannot read the language for the audio output device name"
            }
            Self::DirectOutputDeviceName(_) => {
                "cannot name the output device for the direct outputs of other apps"
            }
            Self::RegisterDirectOutputs(_) => {
                "cannot have the other apps play on direct outputs for the vehicle"
            }
            Self::PlayDirectOutput(_) => "cannot play the direct output of another app",
            Self::DirectOutputStream(_) => {
                "the direct output of another app stopped playing on the vehicle"
            }
            Self::RerouteReadSize(_) => "a read of the rerouted audio does not fit a Java array",
            Self::Reroute { channel, .. } => {
                return write!(
                    formatter,
                    "cannot take the {} audio of other apps off the device speaker",
                    channel_name(*channel)
                );
            }
            Self::RerouteEnded { channel, .. } => {
                return write!(
                    formatter,
                    "the {} audio of other apps went back to the device speaker",
                    channel_name(*channel)
                );
            }
        };
        formatter.write_str(text)
    }
}

impl StdError for PlaybackCaptureFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::AudioPath(error) | Self::DirectOutputsApi(error) | Self::RemoveOffer(error) => {
                Some(error)
            }
            Self::ShowOffer(error) => Some(error),
            Self::LocateFiles(error) => Some(error),
            Self::ShareScreen(error)
            | Self::CloseScreen(error)
            | Self::OpenAppSettings(error)
            | Self::Read(error) => Some(error),
            Self::StartAsking(error) => Some(error),
            Self::Consent(error) => Some(error),
            Self::Open(error) => Some(error),
            Self::Refused(refusal) => Some(refusal),
            Self::Start(error) => Some(error),
            Self::Dropped(dropped) => Some(dropped),
            Self::RestoreVolume(error) => Some(error),
            Self::ReadDeviceNameLanguage(error) => Some(error),
            Self::DirectOutputDeviceName(error) => Some(error),
            Self::RegisterDirectOutputs(error) => Some(error),
            Self::PlayDirectOutput(error) => Some(error),
            Self::DirectOutputStream(failure) => Some(failure),
            Self::RerouteReadSize(error) => Some(error),
            Self::Reroute { error, .. } => Some(error),
            Self::RerouteEnded { end, .. } => Some(end),
            Self::FilesNotLocated | Self::AskingStopped | Self::AudioStopped => None,
        }
    }
}

const fn channel_name(channel: VehicleAudioChannel) -> &'static str {
    match channel {
        VehicleAudioChannel::Media => "media",
        VehicleAudioChannel::Guidance => "guidance",
        VehicleAudioChannel::System => "system",
    }
}
