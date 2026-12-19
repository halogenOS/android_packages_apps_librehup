// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aap_control::Error as ControlError;
use librehup_aap_input::{TouchError, TouchRegistration};
use librehup_aap_media::{MediaRegistration, VideoError};
use librehup_aap_playback::PlaybackService;
use librehup_aap_registry::Registrations;
use librehup_aap_sensors::SensorRegistration;
use librehup_aap_wireless::WirelessRegistration;
use librehup_vehicle_data::VehicleDataPublisher;

#[must_use]
pub fn vehicle_services(vehicle_data: VehicleDataPublisher) -> Registrations<VehicleServiceError> {
    Registrations::new()
        .then(TouchRegistration)
        .then(SensorRegistration { vehicle_data })
        .then_offered(PlaybackService::select)
        .then(MediaRegistration)
        .then(WirelessRegistration)
}

#[derive(Debug)]
pub enum VehicleServiceError {
    Control(ControlError),
    Video(VideoError),
    Touch(TouchError),
}

impl Display for VehicleServiceError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Control(_) => "the control service failed",
            Self::Video(_) => "the video service failed",
            Self::Touch(_) => "the touch input failed",
        })
    }
}

impl StdError for VehicleServiceError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Control(error) => Some(error),
            Self::Video(error) => Some(error),
            Self::Touch(error) => Some(error),
        }
    }
}

impl From<ControlError> for VehicleServiceError {
    fn from(error: ControlError) -> Self {
        Self::Control(error)
    }
}

impl From<VideoError> for VehicleServiceError {
    fn from(error: VideoError) -> Self {
        Self::Video(error)
    }
}

impl From<TouchError> for VehicleServiceError {
    fn from(error: TouchError) -> Self {
        Self::Touch(error)
    }
}

impl From<Infallible> for VehicleServiceError {
    fn from(error: Infallible) -> Self {
        match error {}
    }
}

#[cfg(test)]
mod tests;
