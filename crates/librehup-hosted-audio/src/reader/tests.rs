// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;

use librehup_audio_convert::{
    Encoder, Quantize, VehicleFormatConverter, decode_scaled, encode_float,
};
use librehup_audio_mix::VehicleSamples;

use super::{NextPacket, Packet, Reader, Segment};
use crate::rings::Rings;
use crate::test_support::{Halving, MemoryRing, NotHalf, Writer, at, one_page, pattern, stereo};
use crate::{
    Away, ContractBreach, Converter, Gain, PcmFormat, Position, SampleEncoding, StreamFault,
    VehicleChannels, VehicleEncoding, VehicleFormat,
};

type Read = Result<NextPacket, StreamFault<NotHalf>>;

fn vehicle() -> VehicleFormat {
    VehicleFormat::new(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!())
}

fn format(sample_rate: u32, encoding: SampleEncoding) -> PcmFormat {
    PcmFormat::new(sample_rate, encoding, stereo()).unwrap_or_else(|_| panic!())
}

fn segment(start: Position, format: PcmFormat) -> Segment<Halving> {
    Segment::new(start, format, vehicle()).unwrap_or_else(|_| panic!("the vehicle plays it"))
}

fn reader() -> (Reader<MemoryRing, Halving>, Writer) {
    reader_of(format(48_000, SampleEncoding::Pcm16))
}

fn reader_of<C: Converter>(format: PcmFormat) -> (Reader<MemoryRing, C>, Writer) {
    reader_in(format, vehicle())
}

fn reader_in<C: Converter>(
    format: PcmFormat,
    vehicle: VehicleFormat,
) -> (Reader<MemoryRing, C>, Writer) {
    let memory = MemoryRing::new(one_page(16_384));
    let segment = Segment::new(Position::START, format, vehicle)
        .unwrap_or_else(|_| panic!("the vehicle plays the stream"));
    (
        Reader::new(Rings::new(memory.clone()), segment, vehicle),
        Writer::new(memory),
    )
}

fn slower() -> VehicleFormat {
    VehicleFormat::new(24_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!("the vehicle plays 24 kHz"))
}

fn wider() -> VehicleFormat {
    VehicleFormat::new(
        48_000,
        VehicleEncoding::Pcm24Packed,
        VehicleChannels::Stereo,
    )
    .unwrap_or_else(|_| panic!("the vehicle plays 48 kHz"))
}

fn read_packet<C: Converter>(reader: &mut Reader<MemoryRing, C>) -> Packet {
    match reader.next_packet() {
        Ok(NextPacket::Packet(packet)) => packet,
        _ => panic!("a packet is read"),
    }
}

fn floats(samples: VehicleSamples) -> Vec<f64> {
    match samples {
        VehicleSamples::Float { samples, .. } => samples,
        VehicleSamples::Untouched(_) => panic!("the bytes are converted"),
    }
}

fn halved(from: PcmFormat, to: VehicleFormat, bytes: &[u8]) -> Vec<f64> {
    let mut halving = Halving::new(from, to).unwrap_or_else(|_| panic!("halves the rate"));
    let mut samples = Vec::new();
    halving.convert(bytes, Gain::UNITY, &mut samples);
    halving.finish(&mut samples);
    samples
}

fn change_format_at_the_write_position<C: Converter>(
    reader: &mut Reader<MemoryRing, C>,
    written: u64,
    format: PcmFormat,
    vehicle: VehicleFormat,
) {
    let Ok(start) = reader.at_write_position(at(written), ContractBreach::FormatChangeAway) else {
        panic!("{written} is the write position");
    };
    let changed = Segment::new(start, format, vehicle)
        .unwrap_or_else(|_| panic!("the vehicle plays the new format"));
    reader.change_format(changed);
}

fn packet(read: Read) -> (VehicleSamples, u64, u64) {
    let Ok(NextPacket::Packet(packet)) = read else {
        panic!("a packet is read");
    };
    (packet.samples, packet.from.bytes(), packet.to.bytes())
}

fn untouched(bytes: Vec<u8>) -> VehicleSamples {
    VehicleSamples::Untouched(bytes)
}

