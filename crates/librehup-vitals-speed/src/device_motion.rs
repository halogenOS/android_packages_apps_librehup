// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeviceMotion {
    SpecificForce { at: Instant, x: f64, y: f64, z: f64 },
    TurnRate { at: Instant, x: f64, y: f64, z: f64 },
}
