// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_ndk_motion::MotionError;

#[derive(Debug)]
pub enum SpeedEstimateFailure {
    Start(io::Error),
    StartMotionSensors(io::Error),
    MotionSensors(MotionError),
    FilterStartedAgain,
    Stopped,
}

impl Display for SpeedEstimateFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Start(_) => "cannot start the estimate of the speed shown on the vehicle screen",
            Self::StartMotionSensors(_) => {
                "cannot start the motion sensors and estimates the speed from the vehicle alone"
            }
            Self::MotionSensors(_) => {
                "the motion sensors stopped and the speed is estimated from the vehicle alone"
            }
            Self::FilterStartedAgain => {
                "the speed estimate from the motion sensors was no longer finite and starts again"
            }
            Self::Stopped => "the estimate of the speed shown on the vehicle screen stopped",
        })
    }
}

impl StdError for SpeedEstimateFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Start(error) | Self::StartMotionSensors(error) => Some(error),
            Self::MotionSensors(error) => Some(error),
            Self::FilterStartedAgain | Self::Stopped => None,
        }
    }
}
