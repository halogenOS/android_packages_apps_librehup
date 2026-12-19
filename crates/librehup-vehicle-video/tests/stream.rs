// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_aap_media::{H264Level, H265Level, Size, VideoCodec, VideoLevel, VideoOffer};
use librehup_vehicle_video::{StreamError, StreamPlan};

fn offer(codec: VideoCodec, width: u32, height: u32, frames_per_second: u32) -> VideoOffer {
    VideoOffer {
        codec,
        frame: Size { width, height },
        frames_per_second: NonZeroU32::new(frames_per_second)
            .unwrap_or_else(|| panic!("{frames_per_second} frames per second is no frame rate")),
    }
}

#[test]
fn the_stream_runs_at_the_frame_rate_that_the_vehicle_offers() {
    for frames_per_second in [30, 60] {
        let offered = offer(VideoCodec::H264Baseline, 1280, 720, frames_per_second);

        let plan = StreamPlan::choose(offered);

        assert_eq!(
            plan.map(|plan| plan.frames_per_second),
            Ok(offered.frames_per_second)
        );
    }
}

#[test]
fn the_bit_rate_is_a_quarter_bit_for_each_pixel_of_each_frame() {
    let plan = StreamPlan::choose(offer(VideoCodec::H265, 1280, 720, 60));

    assert_eq!(plan.map(|plan| plan.bits_per_second), Ok(13_824_000));
}

#[test]
fn the_bit_rate_stays_within_two_and_twenty_megabits_per_second() {
    let small = StreamPlan::choose(offer(VideoCodec::H264Baseline, 800, 480, 30));
    let tiny = StreamPlan::choose(offer(VideoCodec::H264Baseline, 320, 240, 30));
    let large = StreamPlan::choose(offer(VideoCodec::H264Baseline, 1920, 1080, 60));

    assert_eq!(small.map(|plan| plan.bits_per_second), Ok(2_880_000));
    assert_eq!(tiny.map(|plan| plan.bits_per_second), Ok(2_000_000));
    assert_eq!(large.map(|plan| plan.bits_per_second), Ok(20_000_000));
}

#[test]
fn the_stream_carries_the_lowest_level_that_covers_it_at_its_bit_rate() {
    let h265 = StreamPlan::choose(offer(VideoCodec::H265, 1280, 720, 60));
    let h264 = StreamPlan::choose(offer(VideoCodec::H264Baseline, 1280, 720, 60));
    let small = StreamPlan::choose(offer(VideoCodec::H264Baseline, 800, 480, 30));

    assert_eq!(
        h265.map(|plan| plan.level),
        Ok(VideoLevel::H265MainTier(H265Level::Level41))
    );
    assert_eq!(
        h264.map(|plan| plan.level),
        Ok(VideoLevel::H264(H264Level::Level32))
    );
    assert_eq!(
        small.map(|plan| plan.level),
        Ok(VideoLevel::H264(H264Level::Level31))
    );
}

#[test]
fn the_encoder_is_set_up_for_480_frames_per_second_whatever_rate_the_vehicle_takes() {
    for frames_per_second in [30, 60] {
        let Ok(plan) = StreamPlan::choose(offer(VideoCodec::H265, 1920, 1080, frames_per_second))
        else {
            panic!("a full HD picture at {frames_per_second} frames per second has an H.265 level");
        };

        assert_eq!(plan.operating_frames_per_second.get(), 480);
    }
}

#[test]
fn a_stream_that_no_level_covers_cannot_be_planned() {
    let beyond = offer(VideoCodec::H264Baseline, 7680, 4320, 240);

    assert_eq!(
        StreamPlan::choose(beyond),
        Err(StreamError::NoLevel(beyond))
    );
}
