// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::TAU;
use std::time::Duration;

use librehup_audio_format::{
    ChannelLayout, ChannelPosition, PcmFormat, SampleEncoding, VehicleChannels, VehicleEncoding,
    VehicleFormat,
};
use num_traits::ToPrimitive;

const FILTER_FADE: Duration = Duration::from_millis(20);

pub(crate) fn index(value: impl TryInto<usize> + Copy + std::fmt::Display) -> usize {
    value
        .try_into()
        .unwrap_or_else(|_| panic!("{value} is an index"))
}

pub(crate) fn without_filter_fades(samples: &[f64], rate: u32, channels: usize) -> &[f64] {
    let fade = index(librehup_audio_format::frames_in(FILTER_FADE, rate)) * channels;
    &samples[fade..samples.len() - fade]
}

pub(crate) fn frames_at(rate: u32, to: u32, frames: usize) -> usize {
    (frames * index(to)).div_ceil(index(rate))
}

pub(crate) fn layout(count: usize) -> ChannelLayout {
    ChannelLayout::new(ChannelPosition::ALL.into_iter().take(count))
}

pub(crate) fn stereo() -> ChannelLayout {
    VehicleChannels::Stereo.into()
}

pub(crate) fn stream(rate: u32, encoding: SampleEncoding, channels: ChannelLayout) -> PcmFormat {
    PcmFormat::new(rate, encoding, channels).unwrap_or_else(|_| panic!("the stream plays"))
}

pub(crate) fn vehicle(
    rate: u32,
    encoding: VehicleEncoding,
    channels: VehicleChannels,
) -> VehicleFormat {
    VehicleFormat::new(rate, encoding, channels).unwrap_or_else(|_| panic!("the vehicle plays"))
}

pub(crate) fn sine(rate: u32, frequency: f64, amplitude: f64, frames: u32) -> Vec<f64> {
    (0..frames)
        .map(|frame| amplitude * phase(rate, frequency, frame).sin())
        .collect()
}

fn phase(rate: u32, frequency: f64, frame: u32) -> f64 {
    TAU * frequency * f64::from(frame) / f64::from(rate)
}

fn full_scale(encoding: SampleEncoding) -> f64 {
    match encoding {
        SampleEncoding::Pcm8_24 => f64::from(1_u32 << 23),
        SampleEncoding::Pcm16
        | SampleEncoding::Pcm24Packed
        | SampleEncoding::Pcm32
        | SampleEncoding::Float => f64::from(1_u32 << (8 * encoding.bytes() - 1)),
    }
}

pub(crate) fn bytes_of(encoding: SampleEncoding, samples: &[f64]) -> Vec<u8> {
    let width = usize::from(encoding.bytes());
    let full_scale = full_scale(encoding);
    samples
        .iter()
        .flat_map(|sample| match encoding {
            SampleEncoding::Float => sample
                .to_f32()
                .unwrap_or_else(|| panic!("{sample} is a float"))
                .to_le_bytes()
                .to_vec(),
            SampleEncoding::Pcm16
            | SampleEncoding::Pcm24Packed
            | SampleEncoding::Pcm32
            | SampleEncoding::Pcm8_24 => (sample * full_scale)
                .round()
                .to_i32()
                .unwrap_or_else(|| panic!("{sample} is on a step"))
                .to_le_bytes()[..width]
                .to_vec(),
        })
        .collect()
}

pub(crate) struct Fit {
    pub(crate) amplitude: f64,
    pub(crate) remainder: f64,
}

pub(crate) fn fit(samples: &[f64], rate: u32, frequency: f64) -> Fit {
    let waves = |frame| phase(rate, frequency, frame).sin_cos();
    let (mut ss, mut sc, mut cc, mut xs, mut xc) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (frame, sample) in (0..).zip(samples) {
        let (sin, cos) = waves(frame);
        ss += sin * sin;
        sc += sin * cos;
        cc += cos * cos;
        xs += sample * sin;
        xc += sample * cos;
    }
    let determinant = ss * cc - sc * sc;
    let sine = (xs * cc - xc * sc) / determinant;
    let cosine = (xc * ss - xs * sc) / determinant;
    let (mut energy, mut count) = (0.0, 0.0);
    for (frame, sample) in (0..).zip(samples) {
        let (sin, cos) = waves(frame);
        energy += (sample - sine * sin - cosine * cos).powi(2);
        count += 1.0;
    }
    Fit {
        amplitude: sine.hypot(cosine),
        remainder: (energy / count).sqrt(),
    }
}
