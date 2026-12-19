// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::{Gain, PcmFormat, SampleEncoding};

#[cfg(test)]
mod tests;

const LEFT_JUSTIFIED_FULL_SCALE: f64 = 2_147_483_648.0;
const Q8_23_FULL_SCALE: f64 = 8_388_608.0;

pub fn decode_scaled(format: PcmFormat, bytes: &[u8], gain: Gain, samples: &mut Vec<f64>) {
    let start = samples.len();
    decode(format.encoding(), bytes, samples);
    if gain == Gain::UNITY {
        return;
    }
    let channels = format.channels().count();
    for (sample, channel) in samples[start..].iter_mut().zip((0..channels).cycle()) {
        *sample *= gain.factor_of_channel(channel, channels);
    }
}

fn decode(encoding: SampleEncoding, bytes: &[u8], samples: &mut Vec<f64>) {
    let width = usize::from(encoding.bytes());
    samples.extend(bytes.chunks_exact(width).map(|sample| {
        let mut word = [0; 4];
        word[4 - width..].copy_from_slice(sample);
        match encoding {
            SampleEncoding::Float => {
                let value = f64::from(f32::from_le_bytes(word));
                if value.is_finite() { value } else { 0.0 }
            }
            SampleEncoding::Pcm16 | SampleEncoding::Pcm24Packed | SampleEncoding::Pcm32 => {
                f64::from(i32::from_le_bytes(word)) / LEFT_JUSTIFIED_FULL_SCALE
            }
            SampleEncoding::Pcm8_24 => f64::from(i32::from_le_bytes(word)) / Q8_23_FULL_SCALE,
        }
    }));
}