#[test]
fn reads_packets_of_the_vehicle_as_the_app_writes_them() {
    let (mut reader, mut writer) = reader();
    writer.write_pattern(3840 + 100);
    assert_eq!(
        packet(reader.next_packet()),
        (untouched(pattern(0, 3840)), 0, 3840)
    );
    assert_eq!(writer.ring().read(), Some(at(3840)));
    assert!(matches!(reader.next_packet(), Ok(NextPacket::Waiting)));
}

#[test]
fn fills_the_last_packet_before_the_end_with_silence() {
    let (mut reader, mut writer) = reader();
    writer.write_pattern(5000);
    let Ok(end) = reader.at_write_position(at(5000), ContractBreach::EndMarkAway) else {
        panic!("5000 is the write position");
    };
    reader.mark_end(end);
    assert_eq!(
        packet(reader.next_packet()),
        (untouched(pattern(0, 3840)), 0, 3840)
    );
    let mut last = pattern(3840, 1160);
    last.resize(3840, 0);
    assert_eq!(packet(reader.next_packet()), (untouched(last), 3840, 5000));
    assert!(matches!(
        reader.next_packet(),
        Ok(NextPacket::Ended(position)) if position == end
    ));
}

#[test]
fn converts_the_bytes_after_a_format_change() {
    let (mut reader, mut writer) = reader();
    let hires = format(96_000, SampleEncoding::Pcm24Packed);
    writer.write_pattern(3000);
    let Ok(start) = reader.at_write_position(at(3000), ContractBreach::FormatChangeAway) else {
        panic!("3000 is the write position");
    };
    reader.change_format(segment(start, hires));
    writer.write_pattern(hires.packet_bytes());
    let mut converted = Vec::new();
    Halving::new(hires, vehicle())
        .unwrap_or_else(|_| panic!("halves 96 kHz"))
        .convert(
            &pattern(3000, hires.packet_bytes()),
            Gain::UNITY,
            &mut converted,
        );
    let mut expected = Vec::new();
    decode_scaled(
        vehicle().pcm(),
        &pattern(0, 3000),
        Gain::UNITY,
        &mut expected,
    );
    expected.extend_from_slice(&converted[..420]);
    let (samples, from, _) = packet(reader.next_packet());
    assert_eq!(
        (samples, from),
        (
            VehicleSamples::Float {
                samples: expected,
                quantize: Quantize::Exact
            },
            0
        )
    );
    assert_eq!(reader.format(), hires);
    assert!(matches!(reader.next_packet(), Ok(NextPacket::Waiting)));
}

#[test]
fn a_retarget_plays_first_the_converted_samples_read_into_an_unfinished_packet() {
    let song = format(48_000, SampleEncoding::Pcm16);
    let hires = format(96_000, SampleEncoding::Pcm24Packed);
    let (mut reader, mut writer) = reader_of::<VehicleFormatConverter>(song);
    writer.write_pattern(3000);
    change_format_at_the_write_position(&mut reader, 3000, hires, vehicle());
    writer.write_pattern(hires.packet_bytes());
    let first = read_packet(&mut reader);
    let mut resampled = Vec::new();
    VehicleFormatConverter::new(hires, vehicle())
        .unwrap_or_else(|_| panic!("resamples 96 kHz"))
        .convert(
            &pattern(3000, hires.packet_bytes()),
            Gain::UNITY,
            &mut resampled,
        );
    let in_the_first_packet = vehicle().samples_in_packet() - 3000 / 2;
    let mut unfinished = Vec::new();
    encode_float(&resampled[in_the_first_packet..], &mut unfinished);
    let mut unfinished_as_floats = Vec::new();
    decode_scaled(
        song.with_encoding(SampleEncoding::Float),
        &unfinished,
        Gain::UNITY,
        &mut unfinished_as_floats,
    );
    assert_ne!(unfinished_as_floats, Vec::<f64>::new());
    assert!(reader.retarget(wider(), VecDeque::new()).is_ok());
    assert!(matches!(reader.next_packet(), Ok(NextPacket::Waiting)));

    writer.write_pattern(hires.packet_bytes());
    let next = read_packet(&mut reader);
    assert_eq!(next.from, first.to);
    assert_eq!(
        floats(next.samples)[..unfinished_as_floats.len()],
        unfinished_as_floats
    );
}

