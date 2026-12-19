// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_input::{Command, Event, Input, Rectangle, Size, VideoGeometry, VideoState};
use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};

pub const INPUT_REPORT: u16 = 0x8001;
pub const KEY_BINDING_RESPONSE: u16 = 0x8003;

pub fn varint(mut value: u64) -> Vec<u8> {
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

pub fn varint_field(field: u32, value: u64) -> Vec<u8> {
    let mut bytes = varint(u64::from(field << 3));
    bytes.extend(varint(value));
    bytes
}

pub fn bytes_field(field: u32, value: &[u8]) -> Vec<u8> {
    let mut bytes = varint(u64::from((field << 3) | 2));
    let length = u64::try_from(value.len())
        .unwrap_or_else(|error| panic!("test field is too long: {error}"));
    bytes.extend(varint(length));
    bytes.extend_from_slice(value);
    bytes
}

fn signed(value: i32) -> u64 {
    u64::from_le_bytes(i64::from(value).to_le_bytes())
}

pub fn input_source(
    keycodes: &[i32],
    display_id: Option<u32>,
    touchscreens: usize,
    touchpads: usize,
) -> Vec<u8> {
    let packed = keycodes
        .iter()
        .flat_map(|&key| varint(signed(key)))
        .collect::<Vec<_>>();
    let mut source = if packed.is_empty() {
        Vec::new()
    } else {
        bytes_field(1, &packed)
    };
    for _ in 0..touchscreens {
        let mut touchscreen = varint_field(1, 800);
        touchscreen.extend(varint_field(2, 480));
        source.extend(bytes_field(2, &touchscreen));
    }
    for _ in 0..touchpads {
        source.extend(bytes_field(3, &[]));
    }
    if let Some(display_id) = display_id {
        source.extend(varint_field(5, u64::from(display_id)));
    }
    source
}

pub fn channel_record(source: &[u8]) -> Vec<u8> {
    bytes_field(4, source)
}

pub fn status(status: Option<i32>) -> Vec<u8> {
    status.map_or_else(Vec::new, |status| varint_field(1, signed(status)))
}

pub fn touch_event(
    action: Option<i32>,
    index: Option<u32>,
    pointers: &[(u32, u32, u32)],
) -> Vec<u8> {
    let mut touch = Vec::new();
    for &(id, x, y) in pointers {
        let mut pointer = varint_field(1, u64::from(x));
        pointer.extend(varint_field(2, u64::from(y)));
        pointer.extend(varint_field(3, u64::from(id)));
        touch.extend(bytes_field(1, &pointer));
    }
    if let Some(index) = index {
        touch.extend(varint_field(2, u64::from(index)));
    }
    if let Some(action) = action {
        touch.extend(varint_field(3, signed(action)));
    }
    touch
}

pub fn key_event(keys: &[(u32, bool, Option<bool>)]) -> Vec<u8> {
    let mut event = Vec::new();
    for &(keycode, down, long_press) in keys {
        let mut key = varint_field(1, u64::from(keycode));
        key.extend(varint_field(2, u64::from(down)));
        if let Some(long_press) = long_press {
            key.extend(varint_field(4, u64::from(long_press)));
        }
        event.extend(bytes_field(1, &key));
    }
    event
}

pub fn input_report(timestamp: u64, touch: Option<&[u8]>, key: Option<&[u8]>) -> Vec<u8> {
    let mut report = varint_field(1, timestamp);
    if let Some(touch) = touch {
        report.extend(bytes_field(3, touch));
    }
    if let Some(key) = key {
        report.extend(bytes_field(4, key));
    }
    report
}

pub fn geometry(frame: Size, shown: Rectangle) -> VideoGeometry {
    match VideoGeometry::new(frame, shown) {
        Ok(geometry) => geometry,
        Err(error) => panic!("invalid test geometry: {error}"),
    }
}

pub struct Harness {
    pub input: Input,
    pub channel: ChannelId,
}

impl Harness {
    pub fn new(keycodes: &[i32]) -> Self {
        let record = channel_record(&input_source(keycodes, None, 1, 0));
        let channel = ChannelId::advertised(7).unwrap_or_else(|| panic!("invalid test channel"));
        let offers = [Offer {
            channel,
            record: record.clone(),
        }];
        let (selected, input) = Input::select(&offers, 0)
            .unwrap_or_else(|| panic!("test input offer was not selected"));
        assert_eq!(selected, channel);
        Self { input, channel }
    }

    pub fn opened(&mut self) -> Vec<Message> {
        let mut out = Outbox::new(self.channel);
        assert!(self.input.opened(Duration::ZERO, &mut out).is_ok());
        out.into_parts().0
    }

    pub fn receive(&mut self, id: u16, body: &[u8]) -> Vec<Event> {
        let message = Message::new(self.channel.number(), id, false, true, body.to_vec());
        let mut out = Outbox::new(self.channel);
        assert!(
            self.input
                .receive(&message, Duration::ZERO, &mut out)
                .is_ok()
        );
        out.into_parts().1
    }

    pub fn video(&mut self, started: bool) -> Vec<Event> {
        self.video_with(
            geometry(
                Size {
                    width: 800,
                    height: 480,
                },
                Rectangle {
                    left: 0,
                    top: 0,
                    width: 800,
                    height: 480,
                },
            ),
            started,
        )
    }

    pub fn video_with(&mut self, geometry: VideoGeometry, started: bool) -> Vec<Event> {
        let state = if started {
            VideoState::Started(geometry)
        } else {
            VideoState::Stopped
        };
        let mut out = Outbox::new(self.channel);
        assert!(
            self.input
                .command(Command::Video(state), Duration::ZERO, &mut out)
                .is_ok()
        );
        out.into_parts().1
    }

    pub fn bind(&mut self) {
        drop(self.opened());
        assert_eq!(
            self.receive(KEY_BINDING_RESPONSE, &status(Some(0))),
            [Event::Ready]
        );
    }

    pub fn ready(&mut self) {
        self.bind();
        assert_eq!(self.video(true), []);
    }

    pub fn touch(
        &mut self,
        action: Option<i32>,
        index: Option<u32>,
        pointers: &[(u32, u32, u32)],
    ) -> Vec<Event> {
        let touch = touch_event(action, index, pointers);
        self.receive(INPUT_REPORT, &input_report(1, Some(&touch), None))
    }
}
