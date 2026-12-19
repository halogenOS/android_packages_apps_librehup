// SPDX-License-Identifier: GPL-3.0-only
pub const INPUT_CHANNEL: u8 = 2;
pub const VIDEO_CHANNEL: u8 = 3;
pub const SENSOR_CHANNEL: u8 = 4;
pub const MEDIA_AUDIO_CHANNEL: u8 = 5;
pub const GUIDANCE_AUDIO_CHANNEL: u8 = 6;
pub const SYSTEM_AUDIO_CHANNEL: u8 = 7;
pub const BLUETOOTH_CHANNEL: u8 = 8;
pub const WIFI_CHANNEL: u8 = 9;
pub const PLAYBACK_CHANNEL: u8 = 10;

pub fn full_discovery() -> Vec<Vec<u8>> {
    vec![
        video_channel(VIDEO_CHANNEL, 40, 20),
        audio_channel(MEDIA_AUDIO_CHANNEL, 3),
        audio_channel(GUIDANCE_AUDIO_CHANNEL, 1),
        audio_channel(SYSTEM_AUDIO_CHANNEL, 2),
        input_channel(INPUT_CHANNEL),
        sensor_channel(SENSOR_CHANNEL),
        bluetooth_channel(BLUETOOTH_CHANNEL),
        wifi_channel(WIFI_CHANNEL),
    ]
}

pub fn discovery_response(channels: &[Vec<u8>]) -> Vec<u8> {
    channels
        .iter()
        .flat_map(|channel| bytes_field(1, channel))
        .collect()
}

pub fn described_discovery_response(
    channels: &[Vec<u8>],
    driver_position: i32,
    session_configuration: u64,
) -> Vec<u8> {
    let mut body = discovery_response(channels);
    body.extend(int_field(6, driver_position));
    body.extend(uint_field(13, session_configuration));
    body
}

pub fn video_channel(channel: u8, margin_width: u32, margin_height: u32) -> Vec<u8> {
    video_channel_with_codec(channel, margin_width, margin_height, 3)
}

pub fn video_channel_with_codec(
    channel: u8,
    margin_width: u32,
    margin_height: u32,
    codec: i32,
) -> Vec<u8> {
    let configuration = video_configuration(margin_width, margin_height);
    video_output_channel(channel, codec, &configuration)
}

pub fn video_channel_with_pixel_aspect_ratio(channel: u8, pixel_aspect_ratio_e4: u32) -> Vec<u8> {
    let mut configuration = video_configuration(0, 0);
    configuration.extend(uint_field(8, u64::from(pixel_aspect_ratio_e4)));
    video_output_channel(channel, 3, &configuration)
}

fn video_configuration(margin_width: u32, margin_height: u32) -> Vec<u8> {
    joined(&[
        &int_field(1, 2),
        &int_field(2, 2),
        &uint_field(3, u64::from(margin_width)),
        &uint_field(4, u64::from(margin_height)),
        &uint_field(5, 160),
    ])
}

fn video_output_channel(channel: u8, codec: i32, configuration: &[u8]) -> Vec<u8> {
    let output = joined(&[
        &int_field(1, codec),
        &int_field(2, 0),
        &bytes_field(4, configuration),
    ]);
    channel_record(channel, 3, &output)
}

pub fn audio_channel(channel: u8, audio_type: i32) -> Vec<u8> {
    let format = joined(&[
        &uint_field(1, 48_000),
        &uint_field(2, 16),
        &uint_field(3, 2),
    ]);
    let output = joined(&[&int_field(2, audio_type), &bytes_field(3, &format)]);
    channel_record(channel, 3, &output)
}

pub fn input_channel(channel: u8) -> Vec<u8> {
    let touchscreen = joined(&[&uint_field(1, 1_280), &uint_field(2, 720)]);
    let source = joined(&[&bytes_field(1, &[4]), &bytes_field(2, &touchscreen)]);
    channel_record(channel, 4, &source)
}

pub fn sensor_channel(channel: u8) -> Vec<u8> {
    let source = joined(&[
        &bytes_field(1, &int_field(1, 3)),
        &bytes_field(1, &int_field(1, 8)),
    ]);
    channel_record(channel, 2, &source)
}

pub fn playback_channel(channel: u8) -> Vec<u8> {
    channel_record(channel, 9, &[])
}

pub fn bluetooth_channel(channel: u8) -> Vec<u8> {
    channel_record(channel, 6, &string_field(1, "bt-address"))
}

pub fn wifi_channel(channel: u8) -> Vec<u8> {
    channel_record(channel, 14, &string_field(1, "bssid"))
}

pub fn media_configuration() -> Vec<u8> {
    joined(&[&int_field(1, 2), &uint_field(2, 4), &uint_field(3, 0)])
}

pub fn focus(mode: u64) -> Vec<u8> {
    uint_field(1, mode)
}

pub fn speed_batch() -> Vec<u8> {
    bytes_field(3, &int_field(1, 12_500))
}

pub fn wifi_credentials() -> Vec<u8> {
    joined(&[
        &string_field(1, "secret"),
        &int_field(2, 77),
        &string_field(3, "vehicle-ssid"),
        &int_field(5, 9),
    ])
}

pub fn touch_report(pointer_id: u32, x: u32, y: u32) -> Vec<u8> {
    let pointer = joined(&[
        &uint_field(1, u64::from(x)),
        &uint_field(2, u64::from(y)),
        &uint_field(3, u64::from(pointer_id)),
    ]);
    let touch = bytes_field(1, &pointer);
    joined(&[&uint_field(1, 1), &bytes_field(3, &touch)])
}

pub fn ui_config_left_margin(left: u32) -> Vec<u8> {
    let margins = uint_field(3, u64::from(left));
    let ui_config = bytes_field(1, &margins);
    bytes_field(1, &ui_config)
}

fn channel_record(channel: u8, descriptor_field: u32, descriptor: &[u8]) -> Vec<u8> {
    joined(&[
        &uint_field(1, u64::from(channel)),
        &bytes_field(descriptor_field, descriptor),
    ])
}

fn string_field(field: u32, value: &str) -> Vec<u8> {
    bytes_field(field, value.as_bytes())
}

fn joined(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn int_field(field: u32, value: i32) -> Vec<u8> {
    uint_field(field, u64::from_le_bytes(i64::from(value).to_le_bytes()))
}

fn uint_field(field: u32, value: u64) -> Vec<u8> {
    let mut bytes = varint(u64::from(field) << 3);
    bytes.extend(varint(value));
    bytes
}

fn bytes_field(field: u32, value: &[u8]) -> Vec<u8> {
    let mut bytes = varint((u64::from(field) << 3) | 2);
    let length = match u64::try_from(value.len()) {
        Ok(length) => length,
        Err(error) => panic!("test field is too long: {error}"),
    };
    bytes.extend(varint(length));
    bytes.extend_from_slice(value);
    bytes
}

fn varint(mut value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let mut byte = value.to_le_bytes()[0] & 0x7f;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        bytes.push(byte);
        if value == 0 {
            return bytes;
        }
    }
}
