// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;
use std::time::Duration;

use librehup_audio_mix::{Bus, VehicleSamples};

use super::{LayerStreams, Playing, PlayingStream, Vehicle, VehicleFocus};
use crate::test_support::{stereo, tone};
use crate::{
    Effect, PcmFormat, SampleEncoding, StreamId, VehicleAudioCommand, VehicleChannels,
    VehicleEncoding, VehicleFormat, VehicleFormats,
};

const LEVEL: i16 = 16_000;

fn vehicle_format(rate: u32, encoding: VehicleEncoding) -> VehicleFormat {
    VehicleFormat::new(rate, encoding, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!("the vehicle plays {rate} Hz"))
}

fn podcast() -> VehicleFormat {
    vehicle_format(48_000, VehicleEncoding::Pcm16)
}

fn switching_vehicle() -> Vehicle {
    let formats = VehicleFormats::new([
        podcast(),
        vehicle_format(88_200, VehicleEncoding::Pcm24Packed),
    ])
    .unwrap_or_else(|| panic!("the vehicle accepts formats"));
    Vehicle::new(formats, NonZeroU32::MIN.saturating_add(3))
}

fn playing(format: PcmFormat) -> Option<Playing> {
    let stream = PlayingStream {
        id: StreamId::new(1),
        format,
    };
    let foreground = LayerStreams {
        playing: vec![stream],
        fading: Vec::new(),
    };
    let background = LayerStreams {
        playing: Vec::new(),
        fading: Vec::new(),
    };
    Playing::of_layers(foreground, background)
}

fn hi_res() -> PcmFormat {
    PcmFormat::new(96_000, SampleEncoding::Pcm24Packed, stereo())
        .unwrap_or_else(|_| panic!("librehup plays 96 kHz"))
}

fn send_packet(vehicle: &mut Vehicle, effects: &mut Vec<Effect>, at: Duration) -> Vec<u8> {
    let packet = VehicleSamples::Untouched(tone(LEVEL, podcast().pcm().packet_bytes()));
    let Some((_, _, mut sender)) = vehicle.pacer(effects) else {
        panic!("the vehicle runs");
    };
    sender.send(at, &[(&packet, Bus::Foreground)]);
    match effects.pop() {
        Some(Effect::Vehicle(VehicleAudioCommand::Frame { bytes, .. })) => bytes,
        _ => panic!("the packet is sent"),
    }
}

#[test]
fn a_drain_that_the_playing_format_cancels_keeps_the_mixer_and_paces_again_from_the_cancel() {
    let mut vehicle = switching_vehicle();
    let mut effects = Vec::new();
    vehicle.focus_changed(VehicleFocus::Duck);
    vehicle.steer(true, playing(podcast().pcm()), Duration::ZERO, &mut effects);
    assert!(effects.contains(&Effect::Vehicle(VehicleAudioCommand::Start(podcast()))));
    let _ducked = send_packet(&mut vehicle, &mut effects, Duration::ZERO);

    vehicle.steer(
        true,
        playing(hi_res()),
        Duration::from_secs(1),
        &mut effects,
    );
    assert_eq!(vehicle.started(), None);
    effects.clear();
    vehicle.steer(
        true,
        playing(podcast().pcm()),
        Duration::from_secs(2),
        &mut effects,
    );

    assert_eq!(effects, []);
    assert_eq!(vehicle.started().map(|(_, format)| format), Some(podcast()));
    assert_eq!(vehicle.next_slot(), Some(Duration::from_secs(2)));
    vehicle.focus_changed(VehicleFocus::Gain);
    let rising = send_packet(&mut vehicle, &mut effects, Duration::from_secs(2));
    assert_ne!(rising, tone(LEVEL, podcast().pcm().packet_bytes()));
}
