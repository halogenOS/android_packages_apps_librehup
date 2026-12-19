// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VehicleDisplay {
    pub width_dp: NonZeroU32,
    pub height_dp: NonZeroU32,
    pub density_dpi: NonZeroU32,
    pub night_mode: bool,
}
