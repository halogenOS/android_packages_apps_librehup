// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aosp_host::ApplicationError;
use librehup_aosp_hosted_apps::BinderError;
use librehup_aosp_media_sessions::FollowerError;
use librehup_hosted_apps::HostingError;

use crate::paused_by_vehicle_file::PausedByVehicleError;
use crate::storage::StorageError;

#[derive(Debug)]
pub enum VehicleMediaFailure {
    LocatePausedByVehicle(StorageError),
    PausedByVehicle(PausedByVehicleError),
    SessionAccess(ApplicationError<jni::errors::Error>),
    Follow(ApplicationError<jni::errors::Error>),
    ControlTrack(HostingError<BinderError>),
    ControlSession(FollowerError),
    DispatchMediaKey(ApplicationError<jni::errors::Error>),
    StopFollowing(FollowerError),
}

impl Display for VehicleMediaFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::LocatePausedByVehicle(_) => {
                "cannot locate the file that lists the sessions the vehicle paused"
            }
            Self::PausedByVehicle(_) => "cannot keep the sessions the vehicle paused",
            Self::SessionAccess(_) => {
                "cannot tell whether librehup may follow the media sessions of the device"
            }
            Self::Follow(_) => "cannot follow the media sessions of the device",
            Self::ControlTrack(_) => "cannot send the vehicle's command to a hosted app",
            Self::DispatchMediaKey(_) => "cannot dispatch the vehicle's media key to AOSP",
            Self::ControlSession(_) | Self::StopFollowing(_) => {
                "the media sessions of the device stopped answering"
            }
        })
    }
}

impl StdError for VehicleMediaFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::LocatePausedByVehicle(error) => Some(error),
            Self::PausedByVehicle(error) => Some(error),
            Self::SessionAccess(error) | Self::Follow(error) | Self::DispatchMediaKey(error) => {
                Some(error)
            }
            Self::ControlTrack(error) => Some(error),
            Self::ControlSession(error) | Self::StopFollowing(error) => Some(error),
        }
    }
}
