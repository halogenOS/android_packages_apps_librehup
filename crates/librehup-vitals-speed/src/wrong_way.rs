// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::gear_log::Travel;

const WRONG_WAY_SPEED: f64 = 2.0;
const WRONG_WAY_TIME: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub(crate) struct WrongWayTime {
    wrong_for: f64,
}

impl WrongWayTime {
    pub(crate) fn turns_after(&mut self, step: f64, forward: f64, travel: Travel) -> bool {
        let wrong =
            forward.abs() > WRONG_WAY_SPEED && (forward < 0.0) == (travel == Travel::Forward);
        self.wrong_for = if wrong { self.wrong_for + step } else { 0.0 };
        if self.wrong_for <= WRONG_WAY_TIME.as_secs_f64() {
            return false;
        }
        self.wrong_for = 0.0;
        true
    }

    pub(crate) fn reset(&mut self) {
        self.wrong_for = 0.0;
    }
}