#[test]
fn a_retarget_converts_the_untouched_packets_that_the_vehicle_gave_back_from_their_bytes() {
    let (mut reader, mut writer) = reader();
    let song = format(48_000, SampleEncoding::Pcm16);
    writer.write_pattern(2 * song.packet_bytes());
    let returned: VecDeque<Packet> = (0..2)
        .map(|_| match reader.next_packet() {
            Ok(NextPacket::Packet(packet)) => packet,
            _ => panic!("a packet is read"),
        })
        .collect();
    let slower = VehicleFormat::new(24_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!("the vehicle plays 24 kHz"));
    assert!(reader.retarget(slower, returned).is_ok());

    let mut expected = Vec::new();
    Halving::new(song, slower)
        .unwrap_or_else(|_| panic!("halves 48 kHz"))
        .convert(
            &pattern(0, 2 * song.packet_bytes()),
            Gain::UNITY,
            &mut expected,
        );
    let (first, from, _) = packet(reader.next_packet());
    let (second, _, to) = packet(reader.next_packet());
    let [first, second] = [first, second].map(|samples| match samples {
        VehicleSamples::Float { samples, .. } => samples,
        VehicleSamples::Untouched(_) => panic!("the bytes are converted"),
    });
    assert_eq!([first, second].concat(), expected);
    assert_eq!((from, to), (0, 2 * song.packet_bytes()));
}

#[test]
fn a_retarget_converts_the_untouched_packets_that_the_vehicle_gave_back_also_after_a_format_change()
{
    let (mut reader, mut writer) = reader();
    let song = format(48_000, SampleEncoding::Pcm16);
    let wide = format(48_000, SampleEncoding::Pcm24Packed);
    writer.write_pattern(song.packet_bytes());
    let returned = VecDeque::from([read_packet(&mut reader)]);
    change_format_at_the_write_position(&mut reader, song.packet_bytes(), wide, slower());
    assert!(matches!(reader.next_packet(), Ok(NextPacket::Waiting)));
    assert_eq!(reader.format(), wide);
    assert!(reader.retarget(slower(), returned).is_ok());

    let given_back = read_packet(&mut reader);
    assert_eq!(
        (given_back.from.bytes(), given_back.to.bytes()),
        (0, song.packet_bytes())
    );
    assert_eq!(
        floats(given_back.samples),
        halved(song, slower(), &pattern(0, song.packet_bytes()))
    );
    writer.write_pattern(wide.packet_bytes());
    let (samples, from, to) = packet(reader.next_packet());
    assert_eq!(
        (floats(samples), from, to),
        (
            halved(
                wide,
                slower(),
                &pattern(song.packet_bytes(), wide.packet_bytes())
            ),
            song.packet_bytes(),
            song.packet_bytes() + wide.packet_bytes()
        )
    );
}

#[test]
fn a_retarget_converts_the_converted_packets_that_the_vehicle_gave_back_from_their_samples() {
    let hires = format(96_000, SampleEncoding::Pcm24Packed);
    let wide = format(48_000, SampleEncoding::Pcm24Packed);
    let (mut reader, mut writer) = reader_of::<Halving>(hires);
    let returned: VecDeque<Packet> = (0..2)
        .map(|_| {
            writer.write_pattern(hires.packet_bytes());
            read_packet(&mut reader)
        })
        .collect();
    change_format_at_the_write_position(&mut reader, 2 * hires.packet_bytes(), wide, slower());
    assert!(matches!(reader.next_packet(), Ok(NextPacket::Waiting)));
    assert_eq!(reader.format(), wide);
    assert!(reader.retarget(slower(), returned).is_ok());

    let mut as_the_vehicle_got_them = Vec::new();
    Encoder::new(VehicleEncoding::Pcm16).encode(
        &halved(hires, vehicle(), &pattern(0, 2 * hires.packet_bytes())),
        Quantize::Exact,
        &mut as_the_vehicle_got_them,
    );
    let first = read_packet(&mut reader);
    let second = read_packet(&mut reader);
    assert_eq!(
        (first.from.bytes(), second.to.bytes()),
        (0, 2 * hires.packet_bytes())
    );
    assert_eq!(
        [floats(first.samples), floats(second.samples)].concat(),
        halved(vehicle().pcm(), slower(), &as_the_vehicle_got_them)
    );
    assert!(matches!(reader.next_packet(), Ok(NextPacket::Waiting)));
}

