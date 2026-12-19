// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::ops::{Add, Mul, Sub};
use std::time::Duration;

pub(crate) fn approached<T>(value: T, target: T, step: f64, time_constant: Duration) -> T
where
    T: Copy + Add<Output = T> + Sub<Output = T> + Mul<f64, Output = T>,
{
    value + (target - value) * (step / time_constant.as_secs_f64()).min(1.0)
}
