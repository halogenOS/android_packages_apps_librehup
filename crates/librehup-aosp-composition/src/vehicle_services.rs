// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_vehicle_services::VehicleServiceError;

pub type Commander = librehup_aap_driver::Commander<VehicleServiceError>;
pub type CommandError = librehup_aap_driver::CommandError<VehicleServiceError>;
pub type CommandFailure = librehup_aap_driver::CommandFailure<VehicleServiceError>;
#[cfg(target_os = "android")]
pub type DriveError = librehup_aap_driver::DriveError<VehicleServiceError>;
#[cfg(target_os = "android")]
pub type Failure = librehup_aap_driver::Failure<VehicleServiceError>;
