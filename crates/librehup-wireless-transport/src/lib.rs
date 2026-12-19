// SPDX-License-Identifier: GPL-3.0-only

mod address;
mod bridge;
mod connection;
mod control;
mod error;
mod network;
mod path;
#[cfg(test)]
mod tests;
mod vehicle;

pub use address::ServiceUuid;
pub use bridge::{BridgeBuffers, BridgeSocket, receive_buffer_capacity};
pub use connection::{Platform, WirelessConnection};
pub use control::ControlEvent;
pub use error::{
    BluetoothError, ConnectError, ConnectionStage, ControlFailure, NetworkRequestError,
    SocketBufferError,
};
pub use librehup_aap_bootstrap::{
    AccessPoint, BootstrapMessageDetails, BootstrapParameters, Frequency, MacAddress,
    ProjectionEndpoint, ProtocolVersion, SecurityMode, SetupStatus,
};
pub use librehup_vehicle_memory::{
    AddressError, BluetoothAddress, EndpointError, MaskedAddress, PairedVehicle, ProjectionAddress,
    VehicleName, VehicleNetwork,
};
pub use network::{
    InterfaceName, NetworkBlocks, RouteKind, SocketBinding, VehicleNetworkBlock,
    VehicleNetworkState, Vpn, VpnRoute,
};
pub use path::{PathEnd, PathNote, PathObserver, PathStopped, dial, join_remembered, listen};
pub use vehicle::{FailureReason, WirelessStage};
