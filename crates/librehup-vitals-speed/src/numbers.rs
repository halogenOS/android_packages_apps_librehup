// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use num_traits::ToPrimitive;

pub(crate) fn real(count: usize) -> f64 {
    count.to_f64().unwrap_or(f64::INFINITY)
}
