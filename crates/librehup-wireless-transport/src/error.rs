// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::num::TryFromIntError;

use librehup_aap_bootstrap::{Error as BootstrapError, StartRefusal};
use librehup_cause_chain::CauseChain;

use crate::{EndpointError, FailureReason, VehicleNetworkBlock};

#[derive(Debug)]
pub enum SocketBufferError {
    Io(io::Error),
    Unrepresentable(TryFromIntError),
    Invalid(i32),
}

impl Display for SocketBufferError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(_) => formatter.write_str("cannot read the socket buffer size"),
            Self::Unrepresentable(_) => {
                formatter.write_str("the socket buffer size is unrepresentable")
            }
            Self::Invalid(size) => {
                write!(formatter, "the socket reported invalid buffer size {size}")
            }
        }
    }
}

impl StdError for SocketBufferError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Unrepresentable(error) => Some(error),
            Self::Invalid(_) => None,
        }
    }
}

#[derive(Debug)]
pub enum ControlFailure {
    Io(io::Error),
    Handshake(BootstrapError),
    SocketBuffer(SocketBufferError),
    BootstrapTimedOut,
    Stopped,
}

impl Display for ControlFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(_) => formatter.write_str("the Bluetooth control byte stream failed"),
            Self::Handshake(_) => formatter.write_str("the Bluetooth bootstrap handshake failed"),
            Self::SocketBuffer(_) => {
                formatter.write_str("cannot size the buffer of the Bluetooth control stream")
            }
            Self::BootstrapTimedOut => {
                formatter.write_str("the Bluetooth bootstrap handshake timed out")
            }
            Self::Stopped => formatter.write_str("the Bluetooth control task stopped unexpectedly"),
        }
    }
}

impl StdError for ControlFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Handshake(error) => Some(error),
            Self::SocketBuffer(error) => Some(error),
            Self::BootstrapTimedOut | Self::Stopped => None,
        }
    }
}

#[derive(Debug)]
pub enum NetworkRequestError<E> {
    FrequencyRejected,
    Platform(E),
}

impl<E> Display for NetworkRequestError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FrequencyRejected => {
                formatter.write_str("the preferred Wi-Fi frequency was rejected")
            }
            Self::Platform(_) => {
                formatter.write_str("the platform cannot request the Wi-Fi network")
            }
        }
    }
}

impl<E: StdError + 'static> StdError for NetworkRequestError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::FrequencyRejected => None,
            Self::Platform(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub enum BluetoothError<E> {
    NotPaired,
    Platform(E),
}

impl<E> Display for BluetoothError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotPaired => formatter.write_str("the vehicle is not paired with the device"),
            Self::Platform(_) => formatter.write_str("the platform refused the RFCOMM connection"),
        }
    }
}

impl<E: StdError + 'static> StdError for BluetoothError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::NotPaired => None,
            Self::Platform(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub enum ConnectionStage<E> {
    InvalidEndpoint(EndpointError),
    Wifi(E),
    FrequencyRejected,
    VehicleNetwork(E),
    Blocked(VehicleNetworkBlock),
    Projection(E),
    FirstBytes(io::Error),
    ProjectionClosed,
}

impl<E> Display for ConnectionStage<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidEndpoint(_) => {
                formatter.write_str("cannot use the projection endpoint sent by the vehicle")
            }
            Self::Wifi(_) => formatter.write_str("cannot join the vehicle Wi-Fi network"),
            Self::FrequencyRejected => {
                formatter.write_str("a Wi-Fi frequency preference was rejected without a request")
            }
            Self::VehicleNetwork(_) => {
                formatter.write_str("cannot read how the system routes the vehicle Wi-Fi network")
            }
            Self::Blocked(VehicleNetworkBlock::VpnCoversVehicle) => {
                formatter.write_str("a VPN routes the vehicle network away from the vehicle")
            }
            Self::Blocked(VehicleNetworkBlock::VpnRequired) => {
                formatter.write_str("the system blocks connections without VPN")
            }
            Self::Blocked(VehicleNetworkBlock::AppNetworkRestricted) => {
                formatter.write_str("the system restricts the network access of this app")
            }
            Self::Projection(_) => formatter.write_str("cannot connect to the projection endpoint"),
            Self::FirstBytes(_) => formatter
                .write_str("cannot wait for the first bytes of the vehicle on the projection"),
            Self::ProjectionClosed => {
                formatter.write_str("the vehicle closed the projection before it sent anything")
            }
        }
    }
}

