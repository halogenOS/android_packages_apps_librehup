// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_media::VideoOffer;
use librehup_aap_protocol::{ChannelId, Message, Offer};

pub fn varint(mut value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let mut byte = (value & 0x7f).to_le_bytes()[0];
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

pub fn uint(field: u32, value: u64) -> Vec<u8> {
    let mut bytes = varint(u64::from(field) << 3);
    bytes.extend(varint(value));
    bytes
}

pub fn int(field: u32, value: i32) -> Vec<u8> {
    uint(field, u64::from_le_bytes(i64::from(value).to_le_bytes()))
}

pub fn message_field(field: u32, value: &[u8]) -> Vec<u8> {
    let length = u64::try_from(value.len())
        .unwrap_or_else(|_| panic!("a length of {} bytes does not fit 64 bits", value.len()));
    let mut bytes = varint((u64::from(field) << 3) | 2);
    bytes.extend(varint(length));
    bytes.extend_from_slice(value);
    bytes
}

pub fn joined(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

pub fn insets(top: u32, bottom: u32, left: u32, right: u32) -> Vec<u8> {
    joined(&[
        &uint(1, u64::from(top)),
        &uint(2, u64::from(bottom)),
        &uint(3, u64::from(left)),
        &uint(4, u64::from(right)),
    ])
}

pub fn audio(rate: u32, depth: u32, channels: u32) -> Vec<u8> {
    joined(&[
        &uint(1, u64::from(rate)),
        &uint(2, u64::from(depth)),
        &uint(3, u64::from(channels)),
    ])
}

pub struct VideoConfigurationOffer {
    pub resolution: i32,
    pub frame_rate: i32,
    pub codec: Option<i32>,
    pub margin_width: u32,
    pub margin_height: u32,
    pub ui: Option<Vec<u8>>,
    pub pixel_aspect_ratio_e4: Option<u32>,
}

impl VideoConfigurationOffer {
    pub fn new(resolution: i32) -> Self {
        Self {
            resolution,
            frame_rate: 2,
            codec: None,
            margin_width: 0,
            margin_height: 0,
            ui: None,
            pixel_aspect_ratio_e4: None,
        }
    }
}

pub fn video(offer: &VideoConfigurationOffer) -> Vec<u8> {
    let mut bytes = joined(&[
        &int(1, offer.resolution),
        &int(2, offer.frame_rate),
        &uint(3, u64::from(offer.margin_width)),
        &uint(4, u64::from(offer.margin_height)),
        &uint(5, 160),
    ]);
    if let Some(ratio) = offer.pixel_aspect_ratio_e4 {
        bytes.extend(uint(8, u64::from(ratio)));
    }
    if let Some(codec) = offer.codec {
        bytes.extend(int(10, codec));
    }
    if let Some(ui) = &offer.ui {
        bytes.extend(message_field(11, ui));
    }
    bytes
}

pub struct OutputOffer {
    pub codec: Option<i32>,
    pub audio_type: i32,
    pub audio: Vec<Vec<u8>>,
    pub video: Vec<Vec<u8>>,
    pub display_id: Option<u32>,
    pub display_type: Option<i32>,
}

impl OutputOffer {
    pub fn video(video: Vec<u8>) -> Self {
        Self {
            codec: Some(3),
            audio_type: 0,
            audio: Vec::new(),
            video: vec![video],
            display_id: None,
            display_type: None,
        }
    }

    pub fn audio(formats: Vec<Vec<u8>>) -> Self {
        Self {
            codec: None,
            audio_type: 3,
            audio: formats,
            video: Vec::new(),
            display_id: None,
            display_type: None,
        }
    }
}

pub fn output(offer: &OutputOffer) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(codec) = offer.codec {
        bytes.extend(int(1, codec));
    }
    bytes.extend(int(2, offer.audio_type));
    for format in &offer.audio {
        bytes.extend(message_field(3, format));
    }
    for configuration in &offer.video {
        bytes.extend(message_field(4, configuration));
    }
    if let Some(id) = offer.display_id {
        bytes.extend(uint(6, u64::from(id)));
    }
    if let Some(kind) = offer.display_type {
        bytes.extend(int(7, kind));
    }
    bytes
}

pub fn offer(channel: u8, output: &[u8]) -> Offer {
    Offer {
        channel: ChannelId::advertised(u32::from(channel)).unwrap_or(ChannelId::CONTROL),
        record: message_field(3, output),
    }
}

pub fn config(status: i32, window: Option<u32>, indices: &[u32]) -> Vec<u8> {
    let mut bytes = int(1, status);
    if let Some(window) = window {
        bytes.extend(uint(2, u64::from(window)));
    }
    for index in indices {
        bytes.extend(uint(3, u64::from(*index)));
    }
    bytes
}

pub fn ack(session: i32, count: Option<u32>) -> Vec<u8> {
    let mut bytes = int(1, session);
    if let Some(count) = count {
        bytes.extend(uint(2, u64::from(count)));
    }
    bytes
}

pub fn focus(mode: i32) -> Vec<u8> {
    int(1, mode)
}

pub fn update(ui: Option<&[u8]>) -> Vec<u8> {
    ui.map_or_else(Vec::new, |ui| message_field(1, ui))
}

pub fn incoming(channel: ChannelId, id: u16, body: Vec<u8>) -> Message {
    Message::new(channel.number(), id, false, true, body)
}

pub fn every_offer() -> Vec<VideoOffer> {
    VideoOffer::every().collect()
}