fn stereo_vehicle(rate: u32, encoding: VehicleEncoding) -> VehicleFormat {
    VehicleFormat::new(rate, encoding, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!("the vehicle plays {rate} Hz"))
}

fn faded_before_after_a_retarget(
    read: VehicleFormat,
    retargeted: VehicleFormat,
    returned: usize,
) -> Vec<usize> {
    let (mut reader, mut writer) = reader_in::<VehicleFormatConverter>(read.pcm(), read);
    let returned: VecDeque<Packet> = (0..returned)
        .map(|_| {
            writer.write_pattern(read.pcm().packet_bytes());
            read_packet(&mut reader)
        })
        .collect();
    assert!(reader.retarget(retargeted, returned).is_ok());
    writer.write_pattern(3 * read.pcm().packet_bytes());
    let mut faded = Vec::new();
    while let Ok(NextPacket::Packet(packet)) = reader.next_packet() {
        faded.push(packet.faded_before);
    }
    faded
}

#[test]
fn an_encoding_switch_at_the_same_rate_keeps_every_returned_frame_faded() {
    let faded = faded_before_after_a_retarget(
        stereo_vehicle(11_025, VehicleEncoding::Pcm16),
        stereo_vehicle(11_025, VehicleEncoding::Pcm24Packed),
        1,
    );
    assert_eq!(faded.first(), Some(&220));
    assert_eq!(faded.iter().sum::<usize>(), 220);
}

#[test]
fn a_switch_to_four_times_the_rate_counts_four_frames_for_each_returned_frame() {
    let faded = faded_before_after_a_retarget(
        stereo_vehicle(11_025, VehicleEncoding::Pcm16),
        stereo_vehicle(44_100, VehicleEncoding::Pcm16),
        1,
    );
    assert_eq!(faded.first(), Some(&880));
    assert_eq!(faded.iter().sum::<usize>(), 880);
}

#[test]
fn a_switch_from_48_khz_to_44_1_khz_counts_the_returned_frames_at_the_new_rate() {
    let faded = faded_before_after_a_retarget(
        stereo_vehicle(48_000, VehicleEncoding::Pcm16),
        stereo_vehicle(44_100, VehicleEncoding::Pcm16),
        2,
    );
    assert_eq!(faded.first(), Some(&882));
    assert_eq!(faded.iter().sum::<usize>(), 2 * 882);
}

#[test]
fn a_second_format_change_at_the_same_position_replaces_the_first() {
    let (mut reader, mut writer) = reader();
    writer.write_pattern(3000);
    for encoding in [SampleEncoding::Pcm32, SampleEncoding::Pcm24Packed] {
        let Ok(start) = reader.at_write_position(at(3000), ContractBreach::FormatChangeAway) else {
            panic!("3000 is the write position");
        };
        reader.change_format(segment(start, format(96_000, encoding)));
    }
    let formats: Vec<_> = reader.changes.iter().map(Segment::format).collect();
    assert_eq!(formats, [format(96_000, SampleEncoding::Pcm24Packed)]);
}

#[test]
fn refuses_a_write_position_inside_a_frame() {
    let (mut reader, mut writer) = reader();
    writer.write_pattern(3842);
    assert!(matches!(
        reader.next_packet(),
        Err(StreamFault::Breach(ContractBreach::NotAtFrame(position))) if position == at(3842)
    ));
}

#[test]
fn refuses_a_mark_elsewhere_than_the_write_position() {
    let (mut reader, mut writer) = reader();
    writer.write_pattern(3840);
    assert_eq!(
        reader.at_write_position(at(3000), ContractBreach::EndMarkAway),
        Err(ContractBreach::EndMarkAway(Away {
            sent: at(3000),
            written: at(3840)
        }))
    );
}

#[test]
fn drops_what_was_not_read_and_the_end_mark_on_flush() {
    let (mut reader, mut writer) = reader();
    writer.write_pattern(5000);
    reader.mark_end(at(5000));
    assert!(matches!(reader.flush(), Ok(position) if position == at(5000)));
    assert_eq!(writer.ring().read(), Some(at(5000)));
    writer.write_pattern(3840);
    assert_eq!(
        packet(reader.next_packet()),
        (untouched(pattern(5000, 3840)), 5000, 8840)
    );
    assert!(matches!(reader.next_packet(), Ok(NextPacket::Waiting)));
}
