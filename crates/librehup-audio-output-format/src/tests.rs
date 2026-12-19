// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::{
    ChannelLayout, ChannelPosition, PcmFormat, SampleEncoding, VehicleChannels, VehicleEncoding,
    VehicleFormat,
};

use super::VehicleFormats;

fn vehicle(rate: u32, encoding: VehicleEncoding, channels: VehicleChannels) -> VehicleFormat {
    VehicleFormat::new(rate, encoding, channels)
        .unwrap_or_else(|_| panic!("the vehicle plays {rate} Hz"))
}

fn stereo(rate: u32, encoding: VehicleEncoding) -> VehicleFormat {
    vehicle(rate, encoding, VehicleChannels::Stereo)
}

fn source(rate: u32, encoding: SampleEncoding, channels: u32) -> PcmFormat {
    let layout = ChannelLayout::new(
        ChannelPosition::ALL
            .into_iter()
            .take(usize::try_from(channels).unwrap_or_else(|_| panic!("{channels} channels"))),
    );
    PcmFormat::new(rate, encoding, layout).unwrap_or_else(|_| panic!("librehup plays {rate} Hz"))
}

fn formats(formats: impl IntoIterator<Item = VehicleFormat>) -> VehicleFormats {
    VehicleFormats::new(formats).unwrap_or_else(|| panic!("the vehicle accepts formats"))
}

fn vehicle_a() -> VehicleFormats {
    formats([stereo(48_000, VehicleEncoding::Pcm16)])
}

fn vehicle_b() -> VehicleFormats {
    formats([
        stereo(44_100, VehicleEncoding::Pcm16),
        stereo(48_000, VehicleEncoding::Pcm16),
        stereo(48_000, VehicleEncoding::Pcm24Packed),
        stereo(88_200, VehicleEncoding::Pcm24Packed),
    ])
}

fn podcast() -> PcmFormat {
    source(48_000, SampleEncoding::Pcm16, 2)
}

fn music() -> PcmFormat {
    source(44_100, SampleEncoding::Float, 2)
}

fn hi_res_music() -> PcmFormat {
    source(96_000, SampleEncoding::Pcm24Packed, 2)
}

fn game() -> PcmFormat {
    source(48_000, SampleEncoding::Pcm32, 2)
}

fn maps_voice() -> PcmFormat {
    source(24_000, SampleEncoding::Pcm16, 1)
}

#[test]
fn a_vehicle_with_one_format_plays_every_source_in_it() {
    for played in [podcast(), music(), hi_res_music(), game(), maps_voice()] {
        assert_eq!(
            vehicle_a().cleanest_for(played),
            stereo(48_000, VehicleEncoding::Pcm16)
        );
    }
}

#[test]
fn a_switching_vehicle_takes_the_format_of_a_source_that_it_accepts() {
    assert_eq!(
        vehicle_b().cleanest_for(podcast()),
        stereo(48_000, VehicleEncoding::Pcm16)
    );
}

#[test]
fn a_switching_vehicle_takes_the_cleanest_format_for_each_source_of_the_draft() {
    assert_eq!(
        vehicle_b().cleanest_for(music()),
        stereo(48_000, VehicleEncoding::Pcm24Packed)
    );
    assert_eq!(
        vehicle_b().cleanest_for(hi_res_music()),
        stereo(88_200, VehicleEncoding::Pcm24Packed)
    );
    assert_eq!(
        vehicle_b().cleanest_for(game()),
        stereo(48_000, VehicleEncoding::Pcm24Packed)
    );
    assert_eq!(
        vehicle_b().cleanest_for(maps_voice()),
        stereo(44_100, VehicleEncoding::Pcm16)
    );
}

#[test]
fn an_exact_match_wins_over_every_other_rule() {
    let offered = formats([
        stereo(96_000, VehicleEncoding::Pcm24Packed),
        vehicle(24_000, VehicleEncoding::Pcm16, VehicleChannels::Mono),
    ]);
    assert_eq!(
        offered.cleanest_for(maps_voice()),
        vehicle(24_000, VehicleEncoding::Pcm16, VehicleChannels::Mono)
    );
}

#[test]
fn a_format_at_the_listening_rate_wins_over_more_bits() {
    let offered = formats([
        stereo(32_000, VehicleEncoding::Pcm24Packed),
        stereo(44_100, VehicleEncoding::Pcm16),
    ]);
    assert_eq!(
        offered.cleanest_for(hi_res_music()),
        stereo(44_100, VehicleEncoding::Pcm16)
    );
}

