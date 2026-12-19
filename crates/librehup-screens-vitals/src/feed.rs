// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;

use lavashell_core::prelude::State;
use librehup_vehicle_apps::MeasurementSystem;
use librehup_vehicle_data::{VehicleDataState, VehicleDataSubscriber, VehicleReadings};
use librehup_vitals_app::{ShownVitals, SpeedCount};

pub(crate) struct VitalsFeed {
    vehicle_data: RefCell<VehicleDataSubscriber>,
    latest: State<VehicleReadings>,
    speed_count: RefCell<SpeedCount>,
}

impl VitalsFeed {
    pub(crate) fn new(vehicle_data: VehicleDataSubscriber) -> Self {
        Self {
            vehicle_data: RefCell::new(vehicle_data),
            latest: State::new(VehicleReadings::default()),
            speed_count: RefCell::default(),
        }
    }

    pub(crate) fn follow(&self) {
        if let Some(readings) = self.vehicle_data.borrow_mut().changed() {
            self.latest.set(readings);
        }
    }

    pub(crate) fn has_vitals(&self) -> bool {
        self.latest
            .with(|readings| matches!(readings.vitals, VehicleDataState::Latest(_)))
    }

    pub(crate) fn shown(&self, units: MeasurementSystem) -> Option<ShownVitals> {
        self.latest.with(|readings| match &readings.vitals {
            VehicleDataState::Latest(data) => {
                let shown = ShownVitals::of(data, readings.speed_track, units);
                let speed = self.speed_count.borrow_mut().count(shown.speed);
                Some(ShownVitals { speed, ..shown })
            }
            VehicleDataState::NothingSent => None,
        })
    }
}
