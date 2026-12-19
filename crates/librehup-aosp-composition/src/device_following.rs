// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aosp_device_status::DeviceStatusWatch;
use librehup_projection_api::SessionId;
use librehup_settings_core::{DeviceStatus, DeviceStatusChange};

use crate::VehicleScreenFailure;
use crate::inbox::Inbox;
use crate::worker::WorkerMessage;

pub(crate) struct DeviceFollowing {
    _watch: Option<DeviceStatusWatch>,
    status: DeviceStatus,
}

impl DeviceFollowing {
    pub(crate) fn open(id: SessionId, worker: &Inbox<WorkerMessage>) -> Self {
        let watch = (DeviceStatusWatch::open())
            .map_err(|error| {
                worker.post(WorkerMessage::VehicleScreenFailed {
                    id,
                    failure: VehicleScreenFailure::FollowDeviceStatus(error),
                });
            })
            .ok();
        Self {
            _watch: watch,
            status: DeviceStatus::default(),
        }
    }

    pub(crate) fn follow(&mut self, change: DeviceStatusChange) -> DeviceStatus {
        self.status = change.applied_to(self.status);
        self.status
    }
}
