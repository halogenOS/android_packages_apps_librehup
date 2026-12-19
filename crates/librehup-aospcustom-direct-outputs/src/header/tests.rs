// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::{ChannelPosition, FormatRefusal, SampleEncoding};

use super::{
    FRAMES_FROM_MIXER, FixedFields, FrameSource, HEADER_BYTES, LAYOUT_VERSION, LayoutRefusal,
    RingLayout,
};
use crate::format::{PCM_FLOAT, RingFormatRefusal, output_channel_bit};

const FRAME_BYTES: u32 = 8;
const CAPACITY_FRAMES: u32 = 1_024;

fn float_stereo() -> FixedFields {
    FixedFields {
        layout_version: LAYOUT_VERSION,
        header_bytes: u32::try_from(HEADER_BYTES)
            .unwrap_or_else(|_| panic!("the header size fits its field")),
        format: PCM_FLOAT,
        sample_rate: 44_100,
        channel_mask: output_channel_bit(ChannelPosition::FrontLeft)
            | output_channel_bit(ChannelPosition::FrontRight),
        frame_bytes: FRAME_BYTES,
        capacity_frames: CAPACITY_FRAMES,
        flags: 0,
    }
}

fn capacity_bytes() -> u64 {
    u64::from(FRAME_BYTES) * u64::from(CAPACITY_FRAMES)
}

fn mapped() -> u64 {
    HEADER_BYTES + capacity_bytes()
}

fn changed(change: impl FnOnce(&mut FixedFields)) -> FixedFields {
    let mut fields = float_stereo();
    change(&mut fields);
    fields
}

fn layout(fields: FixedFields) -> RingLayout {
    RingLayout::read(fields, mapped()).unwrap_or_else(|refusal| panic!("the ring opens: {refusal}"))
}

#[test]
fn reads_the_format_and_size_of_the_ring() {
    let layout = layout(float_stereo());
    let Ok(format) = layout.pcm_format() else {
        panic!("librehup plays the ring");
    };
    assert_eq!(format.sample_rate(), 44_100);
    assert_eq!(format.encoding(), SampleEncoding::Float);
    assert_eq!(layout.capacity_bytes().get(), capacity_bytes());
    assert_eq!(layout.frames_offset, HEADER_BYTES);
    assert_eq!(layout.frame_source, FrameSource::App);
}

#[test]
fn reads_frames_from_the_mixer_in_the_format_the_header_states() {
    let from_mixer = layout(changed(|fields| fields.flags = FRAMES_FROM_MIXER));
    assert_eq!(from_mixer.frame_source, FrameSource::Mixer);
    assert_eq!(from_mixer.pcm_format(), layout(float_stereo()).pcm_format());
}

#[test]
fn reads_every_rate_and_encoding_from_the_header() {
    for rate in [44_100, 48_000, 88_200, 96_000, 192_000] {
        for (format, bytes, encoding) in [
            (0x1, 2, SampleEncoding::Pcm16),
            (0x6, 3, SampleEncoding::Pcm24Packed),
            (0x4, 4, SampleEncoding::Pcm8_24),
            (0x3, 4, SampleEncoding::Pcm32),
            (0x5, 4, SampleEncoding::Float),
        ] {
            let stated = layout(changed(|fields| {
                fields.sample_rate = rate;
                fields.format = format;
                fields.frame_bytes = 2 * bytes;
            }))
            .pcm_format();
            let Ok(stated) = stated else {
                panic!("librehup plays {format:#x} at {rate} Hz");
            };
            assert_eq!((stated.sample_rate(), stated.encoding()), (rate, encoding));
        }
    }
}

#[test]
fn opens_a_ring_whose_format_it_refuses_so_that_it_can_consume_it() {
    let refused = |change: fn(&mut FixedFields)| layout(changed(change)).pcm_format().err();
    assert_eq!(
        refused(|fields| fields.flags = 0x3),
        Some(RingFormatRefusal::Flags(0x2))
    );
    assert_eq!(
        refused(|fields| fields.format = 0x2),
        Some(RingFormatRefusal::Encoding(0x2))
    );
    assert_eq!(
        refused(|fields| fields.sample_rate = 384_000),
        Some(RingFormatRefusal::Format(FormatRefusal::SampleRate(
            384_000
        )))
    );
    assert_eq!(
        refused(|fields| fields.channel_mask = 0x3 | 0x800),
        Some(RingFormatRefusal::ChannelMask(0x803))
    );
    assert_eq!(
        refused(|fields| fields.frame_bytes = 4),
        Some(RingFormatRefusal::FrameBytes {
            stated: 4,
            of_format: 8
        })
    );
}

#[test]
fn refuses_a_ring_whose_frames_it_cannot_find() {
    let refused = |fields: FixedFields, mapped: u64| RingLayout::read(fields, mapped).err();
    let changed = |change: fn(&mut FixedFields)| refused(changed(change), mapped());
    assert_eq!(
        changed(|fields| fields.layout_version = 2),
        Some(LayoutRefusal::LayoutVersion(2))
    );
    assert_eq!(
        changed(|fields| fields.header_bytes = 64),
        Some(LayoutRefusal::HeaderBytes(64))
    );
    assert_eq!(
        changed(|fields| fields.sample_rate = 0),
        Some(LayoutRefusal::NoSampleRate)
    );
    assert_eq!(
        changed(|fields| fields.frame_bytes = 0),
        Some(LayoutRefusal::NoFrameBytes)
    );
    assert_eq!(
        changed(|fields| fields.capacity_frames = 0),
        Some(LayoutRefusal::NoCapacity)
    );
    assert_eq!(
        refused(float_stereo(), mapped() - 1),
        Some(LayoutRefusal::BeyondMapping {
            capacity_frames: CAPACITY_FRAMES,
            mapped_bytes: mapped() - 1
        })
    );
}
