// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use librehup_audio_format::{PcmFormat, SampleEncoding, VehicleChannels, VehicleFormat};

#[cfg(test)]
mod tests;

const LISTENING_RATE: u32 = 44_100;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VehicleFormats {
    first: VehicleFormat,
    rest: Vec<VehicleFormat>,
}

impl VehicleFormats {
    #[must_use]
    pub fn new(formats: impl IntoIterator<Item = VehicleFormat>) -> Option<Self> {
        let mut formats = formats.into_iter();
        let first = formats.next()?;
        let mut rest: Vec<VehicleFormat> = Vec::new();
        for format in formats {
            if format != first && !rest.contains(&format) {
                rest.push(format);
            }
        }
        Some(Self { first, rest })
    }

    pub fn iter(&self) -> impl Iterator<Item = VehicleFormat> + '_ {
        [self.first].into_iter().chain(self.rest.iter().copied())
    }

    #[must_use]
    pub fn cleanest_for(&self, source: PcmFormat) -> VehicleFormat {
        self.rest
            .iter()
            .copied()
            .fold(self.first, |best, format| cleaner(format, best, source))
    }

    #[must_use]
    pub fn cleanest_moving_up(&self, source: PcmFormat, active: VehicleFormat) -> VehicleFormat {
        self.iter()
            .filter(|format| covers(*format, active))
            .fold(active, |best, format| cleaner(format, best, source))
    }

    #[must_use]
    pub fn richest(&self) -> VehicleFormat {
        self.cleanest_for(PcmFormat::fixed::<192_000>(
            SampleEncoding::Pcm32,
            VehicleChannels::Stereo,
        ))
    }
}

fn cleaner(format: VehicleFormat, best: VehicleFormat, source: PcmFormat) -> VehicleFormat {
    if rank(format, source) < rank(best, source) {
        format
    } else {
        best
    }
}

fn rank(format: VehicleFormat, source: PcmFormat) -> impl Ord {
    let vehicle = format.pcm();
    let rate = vehicle.sample_rate();
    let changes_samples = vehicle != source;
    let slower_than_listening = (rate < LISTENING_RATE).then(|| u32::MAX - rate);
    let bits_lost = precision(source).saturating_sub(precision(vehicle));
    let channels_lost = source
        .channels()
        .count()
        .saturating_sub(vehicle.channels().count());
    let band_lost = rate < source.sample_rate();
    let rate_distance = rate.abs_diff(source.sample_rate());
    (
        changes_samples,
        slower_than_listening,
        bits_lost,
        channels_lost,
        band_lost,
        (rate_distance, vehicle.frame_bytes()),
    )
}

fn covers(candidate: VehicleFormat, active: VehicleFormat) -> bool {
    let (candidate, active) = (candidate.pcm(), active.pcm());
    candidate.sample_rate() >= active.sample_rate()
        && precision(candidate) >= precision(active)
        && candidate.channels().count() >= active.channels().count()
}

fn precision(format: PcmFormat) -> u32 {
    format.encoding().precision_bits()
}
