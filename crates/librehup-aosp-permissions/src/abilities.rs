// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Abilities {
    pub audio_routing: bool,
    pub hosted_display: bool,
}
