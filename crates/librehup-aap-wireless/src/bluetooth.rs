// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_registry::{ServiceCommand, ServiceEvent};
use prost::Message as _;

#[derive(prost::Message)]
struct Channel {
    #[prost(message, optional, tag = "6")]
    bluetooth: Option<BluetoothDescriptor>,
}

#[derive(prost::Message)]
struct BluetoothDescriptor {
    #[prost(string, optional, tag = "1")]
    vehicle_address: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BluetoothCommand {}

impl ServiceCommand for BluetoothCommand {
    const SERVICE: &'static str = "Bluetooth service";
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BluetoothEvent {
    VehicleAddress(Option<String>),
    OpenRefused,
}

impl ServiceEvent for BluetoothEvent {}

pub struct BluetoothService {
    vehicle_address: Option<String>,
}

impl BluetoothService {
    #[must_use]
    pub fn select(offers: &[Offer]) -> Option<(ChannelId, Self)> {
        offers.iter().find_map(|offer| {
            let descriptor = Channel::decode(offer.record.as_slice()).ok()?.bluetooth?;
            Some((
                offer.channel,
                Self {
                    vehicle_address: descriptor.vehicle_address,
                },
            ))
        })
    }

    #[must_use]
    pub fn vehicle_address(&self) -> Option<&str> {
        self.vehicle_address.as_deref()
    }
}

impl Service for BluetoothService {
    type Command = BluetoothCommand;
    type Error = Infallible;
    type Event = BluetoothEvent;

    fn opened(&mut self, _now: Duration, out: &mut Outbox<Self::Event>) -> Result<(), Self::Error> {
        out.emit(BluetoothEvent::VehicleAddress(self.vehicle_address.clone()));
        Ok(())
    }

    fn refused(&mut self, out: &mut Outbox<Self::Event>) {
        out.emit(BluetoothEvent::OpenRefused);
    }

    fn receive(
        &mut self,
        _message: &Message,
        _now: Duration,
        _out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn command(
        &mut self,
        command: Self::Command,
        _now: Duration,
        _out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        match command {}
    }
}
