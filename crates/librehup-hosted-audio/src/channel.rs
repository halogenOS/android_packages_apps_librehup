// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum VehicleAudioChannel {
    Media,
    Guidance,
    System,
}

impl VehicleAudioChannel {
    pub const ALL: [Self; 3] = [Self::Media, Self::Guidance, Self::System];
}
