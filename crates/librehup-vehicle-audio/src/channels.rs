// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::VehicleAudioChannel;

pub(crate) struct Channels<T> {
    media: T,
    guidance: T,
    system: T,
}

impl<T> Channels<T> {
    pub(crate) fn new(mut make: impl FnMut(VehicleAudioChannel) -> T) -> Self {
        Self {
            media: make(VehicleAudioChannel::Media),
            guidance: make(VehicleAudioChannel::Guidance),
            system: make(VehicleAudioChannel::System),
        }
    }

    pub(crate) const fn get_mut(&mut self, channel: VehicleAudioChannel) -> &mut T {
        match channel {
            VehicleAudioChannel::Media => &mut self.media,
            VehicleAudioChannel::Guidance => &mut self.guidance,
            VehicleAudioChannel::System => &mut self.system,
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (VehicleAudioChannel, &T)> {
        [
            (VehicleAudioChannel::Media, &self.media),
            (VehicleAudioChannel::Guidance, &self.guidance),
            (VehicleAudioChannel::System, &self.system),
        ]
        .into_iter()
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = (VehicleAudioChannel, &mut T)> {
        [
            (VehicleAudioChannel::Media, &mut self.media),
            (VehicleAudioChannel::Guidance, &mut self.guidance),
            (VehicleAudioChannel::System, &mut self.system),
        ]
        .into_iter()
    }
}