impl<E: StdError + 'static> StdError for ConnectionStage<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::InvalidEndpoint(error) => Some(error),
            Self::Wifi(error) | Self::VehicleNetwork(error) | Self::Projection(error) => {
                Some(error)
            }
            Self::FirstBytes(error) => Some(error),
            Self::FrequencyRejected | Self::Blocked(_) | Self::ProjectionClosed => None,
        }
    }
}

#[derive(Debug)]
pub enum ConnectError<E> {
    Bluetooth(BluetoothError<E>),
    Control(ControlFailure),
    Stage {
        stage: ConnectionStage<E>,
        status_report: Option<ControlFailure>,
    },
}

impl<E> ConnectError<E> {
    #[must_use]
    pub const fn reason(&self) -> FailureReason {
        match self {
            Self::Bluetooth(BluetoothError::NotPaired) => FailureReason::VehicleNotPaired,
            Self::Control(ControlFailure::Handshake(
                BootstrapError::ClosedBeforeVehicleWifiStarted,
            )) => FailureReason::VehicleWifiNotStarted,
            Self::Control(ControlFailure::Handshake(BootstrapError::StartRefused {
                status: StartRefusal::ProjectionAlreadyStarted,
            })) => FailureReason::ProjectionAlreadyStarted,
            Self::Control(ControlFailure::Handshake(BootstrapError::StartRefused {
                status: StartRefusal::VehicleWifiDisabled,
            })) => FailureReason::VehicleWifiDisabled,
            Self::Control(ControlFailure::Handshake(BootstrapError::CheckPhone)) => {
                FailureReason::CheckDevice
            }
            Self::Control(ControlFailure::Handshake(
                BootstrapError::UnsupportedSetup | BootstrapError::UnsupportedVersion { .. },
            ))
            | Self::Stage {
                stage: ConnectionStage::InvalidEndpoint(_),
                ..
            } => FailureReason::SetupUnsupported,
            Self::Stage {
                stage: ConnectionStage::Wifi(_) | ConnectionStage::FrequencyRejected,
                ..
            } => FailureReason::WifiNotJoined,
            Self::Stage {
                stage: ConnectionStage::Blocked(VehicleNetworkBlock::VpnCoversVehicle),
                ..
            } => FailureReason::VpnCoversVehicle,
            Self::Stage {
                stage: ConnectionStage::Blocked(VehicleNetworkBlock::VpnRequired),
                ..
            } => FailureReason::VpnRequired,
            Self::Bluetooth(BluetoothError::Platform(_))
            | Self::Control(_)
            | Self::Stage {
                stage:
                    ConnectionStage::VehicleNetwork(_)
                    | ConnectionStage::Blocked(VehicleNetworkBlock::AppNetworkRestricted)
                    | ConnectionStage::Projection(_)
                    | ConnectionStage::FirstBytes(_)
                    | ConnectionStage::ProjectionClosed,
                ..
            } => FailureReason::ConnectionFailed,
        }
    }
}

impl<E> Display for ConnectError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bluetooth(_) => {
                formatter.write_str("cannot connect to the Bluetooth bootstrap service")
            }
            Self::Control(_) => formatter.write_str("the Bluetooth control connection failed"),
            Self::Stage {
                status_report: None,
                ..
            } => formatter.write_str("a stage of the wireless connection failed"),
            Self::Stage {
                status_report: Some(report),
                ..
            } => write!(
                formatter,
                "a stage of the wireless connection failed, and reporting it to the vehicle also \
                 failed ({})",
                CauseChain(report)
            ),
        }
    }
}

impl<E: StdError + 'static> StdError for ConnectError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Bluetooth(error) => Some(error),
            Self::Control(error) => Some(error),
            Self::Stage { stage, .. } => Some(stage),
        }
    }
}
