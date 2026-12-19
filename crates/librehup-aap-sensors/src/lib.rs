// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod decode;
mod wire;

use std::collections::{BTreeSet, VecDeque};
use std::convert::Infallible;
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_registry::{
    CommandKind, Discovery, Error, Registration, ServiceCommand, ServiceEvent,
};
use librehup_vehicle_data::{Sensor, SensorAvailability, VehicleDataPublisher};
use prost::Message as _;
use wire::{Channel, SensorRequest, Status};

const SENSOR_RESPONSE: u16 = 0x8002;
const SENSOR_BATCH: u16 = 0x8003;
const SENSOR_ERROR: u16 = 0x8004;
const REQUEST: u16 = 0x8001;
const REQUEST_ORDER: [Sensor; 7] = [
    Sensor::NightMode,
    Sensor::Location,
    Sensor::Speed,
    Sensor::Fuel,
    Sensor::ParkingBrake,
    Sensor::Gear,
    Sensor::GpsSatellites,
];

const fn wire_id(sensor: Sensor) -> i32 {
    match sensor {
        Sensor::NightMode => 10,
        Sensor::Location => 1,
        Sensor::Speed => 3,
        Sensor::Fuel => 6,
        Sensor::ParkingBrake => 7,
        Sensor::Gear => 8,
        Sensor::GpsSatellites => 21,
    }
}

fn sensor_of_wire_id(id: i32) -> Option<Sensor> {
    REQUEST_ORDER
        .into_iter()
        .find(|&sensor| wire_id(sensor) == id)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Refused {
        sensor: Option<Sensor>,
        status: Option<i32>,
    },
    Unreadable {
        sensor: Sensor,
    },
}

impl ServiceEvent for Event {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {}

impl ServiceCommand for Command {
    const SERVICE: &'static str = "sensor service";
}

pub struct SensorRegistration {
    pub vehicle_data: VehicleDataPublisher,
}

impl<E> Registration<E> for SensorRegistration
where
    E: From<Infallible> + std::error::Error + 'static,
{
    fn commands(&self) -> Vec<CommandKind> {
        vec![CommandKind::of::<Command>()]
    }

    fn open(&mut self, discovery: &mut Discovery<'_, E>) -> Result<(), Error<E>> {
        discovery.open_offered(|offers| SensorService::select(offers, self.vehicle_data.clone()))
    }
}

enum Phase {
    AwaitingOpen,
    Requested {
        awaiting: VecDeque<Sensor>,
        accepted: BTreeSet<Sensor>,
    },
    Refused,
}

pub struct SensorService {
    selected: Vec<Sensor>,
    phase: Phase,
    vehicle_data: VehicleDataPublisher,
}

impl SensorService {
    #[must_use]
    pub fn select(
        offers: &[Offer],
        vehicle_data: VehicleDataPublisher,
    ) -> Option<(ChannelId, Self)> {
        let (channel, selected) = offers.iter().find_map(|offer| {
            let descriptor = Channel::decode(offer.record.as_slice()).ok()?;
            let listed: BTreeSet<i32> = descriptor
                .sensor?
                .sensors
                .into_iter()
                .map(|sensor| sensor.sensor_type)
                .collect();
            let selected: Vec<Sensor> = REQUEST_ORDER
                .into_iter()
                .filter(|&sensor| listed.contains(&wire_id(sensor)))
                .collect();
            (!selected.is_empty()).then_some((offer.channel, selected))
        })?;
        let service = Self {
            selected,
            phase: Phase::AwaitingOpen,
            vehicle_data,
        };
        Some((channel, service))
    }

    fn oldest_unanswered(&mut self) -> Option<Sensor> {
        match &mut self.phase {
            Phase::Requested { awaiting, .. } => awaiting.pop_front(),
            Phase::AwaitingOpen | Phase::Refused => None,
        }
    }

    fn refuse(&mut self, sensor: Sensor) {
        if let Phase::Requested { accepted, .. } = &mut self.phase {
            let _was_accepted = accepted.remove(&sensor);
        }
    }

    fn accepted(&self) -> Option<&BTreeSet<Sensor>> {
        match &self.phase {
            Phase::Requested { accepted, .. } => Some(accepted),
            Phase::AwaitingOpen | Phase::Refused => None,
        }
    }

    fn answer_request(&mut self, body: &[u8], out: &mut Outbox<Event>) {
        let Some(sensor) = self.oldest_unanswered() else {
            return;
        };
        let status = Status::decode(body).ok().and_then(|status| status.status);
        if status != Some(0) {
            self.refuse(sensor);
            out.emit(Event::Refused {
                sensor: Some(sensor),
                status,
            });
        }
    }

    fn read_batch(&self, body: &[u8], out: &mut Outbox<Event>) {
        let Some(accepted) = self.accepted() else {
            return;
        };
        for sensor in REQUEST_ORDER
            .into_iter()
            .filter(|sensor| accepted.contains(sensor))
        {
            match decode::decode_batch(sensor, body) {
                Ok(Some(values)) => self.vehicle_data.publish(values),
                Ok(None) => {}
                Err(_) => out.emit(Event::Unreadable { sensor }),
            }
        }
    }

    fn report_error(&self, body: &[u8], out: &mut Outbox<Event>) {
        let Ok(error) = wire::SensorError::decode(body) else {
            return;
        };
        let Some(sensor) = sensor_of_wire_id(error.sensor_type)
            .filter(|sensor| self.accepted().is_some_and(|read| read.contains(sensor)))
        else {
            return;
        };
        let availability = match error.error_type {
            1 => SensorAvailability::Available,
            2 => SensorAvailability::FailedForNow,
            3 => SensorAvailability::FailedForGood,
            _ => {
                out.emit(Event::Unreadable { sensor });
                return;
            }
        };
        self.vehicle_data.publish_availability(sensor, availability);
    }
}

impl Service for SensorService {
    type Command = Command;
    type Error = Infallible;
    type Event = Event;

    fn opened(&mut self, _now: Duration, out: &mut Outbox<Event>) -> Result<(), Infallible> {
        if !matches!(self.phase, Phase::AwaitingOpen) {
            return Ok(());
        }
        for sensor in &self.selected {
            let request = SensorRequest {
                sensor_type: wire_id(*sensor),
                min_update_period: 0,
            };
            out.send(REQUEST, request.encode_to_vec());
        }
        self.phase = Phase::Requested {
            awaiting: self.selected.iter().copied().collect(),
            accepted: self.selected.iter().copied().collect(),
        };
        Ok(())
    }

    fn refused(&mut self, out: &mut Outbox<Event>) {
        if matches!(self.phase, Phase::AwaitingOpen) {
            self.phase = Phase::Refused;
            out.emit(Event::Refused {
                sensor: None,
                status: None,
            });
        }
    }

    fn receive(
        &mut self,
        message: &Message,
        _now: Duration,
        out: &mut Outbox<Event>,
    ) -> Result<(), Infallible> {
        if message.is_control() {
            return Ok(());
        }
        match message.id() {
            SENSOR_RESPONSE => self.answer_request(message.body(), out),
            SENSOR_BATCH => self.read_batch(message.body(), out),
            SENSOR_ERROR => self.report_error(message.body(), out),
            _ => {}
        }
        Ok(())
    }

    fn command(
        &mut self,
        command: Command,
        _now: Duration,
        _out: &mut Outbox<Event>,
    ) -> Result<(), Infallible> {
        match command {}
    }
}
