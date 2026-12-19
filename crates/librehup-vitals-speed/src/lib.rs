// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::time::Duration;

mod acceleration_debounce;
mod acceleration_regression;
mod delay_fit;
mod device_motion;
mod device_sample;
mod device_speed_record;
mod device_tracking;
mod error_state;
mod estimator;
mod filter_state;
mod filter_update;
mod followed;
mod forward_axis_fit;
mod gear_log;
mod low_pass;
mod matrix;
mod matrix3;
mod measurement;
mod missed_readings;
mod motion_detector;
mod navigation_filter;
mod normal;
mod numbers;
mod quaternion;
mod reading_cadence;
mod reading_predictor;
mod reading_step;
mod running_mean;
mod send_clock;
#[cfg(test)]
mod test_support;
mod time;
mod track;
mod track_blend;
mod trip_levelling;
mod vector;
mod window;
mod wrong_way;

pub use device_motion::DeviceMotion;
pub use estimator::SpeedEstimator;
pub use followed::{FilterRun, Followed, SensorSwitch};

pub const SPEED_TRACK_PERIOD: Duration = Duration::from_millis(50);

pub const MOTION_SAMPLING_PERIOD: Duration = Duration::from_millis(10);
