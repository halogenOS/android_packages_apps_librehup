// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_aap_media::{H264Level, H265Level, Size, VideoCodec, VideoLevel, VideoOffer};

fn offer(codec: VideoCodec, width: u32, height: u32, frames_per_second: u32) -> VideoOffer {
    VideoOffer {
        codec,
        frame: Size { width, height },
        frames_per_second: NonZeroU32::new(frames_per_second)
            .unwrap_or_else(|| panic!("{frames_per_second} frames per second is no frame rate")),
    }
}

fn h265(width: u32, height: u32, frames_per_second: u32, bits: u32) -> Option<VideoLevel> {
    VideoLevel::lowest_covering(
        offer(VideoCodec::H265, width, height, frames_per_second),
        bits,
    )
}

fn h264(width: u32, height: u32, frames_per_second: u32, bits: u32) -> Option<VideoLevel> {
    VideoLevel::lowest_covering(
        offer(VideoCodec::H264Baseline, width, height, frames_per_second),
        bits,
    )
}

#[test]
fn h265_main_tier_takes_the_lowest_level_whose_sample_rate_and_bit_rate_cover_the_stream() {
    assert_eq!(
        h265(1280, 720, 60, 13_824_000),
        Some(VideoLevel::H265MainTier(H265Level::Level41))
    );
    assert_eq!(
        h265(1280, 720, 60, 12_000_000),
        Some(VideoLevel::H265MainTier(H265Level::Level4))
    );
}

#[test]
fn h264_baseline_takes_the_lowest_level_whose_macroblock_rate_covers_the_stream() {
    assert_eq!(
        h264(1280, 720, 60, 13_824_000),
        Some(VideoLevel::H264(H264Level::Level32))
    );
    assert_eq!(
        h264(800, 480, 30, 2_880_000),
        Some(VideoLevel::H264(H264Level::Level31))
    );
    assert_eq!(
        h264(1920, 1080, 30, 20_000_000),
        Some(VideoLevel::H264(H264Level::Level4))
    );
    assert_eq!(
        h264(1920, 1080, 60, 20_000_000),
        Some(VideoLevel::H264(H264Level::Level42))
    );
}

#[test]
fn a_bit_rate_above_the_maximum_of_a_level_moves_the_stream_to_a_higher_level() {
    assert_eq!(
        h264(1920, 1080, 30, 20_000_001),
        Some(VideoLevel::H264(H264Level::Level41))
    );
    assert_eq!(
        h265(1280, 720, 60, 12_000_001),
        Some(VideoLevel::H265MainTier(H265Level::Level41))
    );
}

#[test]
fn a_long_side_needs_a_level_whose_largest_picture_it_squares_to_at_most_eight_times() {
    assert_eq!(
        h265(8192, 64, 30, 1_000_000),
        Some(VideoLevel::H265MainTier(H265Level::Level5))
    );
    assert_eq!(
        h264(8192, 256, 1, 1_000_000),
        Some(VideoLevel::H264(H264Level::Level51))
    );
}

#[test]
fn no_level_covers_a_stream_beyond_the_highest_level() {
    assert_eq!(h265(7680, 4320, 240, 20_000_000), None);
    assert_eq!(h264(7680, 4320, 240, 20_000_000), None);
}
