// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::{
    ChannelLayout, ChannelPosition, FormatRefusal, MAX_CHANNELS, PcmFormat, SAMPLE_RATES,
    SampleEncoding, VehicleChannels,
};

fn layout(count: u32) -> ChannelLayout {
    ChannelLayout::new(
        ChannelPosition::ALL
            .into_iter()
            .take(usize::try_from(count).unwrap_or_else(|_| panic!("{count} is a count"))),
    )
}

fn stereo() -> ChannelLayout {
    VehicleChannels::Stereo.into()
}

#[test]
fn plays_the_rates_and_channel_counts_of_the_contract() {
    for rate in [*SAMPLE_RATES.start(), 44_100, *SAMPLE_RATES.end()] {
        for count in 1..=MAX_CHANNELS {
            for encoding in SampleEncoding::ALL {
                assert!(PcmFormat::new(rate, encoding, layout(count)).is_ok());
            }
        }
    }
}

#[test]
fn refuses_rates_outside_the_contract() {
    let below = SAMPLE_RATES.start() - 1;
    let above = SAMPLE_RATES.end() + 1;
    for rate in [below, above] {
        assert_eq!(
            PcmFormat::new(rate, SampleEncoding::Float, stereo()),
            Err(FormatRefusal::SampleRate(rate))
        );
    }
}

#[test]
fn refuses_no_channel_and_more_channels_than_the_contract() {
    for count in [0, MAX_CHANNELS + 1] {
        assert_eq!(
            PcmFormat::new(48_000, SampleEncoding::Pcm16, layout(count)),
            Err(FormatRefusal::ChannelCount(count))
        );
    }
}

#[test]
fn a_frame_holds_one_sample_of_each_channel() {
    let format = PcmFormat::new(96_000, SampleEncoding::Pcm24Packed, stereo());
    assert_eq!(format.map(PcmFormat::frame_bytes), Ok(6));
}

#[test]
fn a_packet_holds_the_frames_of_twenty_milliseconds() {
    let format = PcmFormat::fixed::<44_100>(SampleEncoding::Pcm16, VehicleChannels::Stereo);
    assert_eq!(format.packet_frames(), 882);
    assert_eq!(format.packet_bytes(), 882 * 4);
}

#[test]
fn a_duration_holds_the_bytes_of_its_whole_frames() {
    let format = PcmFormat::fixed::<44_100>(SampleEncoding::Pcm24Packed, VehicleChannels::Mono);
    assert_eq!(format.bytes_in(Duration::from_millis(85)), 3_748 * 3);
    assert_eq!(format.bytes_in(Duration::ZERO), 0);
}

#[test]
fn a_fixed_format_is_the_format_built_from_the_same_parts() {
    assert_eq!(
        Ok(PcmFormat::fixed::<44_100>(
            SampleEncoding::Pcm32,
            VehicleChannels::Stereo
        )),
        PcmFormat::new(44_100, SampleEncoding::Pcm32, stereo())
    );
}

#[test]
fn a_float_tells_apart_as_many_steps_as_24_bits() {
    assert_eq!(SampleEncoding::Float.precision_bits(), 24);
    assert_eq!(SampleEncoding::Pcm16.precision_bits(), 16);
    assert_eq!(SampleEncoding::Pcm32.precision_bits(), 32);
}
