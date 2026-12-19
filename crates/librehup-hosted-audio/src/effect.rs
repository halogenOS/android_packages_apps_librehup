// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_hosted_apps::BindingId;

use crate::{
    Malformed, Position, RingSize, SentFormatRefusal, VehicleFocus, VehicleFormat, VehicleFormats,
};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct StreamId(i64);

impl StreamId {
    #[must_use]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn as_i64(self) -> i64 {
        self.0
    }

    pub(crate) const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct DeviceOutputId(u64);

impl DeviceOutputId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Source {
    App(BindingId),
    OtherDeviceApps,
    DeviceOutput(DeviceOutputId),
}

impl Source {
    pub(crate) const fn sounds_as(self) -> Self {
        match self {
            Self::DeviceOutput(_) => Self::OtherDeviceApps,
            Self::App(_) | Self::OtherDeviceApps => self,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MixLayer {
    Foreground,
    Background,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VehicleAudioEvent {
    FormatsAccepted {
        formats: VehicleFormats,
        credit: NonZeroU32,
    },
    Focus(VehicleFocus),
    CreditReturned(u32),
    Ended,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VehicleAudioCommand {
    RequestFocus,
    ReleaseFocus,
    Start(VehicleFormat),
    Stop,
    Frame { timestamp: Duration, bytes: Vec<u8> },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioCall {
    Offer(VehicleFormat),
    Focus(VehicleFocus),
    Withdraw,
    Ring { stream: StreamId, size: RingSize },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Effect {
    Vehicle(VehicleAudioCommand),
    App(BindingId, AudioCall),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamCall {
    Play,
    Pause,
    End(Result<Position, Malformed>),
    Close,
    CollectRings,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Opened {
    pub stream: StreamId,
    pub size: RingSize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Gone,
    Unsupported(SentFormatRefusal),
    Unconvertible,
}

impl Display for Refusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Gone => "the audio channel is gone",
            Self::Unsupported(_) => "librehup does not play the format",
            Self::Unconvertible => "librehup cannot convert the format for the vehicle",
        })
    }
}

impl StdError for Refusal {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Unsupported(refusal) => Some(refusal),
            Self::Gone | Self::Unconvertible => None,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum NotPlayableOnVehicle<E> {
    VehicleSilent,
    Format(FormatNotPlayable<E>),
}

impl<E> Display for NotPlayableOnVehicle<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::VehicleSilent => "the vehicle plays no audio channel",
            Self::Format(_) => "the vehicle cannot play the format",
        })
    }
}

impl<E: StdError + 'static> StdError for NotPlayableOnVehicle<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::VehicleSilent => None,
            Self::Format(unplayable) => Some(unplayable),
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum FormatNotPlayable<E> {
    Unsupported(SentFormatRefusal),
    Unconvertible(E),
}

impl<E> Display for FormatNotPlayable<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unsupported(_) => "librehup does not play the format",
            Self::Unconvertible(_) => "librehup cannot convert the format for the vehicle",
        })
    }
}

impl<E: StdError + 'static> StdError for FormatNotPlayable<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Unsupported(refusal) => Some(refusal),
            Self::Unconvertible(error) => Some(error),
        }
    }
}