#[test]
fn below_the_listening_rate_the_highest_rate_wins() {
    let offered = formats([
        stereo(16_000, VehicleEncoding::Pcm24Packed),
        stereo(32_000, VehicleEncoding::Pcm16),
    ]);
    assert_eq!(
        offered.cleanest_for(hi_res_music()),
        stereo(32_000, VehicleEncoding::Pcm16)
    );
}

#[test]
fn keeping_the_bits_wins_over_the_exact_rate() {
    let offered = formats([
        stereo(96_000, VehicleEncoding::Pcm16),
        stereo(88_200, VehicleEncoding::Pcm24Packed),
    ]);
    assert_eq!(
        offered.cleanest_for(hi_res_music()),
        stereo(88_200, VehicleEncoding::Pcm24Packed)
    );
}

#[test]
fn keeping_both_sides_wins_over_the_rate() {
    let offered = formats([
        vehicle(48_000, VehicleEncoding::Pcm16, VehicleChannels::Mono),
        stereo(44_100, VehicleEncoding::Pcm16),
    ]);
    assert_eq!(
        offered.cleanest_for(podcast()),
        stereo(44_100, VehicleEncoding::Pcm16)
    );
}

#[test]
fn keeping_the_band_wins_over_the_nearest_rate() {
    let offered = formats([
        stereo(44_100, VehicleEncoding::Pcm16),
        stereo(88_200, VehicleEncoding::Pcm16),
    ]);
    assert_eq!(
        offered.cleanest_for(podcast()),
        stereo(88_200, VehicleEncoding::Pcm16)
    );
}

#[test]
fn the_rate_of_the_source_wins_over_fewer_bytes() {
    let offered = formats([
        stereo(48_000, VehicleEncoding::Pcm16),
        stereo(44_100, VehicleEncoding::Pcm24Packed),
    ]);
    assert_eq!(
        offered.cleanest_for(source(44_100, SampleEncoding::Pcm16, 2)),
        stereo(44_100, VehicleEncoding::Pcm24Packed)
    );
}

#[test]
fn fewer_bytes_win_when_nothing_else_differs() {
    let offered = formats([
        stereo(44_100, VehicleEncoding::Pcm24Packed),
        stereo(44_100, VehicleEncoding::Pcm16),
        vehicle(44_100, VehicleEncoding::Pcm16, VehicleChannels::Mono),
    ]);
    assert_eq!(
        offered.cleanest_for(source(22_050, SampleEncoding::Pcm16, 1)),
        vehicle(44_100, VehicleEncoding::Pcm16, VehicleChannels::Mono)
    );
}

#[test]
fn a_running_format_moves_only_up_to_a_format_that_loses_nothing_of_it() {
    let running = stereo(48_000, VehicleEncoding::Pcm16);
    assert_eq!(
        vehicle_b().cleanest_moving_up(hi_res_music(), running),
        stereo(88_200, VehicleEncoding::Pcm24Packed)
    );
    assert_eq!(
        vehicle_b().cleanest_moving_up(maps_voice(), running),
        running
    );
}

#[test]
fn a_running_format_stays_when_no_format_above_it_is_cleaner() {
    let running = stereo(88_200, VehicleEncoding::Pcm24Packed);
    for played in [podcast(), music(), game(), maps_voice()] {
        assert_eq!(vehicle_b().cleanest_moving_up(played, running), running);
    }
}

#[test]
fn the_richest_format_has_the_most_bits_then_the_highest_rate() {
    assert_eq!(
        vehicle_b().richest(),
        stereo(88_200, VehicleEncoding::Pcm24Packed)
    );
    assert_eq!(
        vehicle_a().richest(),
        stereo(48_000, VehicleEncoding::Pcm16)
    );
}

#[test]
fn lists_each_format_once_in_the_order_of_the_vehicle() {
    let listed = formats([
        stereo(48_000, VehicleEncoding::Pcm16),
        stereo(44_100, VehicleEncoding::Pcm16),
        stereo(48_000, VehicleEncoding::Pcm16),
    ]);
    assert_eq!(
        listed.iter().collect::<Vec<_>>(),
        [
            stereo(48_000, VehicleEncoding::Pcm16),
            stereo(44_100, VehicleEncoding::Pcm16)
        ]
    );
    assert_eq!(VehicleFormats::new([]), None);
}
