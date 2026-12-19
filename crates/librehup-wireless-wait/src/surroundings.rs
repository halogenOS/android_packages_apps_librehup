// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_usb_transport::UsbCable;

use crate::ConnectedAudioProfiles;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Link {
    Unknown,
    Down,
    Up,
    Working,
}

impl Link {
    #[must_use]
    pub const fn vehicle_is_near(self) -> bool {
        match self {
            Self::Up | Self::Working => true,
            Self::Unknown | Self::Down => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Audio {
    Settled,
    Changing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Surroundings {
    pub link: Link,
    pub audio: Audio,
    pub audio_profiles: ConnectedAudioProfiles,
    pub usb: UsbCable,
}
