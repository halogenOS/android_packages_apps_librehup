// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    ChannelLayout, FormatRefusal, PcmFormat, SampleEncoding, VehicleChannels, VehicleEncoding,
    VehicleFormat,
};

#[test]
fn a_vehicle_format_is_the_same_format_of_samples() {
    let vehicle = VehicleFormat::new(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
        .map(VehicleFormat::pcm);
    assert_eq!(
        vehicle,
        PcmFormat::new(
            48_000,
            SampleEncoding::Pcm16,
            VehicleChannels::Stereo.into()
        )
    );
}

#[test]
fn a_vehicle_format_refuses_the_rates_that_librehup_does_not_play() {
    assert_eq!(
        VehicleFormat::new(
            384_000,
            VehicleEncoding::Pcm24Packed,
            VehicleChannels::Stereo
        ),
        Err(FormatRefusal::SampleRate(384_000))
    );
}

#[test]
fn the_channels_of_a_vehicle_count_the_positions_of_their_layout() {
    for channels in [VehicleChannels::Mono, VehicleChannels::Stereo] {
        assert_eq!(
            channels.samples_per_frame(),
            ChannelLayout::from(channels).positions().len()
        );
    }
}

#[test]
fn a_packet_of_the_vehicle_holds_the_samples_and_bytes_of_its_format() {
    for (rate, encoding, channels) in [
        (8_000, VehicleEncoding::Pcm16, VehicleChannels::Mono),
        (44_100, VehicleEncoding::Pcm16, VehicleChannels::Stereo),
        (
            192_000,
            VehicleEncoding::Pcm24Packed,
            VehicleChannels::Stereo,
        ),
    ] {
        let Ok(vehicle) = VehicleFormat::new(rate, encoding, channels) else {
            panic!("the vehicle plays {rate} Hz");
        };
        let pcm = vehicle.pcm();
        assert_eq!(
            u64::try_from(vehicle.samples_in_packet()),
            Ok(pcm.packet_frames() * u64::from(pcm.channels().count()))
        );
        assert_eq!(
            u64::try_from(vehicle.bytes_in_packet()),
            Ok(pcm.packet_bytes())
        );
    }
}
