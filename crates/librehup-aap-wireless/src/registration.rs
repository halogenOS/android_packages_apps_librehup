// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::error::Error as StdError;

use librehup_aap_registry::{CommandKind, Discovery, Error, Registration};

use crate::{BluetoothCommand, BluetoothService, WifiProjectionCommand, WifiProjectionService};

pub struct WirelessRegistration;

impl<E> Registration<E> for WirelessRegistration
where
    E: From<Infallible> + StdError + 'static,
{
    fn commands(&self) -> Vec<CommandKind> {
        vec![
            CommandKind::of::<BluetoothCommand>(),
            CommandKind::of::<WifiProjectionCommand>(),
        ]
    }

    fn open(&mut self, discovery: &mut Discovery<'_, E>) -> Result<(), Error<E>> {
        let bluetooth = BluetoothService::select(&discovery.offers());
        let bluetooth_address = bluetooth
            .as_ref()
            .and_then(|(_, service)| service.vehicle_address())
            .map(str::to_owned);
        if let Some((channel, service)) = bluetooth {
            discovery.open(channel, service)?;
        }
        discovery.open_offered(|offers| {
            WifiProjectionService::select(offers, bluetooth_address.as_deref())
        })
    }
}
