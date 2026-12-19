// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::{ChannelLayout, ChannelPosition, SampleEncoding};

use super::{channel_layout, sample_encoding};

const INDEX: u32 = 2 << 30;

#[test]
fn reads_every_linear_encoding_that_librehup_plays() {
    assert_eq!(sample_encoding(0x1), Some(SampleEncoding::Pcm16));
    assert_eq!(sample_encoding(0x6), Some(SampleEncoding::Pcm24Packed));
    assert_eq!(sample_encoding(0x4), Some(SampleEncoding::Pcm8_24));
    assert_eq!(sample_encoding(0x3), Some(SampleEncoding::Pcm32));
    assert_eq!(sample_encoding(0x5), Some(SampleEncoding::Float));
}

#[test]
fn refuses_encodings_that_librehup_does_not_play() {
    for unplayed in [0x2, 0x0100_0000] {
        assert_eq!(sample_encoding(unplayed), None);
    }
}

#[test]
fn reads_a_position_mask_into_its_channels() {
    let five_one = ChannelLayout::new([
        ChannelPosition::FrontLeft,
        ChannelPosition::FrontRight,
        ChannelPosition::FrontCenter,
        ChannelPosition::LowFrequency,
        ChannelPosition::BackLeft,
        ChannelPosition::BackRight,
    ]);
    assert_eq!(channel_layout(0x3f), Some(five_one));
}

#[test]
fn reads_index_channels_in_the_positions_aosp_gives_their_count() {
    let positions = |mask| channel_layout(INDEX | mask).map(ChannelLayout::positions);
    assert_eq!(positions(0x1), Some(vec![ChannelPosition::FrontLeft]));
    assert_eq!(
        positions(0b101),
        Some(vec![
            ChannelPosition::FrontLeft,
            ChannelPosition::FrontRight
        ])
    );
    assert_eq!(
        positions(0b111),
        Some(vec![
            ChannelPosition::FrontLeft,
            ChannelPosition::FrontRight,
            ChannelPosition::LowFrequency
        ])
    );
    assert_eq!(channel_layout(INDEX | 0xff), channel_layout(0x63f));
    for count in 1..=8 {
        let layout = channel_layout(INDEX | ((1 << count) - 1));
        assert_eq!(layout.map(ChannelLayout::count), Some(count));
    }
}

#[test]
fn refuses_masks_that_librehup_does_not_play() {
    let nine_indexed_channels = INDEX | 0x1ff;
    let ambisonics = (1 << 30) | 0x4;
    let top_center = 0x800;
    let haptic_a = 0x2000_0000;
    for refused in [
        nine_indexed_channels,
        ambisonics,
        0x3 | top_center,
        0x3 | haptic_a,
    ] {
        assert_eq!(channel_layout(refused), None);
    }
}
