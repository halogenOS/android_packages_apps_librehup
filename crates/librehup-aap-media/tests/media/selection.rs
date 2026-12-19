// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_aap_media::{
    AudioSink, AudioSinkKind, NoVideoSink, Size, VideoCodec, VideoEvent, VideoOffer, VideoSink,
};
use librehup_aap_protocol::{Outbox, Service};

use super::support::{
    OutputOffer, VideoConfigurationOffer, audio, config, every_offer, incoming, offer, output,
    video,
};

const H264: i32 = 3;
const H265: i32 = 7;
const SIXTY: i32 = 1;
const THIRTY: i32 = 2;

fn encoded_video(configuration: &VideoConfigurationOffer) -> Vec<u8> {
    output(&OutputOffer::video(video(configuration)))
}

fn configuration(codec: i32, resolution: i32, frame_rate: i32) -> VideoConfigurationOffer {
    VideoConfigurationOffer {
        codec: Some(codec),
        frame_rate,
        ..VideoConfigurationOffer::new(resolution)
    }
}

fn vehicle_offering(configurations: &[VideoConfigurationOffer]) -> Vec<u8> {
    output(&OutputOffer {
        video: configurations.iter().map(video).collect(),
        ..OutputOffer::video(Vec::new())
    })
}

fn offer_of(codec: VideoCodec, width: u32, height: u32, frames_per_second: u32) -> VideoOffer {
    VideoOffer {
        codec,
        frame: Size { width, height },
        frames_per_second: NonZeroU32::new(frames_per_second)
            .unwrap_or_else(|| panic!("{frames_per_second} frames per second is no frame rate")),
    }
}

fn chosen(vehicle: &[u8], encodable: &[VideoOffer]) -> Result<VideoCodec, NoVideoSink> {
    VideoSink::select(&[offer(4, vehicle)], encodable).map(|(_, sink)| sink.codec())
}

#[test]
fn video_selection_uses_the_first_main_display_with_an_encodable_codec() {
    let cluster = OutputOffer {
        display_type: Some(1),
        ..OutputOffer::video(video(&VideoConfigurationOffer::new(1)))
    };
    let unreadable = VideoConfigurationOffer::new(4);
    let main = OutputOffer {
        display_id: Some(17),
        video: vec![video(&unreadable), video(&VideoConfigurationOffer::new(2))],
        ..OutputOffer::video(Vec::new())
    };
    let offers = [
        offer(3, &output(&cluster)),
        offer(9, &output(&main)),
        offer(12, &encoded_video(&VideoConfigurationOffer::new(1))),
    ];
    let Ok((channel, sink)) = VideoSink::select(&offers, &every_offer()) else {
        panic!("a usable main display was not selected");
    };
    assert_eq!(channel.number(), 9);
    assert_eq!(sink.display_id(), 17);
    assert_eq!(sink.codec(), VideoCodec::H264Baseline);
}

#[test]
fn h265_is_chosen_when_every_h265_offer_is_encodable_even_when_h264_is_listed_first() {
    let vehicle = vehicle_offering(&[configuration(H264, 2, SIXTY), configuration(H265, 2, SIXTY)]);

    assert_eq!(chosen(&vehicle, &every_offer()), Ok(VideoCodec::H265));
}

#[test]
fn h264_is_chosen_when_one_h265_offer_is_not_encodable() {
    let vehicle = vehicle_offering(&[
        configuration(H265, 2, SIXTY),
        configuration(H265, 3, SIXTY),
        configuration(H264, 2, SIXTY),
    ]);
    let without_full_hd_h265: Vec<VideoOffer> = (every_offer().into_iter())
        .filter(|offer| *offer != offer_of(VideoCodec::H265, 1920, 1080, 60))
        .collect();

    assert_eq!(
        chosen(&vehicle, &without_full_hd_h265),
        Ok(VideoCodec::H264Baseline)
    );
}

#[test]
fn an_encodable_codec_that_the_vehicle_does_not_offer_is_not_chosen() {
    let vehicle = vehicle_offering(&[configuration(H264, 1, THIRTY)]);

    assert_eq!(
        chosen(&vehicle, &every_offer()),
        Ok(VideoCodec::H264Baseline)
    );
}

#[test]
fn no_video_is_selected_without_a_codec_whose_every_offer_is_encodable() {
    let vehicle = vehicle_offering(&[
        configuration(H265, 2, SIXTY),
        configuration(H264, 1, THIRTY),
    ]);
    let encodable = [offer_of(VideoCodec::H264Baseline, 1280, 720, 60)];

    assert_eq!(chosen(&vehicle, &encodable), Err(NoVideoSink));
    assert_eq!(chosen(&vehicle, &[]), Err(NoVideoSink));
}

