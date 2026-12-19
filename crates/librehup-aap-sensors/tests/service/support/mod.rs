// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_sensors::{Event, SensorService};
use librehup_vehicle_data::{
    VehicleDataState, VehicleDataSubscriber, VehicleReadings, vehicle_data_flow,
};

pub const RESPONSE: u16 = 0x8002;
pub const BATCH: u16 = 0x8003;
pub const ERROR: u16 = 0x8004;

pub struct Harness {
    pub service: SensorService,
    channel: ChannelId,
    vehicle_data: VehicleDataSubscriber,
}

impl Harness {
    pub fn new(sensors: &[i32]) -> Self {
        let channel = channel_id(4);
        let offer = Offer {
            channel,
            record: offer_record(sensors),
        };
        let (publisher, vehicle_data) = vehicle_data_flow();
        let Some((selected, service)) = SensorService::select(&[offer], publisher) else {
            panic!("sensor offer was not selected");
        };
        assert_eq!(selected, channel);
        Self {
            service,
            channel,
            vehicle_data,
        }
    }

    pub fn accepted(sensors: &[i32]) -> Self {
        let mut harness = Self::new(sensors);
        let (messages, events) = harness.open();
        assert_eq!(messages.len(), sensors.len());
        assert_eq!(events, []);
        for _ in 0..sensors.len() {
            let (messages, events) = harness.receive(RESPONSE, &[8, 0]);
            assert_eq!(messages, []);
            assert_eq!(events, []);
        }
        harness
    }

    pub fn open(&mut self) -> (Vec<Message>, Vec<Event>) {
        let mut out = Outbox::new(self.channel);
        assert!(self.service.opened(Duration::ZERO, &mut out).is_ok());
        out.into_parts()
    }

    pub fn refused(&mut self) -> Vec<Event> {
        let mut out = Outbox::new(self.channel);
        self.service.refused(&mut out);
        let (messages, events) = out.into_parts();
        assert_eq!(messages, []);
        events
    }

    pub fn receive(&mut self, id: u16, body: &[u8]) -> (Vec<Message>, Vec<Event>) {
        let message = Message::new(self.channel.number(), id, false, true, body.to_vec());
        let mut out = Outbox::new(self.channel);
        assert!(
            self.service
                .receive(&message, Duration::ZERO, &mut out)
                .is_ok()
        );
        out.into_parts()
    }

    pub fn events(&mut self, id: u16, body: &[u8]) -> Vec<Event> {
        let (messages, events) = self.receive(id, body);
        assert_eq!(messages, []);
        events
    }

    pub fn readings_changed(&mut self) -> Option<VehicleReadings> {
        self.vehicle_data.changed()
    }

    pub fn vehicle_data_changed(&mut self) -> Option<VehicleDataState> {
        self.readings_changed().map(|readings| readings.vitals)
    }
}

pub fn channel_id(id: u32) -> ChannelId {
    match ChannelId::advertised(id) {
        Some(channel) => channel,
        None => panic!("invalid test channel"),
    }
}

pub fn offer_record(sensors: &[i32]) -> Vec<u8> {
    let mut source = Vec::new();
    for sensor in sensors {
        source.extend(bytes_field(1, &int32_field(1, *sensor)));
    }
    bytes_field(2, &source)
}

pub fn int32_field(field: u32, value: i32) -> Vec<u8> {
    varint_field(field, u64::from_be_bytes(i64::from(value).to_be_bytes()))
}

pub fn uint32_field(field: u32, value: u32) -> Vec<u8> {
    varint_field(field, u64::from(value))
}

pub fn bool_field(field: u32, value: bool) -> Vec<u8> {
    varint_field(field, u64::from(value))
}

pub fn bytes_field(field: u32, value: &[u8]) -> Vec<u8> {
    let mut bytes = varint(u64::from(field) << 3 | 2);
    let length = match u64::try_from(value.len()) {
        Ok(length) => length,
        Err(error) => panic!("test body is too long: {error}"),
    };
    bytes.extend(varint(length));
    bytes.extend_from_slice(value);
    bytes
}

pub fn batch(field: u32, messages: &[Vec<u8>]) -> Vec<u8> {
    messages
        .iter()
        .flat_map(|message| bytes_field(field, message))
        .collect()
}

fn varint_field(field: u32, value: u64) -> Vec<u8> {
    let mut bytes = varint(u64::from(field) << 3);
    bytes.extend(varint(value));
    bytes
}

fn varint(mut value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let mut byte = match u8::try_from(value & 0x7f) {
            Ok(byte) => byte,
            Err(error) => panic!("invalid varint byte: {error}"),
        };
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
