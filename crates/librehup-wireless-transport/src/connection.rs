// SPDX-License-Identifier: GPL-3.0-only
use std::io::{self, Read, Write};
use std::net::TcpStream;

use librehup_aap_bootstrap::{AccessPoint, Frequency};

use crate::control::ControlTask;
use crate::{
    BluetoothAddress, BluetoothError, BridgeBuffers, BridgeSocket, ControlEvent, ControlFailure,
    NetworkRequestError, ProjectionAddress, ServiceUuid, SocketBinding, VehicleNetwork,
    VehicleNetworkState,
};

pub trait Platform {
    type BluetoothLease;
    type NetworkLease;
    type Error;

    /// # Errors
    /// Returns an unpaired vehicle or the platform failure that prevented the RFCOMM connection.
    fn dial_bluetooth(
        &mut self,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: BridgeSocket,
        buffers: BridgeBuffers,
    ) -> Result<Self::BluetoothLease, BluetoothError<Self::Error>>;

    /// # Errors
    /// Returns an unpaired vehicle or the platform failure that ended the RFCOMM server before the vehicle
    /// connected.
    fn listen_bluetooth(
        &mut self,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: BridgeSocket,
        buffers: BridgeBuffers,
    ) -> Result<Self::BluetoothLease, BluetoothError<Self::Error>>;

    /// # Errors
    /// Returns a rejected optional frequency or the platform failure that prevented the request.
    fn request_network(
        &mut self,
        access_point: &AccessPoint,
        frequency: Option<Frequency>,
    ) -> Result<Self::NetworkLease, NetworkRequestError<Self::Error>>;

    /// # Errors
    /// Returns the platform failure that prevented reading how the system routes the vehicle network.
    fn vehicle_network(
        &mut self,
        network: &Self::NetworkLease,
        endpoint: ProjectionAddress,
    ) -> Result<VehicleNetworkState, Self::Error>;

    /// # Errors
    /// Returns the platform failure that prevented a TCP connection on the selected network.
    fn connect_projection(
        &mut self,
        endpoint: ProjectionAddress,
        network: &Self::NetworkLease,
        binding: &SocketBinding,
    ) -> Result<TcpStream, Self::Error>;
}

pub struct WirelessConnection<P: Platform> {
    stream: TcpStream,
    network: VehicleNetwork,
    control: Option<ControlTask>,
    _bluetooth: Option<P::BluetoothLease>,
    _network: P::NetworkLease,
}

impl<P: Platform> WirelessConnection<P> {
    pub(crate) const fn new(
        stream: TcpStream,
        network: VehicleNetwork,
        control: Option<ControlTask>,
        bluetooth: Option<P::BluetoothLease>,
        network_lease: P::NetworkLease,
    ) -> Self {
        Self {
            stream,
            network,
            control,
            _bluetooth: bluetooth,
            _network: network_lease,
        }
    }

    #[must_use]
    pub const fn stream(&self) -> &TcpStream {
        &self.stream
    }

    #[must_use]
    pub fn stream_mut(&mut self) -> &mut TcpStream {
        &mut self.stream
    }

    #[must_use]
    pub const fn vehicle_network(&self) -> &VehicleNetwork {
        &self.network
    }

    /// # Errors
    /// Returns an error if the Bluetooth control task ended without reporting its state.
    pub fn try_control_event(&self) -> Result<Option<ControlEvent>, ControlFailure> {
        self.control
            .as_ref()
            .map_or(Ok(None), ControlTask::try_event)
    }
}

impl<P: Platform> Read for WirelessConnection<P> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buffer)
    }
}

impl<P: Platform> Write for WirelessConnection<P> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.stream.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}