#[test]
fn a_configuration_codec_overrides_the_stream_and_unknown_codecs_are_not_offers() {
    let overriding = VideoConfigurationOffer {
        codec: Some(H265),
        ..VideoConfigurationOffer::new(1)
    };
    let unknown = VideoConfigurationOffer {
        codec: Some(5),
        ..VideoConfigurationOffer::new(1)
    };

    let vehicle = vehicle_offering(&[unknown, overriding]);
    assert_eq!(chosen(&vehicle, &every_offer()), Ok(VideoCodec::H265));

    let only_unknown = encoded_video(&VideoConfigurationOffer {
        codec: Some(5),
        ..VideoConfigurationOffer::new(1)
    });
    assert_eq!(chosen(&only_unknown, &every_offer()), Err(NoVideoSink));
}

#[test]
fn every_configuration_that_a_vehicle_can_offer_is_one_of_the_listed_offers() {
    for codec in [H264, H265] {
        for resolution in [1, 2, 3] {
            for frame_rate in [SIXTY, THIRTY] {
                let vehicle = vehicle_offering(&[configuration(codec, resolution, frame_rate)]);

                assert!(chosen(&vehicle, &every_offer()).is_ok());
                assert_eq!(chosen(&vehicle, &[]), Err(NoVideoSink));
            }
        }
    }
}

#[test]
fn the_vehicle_display_is_read_only_from_a_configuration_of_the_chosen_codec() {
    let vehicle = vehicle_offering(&[configuration(H264, 3, SIXTY), configuration(H265, 2, SIXTY)]);
    let Ok((channel, mut sink)) = VideoSink::select(&[offer(4, &vehicle)], &every_offer()) else {
        panic!("a usable main display was not selected");
    };
    let mut out = Outbox::new(channel);
    assert!(sink.opened(Duration::ZERO, &mut out).is_ok());

    let accepted = sink.receive(
        &incoming(channel, 0x8003, config(2, Some(1), &[0, 1])),
        Duration::ZERO,
        &mut out,
    );

    assert!(accepted.is_ok());
    let (_, events) = out.into_parts();
    let frames: Vec<Size> = (events.iter())
        .filter_map(|event| match event {
            VideoEvent::DisplayChanged(display) => Some(display.frame),
            _ => None,
        })
        .collect();
    assert_eq!(
        frames,
        [Size {
            width: 1280,
            height: 720
        }]
    );
}

#[test]
fn media_audio_selection_takes_the_first_pcm_offer_of_its_type() {
    let first = offer(8, &output(&OutputOffer::audio(vec![audio(44_100, 16, 2)])));
    let later = offer(9, &output(&OutputOffer::audio(vec![audio(48_000, 16, 2)])));
    let other_type = OutputOffer {
        audio_type: 1,
        ..OutputOffer::audio(vec![audio(48_000, 16, 2)])
    };
    let offers = [offer(10, &output(&other_type)), first, later];
    let Some((channel, _)) = AudioSink::select_media(&offers) else {
        panic!("failed to select a media audio sink");
    };
    assert_eq!(channel.number(), 8);
}

#[test]
fn audio_selection_rejects_unsupported_pcm_and_codecs() {
    let invalid = offer(8, &output(&OutputOffer::audio(vec![audio(0, 16, 2)])));
    let compressed = OutputOffer {
        codec: Some(2),
        ..OutputOffer::audio(vec![audio(48_000, 16, 2)])
    };
    assert!(AudioSink::select_media(&[invalid, offer(9, &output(&compressed))]).is_none());
}

#[test]
fn discovery_selects_media_guidance_and_system_audio() {
    let offers = [(5, 1), (6, 2), (7, 3)].map(|(channel, audio_type)| {
        let offered = OutputOffer {
            audio_type,
            ..OutputOffer::audio(vec![audio(16_000, 16, 1)])
        };
        offer(channel, &output(&offered))
    });

    let selected = AudioSink::select(&offers);
    let channels: Vec<_> = selected
        .iter()
        .map(|(channel, _)| channel.number())
        .collect();
    assert_eq!(channels, [5, 6, 7]);
    let kinds: Vec<_> = selected.iter().map(|(_, sink)| sink.kind()).collect();
    assert_eq!(
        kinds,
        [
            AudioSinkKind::Guidance,
            AudioSinkKind::System,
            AudioSinkKind::Media,
        ]
    );
}

#[test]
fn a_channel_offered_for_two_kinds_of_audio_opens_one_sink_of_the_first_kind() {
    let offers = [(5, 1), (5, 3)].map(|(channel, audio_type)| {
        let offered = OutputOffer {
            audio_type,
            ..OutputOffer::audio(vec![audio(16_000, 16, 1)])
        };
        offer(channel, &output(&offered))
    });

    let selected: Vec<_> = AudioSink::select(&offers)
        .iter()
        .map(|(channel, sink)| (channel.number(), sink.kind()))
        .collect();
    assert_eq!(selected, [(5, AudioSinkKind::Media)]);
}
