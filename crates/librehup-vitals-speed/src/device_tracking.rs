// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::MOTION_SAMPLING_PERIOD;
use crate::acceleration_debounce::AccelerationDebounce;
use crate::device_speed_record::DeviceSpeedRecord;
use crate::filter_state::FilterState;
use crate::forward_axis_fit::ForwardAxisFit;
use crate::low_pass::approached;
use crate::missed_readings::MissedReadings;
use crate::motion_detector::MotionDetector;
use crate::navigation_filter::NavigationFilter;
use crate::time::Moment;
use crate::trip_levelling::TripLevelling;
use crate::wrong_way::WrongWayTime;

const TURN_OF_VELOCITY_SPEED: f64 = 1.0;
const TRAVEL_TURN_SMOOTHING: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
pub(crate) struct DeviceTracking {
    pub filter: NavigationFilter,
    pub detector: MotionDetector,
    pub levelling: TripLevelling,
    pub forward_axis_fit: ForwardAxisFit,
    pub record: DeviceSpeedRecord,
    pub missed_readings: MissedReadings,
    pub wrong_way: WrongWayTime,
    pub debounce: AccelerationDebounce,
    pub standstill_at: Option<Moment>,
    turn_of_travel: f64,
    last_sample: Option<Moment>,
}

impl DeviceTracking {
    pub(crate) const fn turn_of_travel(&self) -> f64 {
        self.turn_of_travel
    }

    pub(crate) fn step_to(&mut self, at: Moment) -> f64 {
        let step = self
            .last_sample
            .map_or(MOTION_SAMPLING_PERIOD.as_secs_f64(), |last| at - last);
        self.last_sample = Some(at);
        step
    }

    pub(crate) fn follow_travel(&mut self, head: &FilterState, step: f64) {
        if head.horizontal_speed() <= TURN_OF_VELOCITY_SPEED {
            return;
        }
        if let Some(turn) = head.turn_of_velocity() {
            self.turn_of_travel =
                approached(self.turn_of_travel, turn, step, TRAVEL_TURN_SMOOTHING);
        }
    }
}
