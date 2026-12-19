// SPDX-License-Identifier: GPL-3.0-only
use librehup_aosp_screen::{ClockError, local_time_of_day};
use librehup_device_app::LocalClock;
use librehup_settings_core::TimeOfDay;

pub(crate) struct AospClock;

impl LocalClock for AospClock {
    type Error = ClockError;

    fn time_of_day(&self) -> Result<TimeOfDay, ClockError> {
        local_time_of_day()
    }
}
