// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::net::TcpStream;
use std::time::{Duration, Instant};

use librehup_aap_bootstrap::{
    BootstrapMessageDetails, BootstrapParameters, ConnectStatus, SetupStatus,
};

use crate::bridge::pair_buffers;
use crate::control::ControlTask;
use crate::{
    BluetoothAddress, BluetoothError, BridgeBuffers, BridgeSocket, ConnectError, ConnectionStage,
    ControlEvent, ControlFailure, NetworkRequestError, Platform, ProjectionAddress, ServiceUuid,
    VehicleNetwork, WirelessConnection, WirelessStage,
};

const WIFI_DETAILS_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ClaimWhen {
    FirstFrame,
    VehicleWifiReady,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathNote {
    BootstrapMessage {
        id: u16,
        details: BootstrapMessageDetails,
    },
    BootstrapSent {
        id: u16,
        payload_len: usize,
    },
    StartResponse(SetupStatus),
    VehicleWifiStarting,
    NetworkRequested,
    NetworkAvailable,
    TcpConnected,
    FirstProjectionBytes,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PathStopped;

#[derive(Debug)]
pub enum PathEnd<E> {
    Stopped,
    Failed(ConnectError<E>),
}

impl<E> Display for PathEnd<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stopped => {
                formatter.write_str("the path stopped since another path owns the vehicle")
            }
            Self::Failed(_) => formatter.write_str("the wireless path failed"),
        }
    }
}

impl<E: StdError + 'static> StdError for PathEnd<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Stopped => None,
            Self::Failed(error) => Some(error),
        }
    }
}

impl<E> From<PathStopped> for PathEnd<E> {
    fn from(PathStopped: PathStopped) -> Self {
        Self::Stopped
    }
}

impl<E> From<ConnectError<E>> for PathEnd<E> {
    fn from(error: ConnectError<E>) -> Self {
        Self::Failed(error)
    }
}

pub trait PathObserver {
    fn stage(&mut self, stage: WirelessStage);

    fn note(&mut self, note: PathNote);

    /// # Errors
    /// Returns `PathStopped` when another path owns the vehicle or the path was stopped.
    fn claim(&mut self) -> Result<(), PathStopped>;

    fn stopped(&self) -> bool;
}

/// # Errors
/// Returns a stop once another path owns the vehicle, or the stage where the first operation failed
/// and the typed cause of that failure.
pub fn dial<P: Platform>(
    platform: &mut P,
    vehicle: &BluetoothAddress,
    observer: &mut impl PathObserver,
) -> Result<WirelessConnection<P>, PathEnd<P::Error>> {
    until_stopped(observer, |observer| {
        over_bluetooth(
            platform,
            ClaimWhen::VehicleWifiReady,
            observer,
            |platform, bridge, buffers| {
                platform.dial_bluetooth(vehicle, ServiceUuid::AAP_BOOTSTRAP, bridge, buffers)
            },
        )
    })
}

/// # Errors
/// Returns a stop once another path owns the vehicle, or the stage where the first operation failed
/// and the typed cause of that failure.
pub fn listen<P: Platform>(
    platform: &mut P,
    vehicle: &BluetoothAddress,
    observer: &mut impl PathObserver,
) -> Result<WirelessConnection<P>, PathEnd<P::Error>> {
    until_stopped(observer, |observer| {
        over_bluetooth(
            platform,
            ClaimWhen::FirstFrame,
            observer,
            |platform, bridge, buffers| {
                platform.listen_bluetooth(vehicle, ServiceUuid::AAP_BOOTSTRAP, bridge, buffers)
            },
        )
    })
}

/// # Errors
/// Returns a stop once another path owns the vehicle, or the stage where the first operation failed
/// and the typed cause of that failure.
pub fn join_remembered<P: Platform>(
    platform: &mut P,
    network: &VehicleNetwork,
    observer: &mut impl PathObserver,
) -> Result<WirelessConnection<P>, PathEnd<P::Error>> {
    until_stopped(observer, |observer| {
        let joined = join(platform, network, None, observer)?;
        await_first_bytes(&joined.stream, observer)?;
        observer.claim()?;
        Ok(WirelessConnection::new(
            joined.stream,
            network.clone(),
            None,
            None,
            joined.lease,
        ))
    })
}

fn until_stopped<O: PathObserver, T, E>(
    observer: &mut O,
    run: impl FnOnce(&mut O) -> Result<T, PathEnd<E>>,
) -> Result<T, PathEnd<E>> {
    run(observer).map_err(|end| {
        if observer.stopped() {
            PathEnd::Stopped
        } else {
            end
        }
    })
}

fn over_bluetooth<P: Platform>(
    platform: &mut P,
    claim_when: ClaimWhen,
    observer: &mut impl PathObserver,
    open: impl FnOnce(
        &mut P,
        BridgeSocket,
        BridgeBuffers,
    ) -> Result<P::BluetoothLease, BluetoothError<P::Error>>,
) -> Result<WirelessConnection<P>, PathEnd<P::Error>> {
    let (rust, bridge) = BridgeSocket::pair()
        .map_err(ControlFailure::Io)
        .map_err(ConnectError::Control)?;
    let (rust_receive_capacity, buffers) = pair_buffers(&bridge, &rust)
        .map_err(ControlFailure::SocketBuffer)
        .map_err(ConnectError::Control)?;
    observer.stage(WirelessStage::Bluetooth);
    let bluetooth = open(platform, bridge, buffers).map_err(ConnectError::Bluetooth)?;
    observer.stage(WirelessStage::WifiDetails);
    let control = ControlTask::start(rust, rust_receive_capacity).map_err(ConnectError::Control)?;
    let parameters = receive_parameters(&control, WIFI_DETAILS_TIMEOUT, claim_when, observer)?;
    let endpoint = match ProjectionAddress::from_endpoint(parameters.endpoint()) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            return Err(stage_failure(
                Some(&control),
                ConnectStatus::InvalidHost,
                ConnectionStage::InvalidEndpoint(error),
            )
            .into());
        }
    };
    let network = VehicleNetwork::new(
        parameters.access_point().clone(),
        endpoint,
        parameters.announced_frequency(),
    );
    let joined = join(platform, &network, Some(&control), observer)?;
    control
        .report(ConnectStatus::Success)
        .map_err(ConnectError::Control)?;
    await_first_bytes(&joined.stream, observer)?;
    Ok(WirelessConnection::new(
        joined.stream,
        network,
        Some(control),
        Some(bluetooth),
        joined.lease,
    ))
}

enum BootstrapWait {
    FirstFrame,
    WifiDetails { deadline: Instant },
    VehicleWifiStart,
}

fn receive_parameters<E>(
    control: &ControlTask,
    wifi_details_timeout: Duration,
    claim_when: ClaimWhen,
    observer: &mut impl PathObserver,
) -> Result<BootstrapParameters, PathEnd<E>> {
    let mut claimed = false;
    let mut wait = BootstrapWait::FirstFrame;
    loop {
        let event = match control.try_event() {
            Ok(Some(event)) => event,
            Ok(None) => {
                let Some(event) = wait_for_control_event(control, &wait)? else {
                    continue;
                };
                event
            }
            Err(error) => return Err(ConnectError::Control(error).into()),
        };
        match event {
            ControlEvent::Received { id, details } => {
                observer.note(PathNote::BootstrapMessage { id, details });
                frame_heard(
                    claim_when,
                    &mut claimed,
                    &mut wait,
                    wifi_details_timeout,
                    observer,
                )?;
            }
            ControlEvent::Sent { id, payload_len } => {
                observer.note(PathNote::BootstrapSent { id, payload_len });
            }
            ControlEvent::StartResponse(status) => {
                observer.note(PathNote::StartResponse(status));
                frame_heard(
                    claim_when,
                    &mut claimed,
                    &mut wait,
                    wifi_details_timeout,
                    observer,
                )?;
            }
            ControlEvent::VehicleWifiStarting => {
                if !matches!(wait, BootstrapWait::VehicleWifiStart) {
                    observer.note(PathNote::VehicleWifiStarting);
                    observer.stage(WirelessStage::VehicleWifiStart);
                    wait = BootstrapWait::VehicleWifiStart;
                }
            }
            ControlEvent::VehicleWifiStarted => {
                if !claimed {
                    claimed = true;
                    observer.claim()?;
                }
                observer.stage(WirelessStage::WifiDetails);
                wait = BootstrapWait::WifiDetails {
                    deadline: Instant::now() + wifi_details_timeout,
                };
            }
            ControlEvent::Parameters(parameters) => {
                if !claimed {
                    observer.claim()?;
                }
                return Ok(parameters);
            }
            ControlEvent::MessageFailed(_) => {}
            ControlEvent::Closed => {
                return Err(ConnectError::Control(ControlFailure::Stopped).into());
            }
            ControlEvent::Failed(error) => return Err(ConnectError::Control(error).into()),
        }
    }
}

fn frame_heard<E>(
    claim_when: ClaimWhen,
    claimed: &mut bool,
    wait: &mut BootstrapWait,
    wifi_details_timeout: Duration,
    observer: &mut impl PathObserver,
) -> Result<(), PathEnd<E>> {
    if claim_when == ClaimWhen::FirstFrame && !*claimed {
        *claimed = true;
        observer.claim()?;
        *wait = BootstrapWait::WifiDetails {
            deadline: Instant::now() + wifi_details_timeout,
        };
    } else if matches!(wait, BootstrapWait::FirstFrame) {
        *wait = BootstrapWait::WifiDetails {
            deadline: Instant::now() + wifi_details_timeout,
        };
    }
    Ok(())
}

fn wait_for_control_event<E>(
    control: &ControlTask,
    wait: &BootstrapWait,
) -> Result<Option<ControlEvent>, PathEnd<E>> {
    let deadline = match wait {
        BootstrapWait::FirstFrame | BootstrapWait::VehicleWifiStart => {
            return control
                .next_event()
                .map(Some)
                .map_err(|error| ConnectError::Control(error).into());
        }
        BootstrapWait::WifiDetails { deadline } => *deadline,
    };
    let now = Instant::now();
    if now >= deadline {
        return Err(ConnectError::Control(ControlFailure::BootstrapTimedOut).into());
    }
    control
        .next_event_timeout(deadline.saturating_duration_since(now))
        .map_err(|error| ConnectError::Control(error).into())
}

struct Joined<L> {
    lease: L,
    stream: TcpStream,
}

fn join<P: Platform>(
    platform: &mut P,
    network: &VehicleNetwork,
    control: Option<&ControlTask>,
    observer: &mut impl PathObserver,
) -> Result<Joined<P::NetworkLease>, ConnectError<P::Error>> {
    observer.stage(WirelessStage::WifiJoin);
    observer.note(PathNote::NetworkRequested);
    let access_point = network.access_point();
    let frequency = network.frequency();
    let requested = match platform.request_network(access_point, frequency) {
        Err(NetworkRequestError::FrequencyRejected) if frequency.is_some() => {
            platform.request_network(access_point, None)
        }
        requested => requested,
    };
    let lease = match requested {
        Ok(lease) => lease,
        Err(NetworkRequestError::FrequencyRejected) => {
            return Err(stage_failure(
                control,
                ConnectStatus::WifiNetworkUnavailable,
                ConnectionStage::FrequencyRejected,
            ));
        }
        Err(NetworkRequestError::Platform(error)) => {
            return Err(stage_failure(
                control,
                ConnectStatus::WifiNetworkUnavailable,
                ConnectionStage::Wifi(error),
            ));
        }
    };
    observer.note(PathNote::NetworkAvailable);
    observer.stage(WirelessStage::Projection);
    let endpoint = network.endpoint();
    let binding = match platform.vehicle_network(&lease, endpoint) {
        Ok(state) => state.binding().map_err(ConnectionStage::Blocked),
        Err(error) => Err(ConnectionStage::VehicleNetwork(error)),
    };
    let stream = match binding {
        Ok(binding) => platform
            .connect_projection(endpoint, &lease, &binding)
            .map_err(ConnectionStage::Projection),
        Err(stage) => Err(stage),
    };
    match stream {
        Ok(stream) => {
            observer.note(PathNote::TcpConnected);
            Ok(Joined { lease, stream })
        }
        Err(stage) => Err(stage_failure(control, ConnectStatus::CheckPhone, stage)),
    }
}

fn await_first_bytes<E>(
    stream: &TcpStream,
    observer: &mut impl PathObserver,
) -> Result<(), ConnectError<E>> {
    let mut first = [0; 1];
    loop {
        let stage = match stream.peek(&mut first) {
            Ok(0) => ConnectionStage::ProjectionClosed,
            Ok(_) => {
                observer.note(PathNote::FirstProjectionBytes);
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => ConnectionStage::FirstBytes(error),
        };
        return Err(ConnectError::Stage {
            stage,
            status_report: None,
        });
    }
}

fn stage_failure<E>(
    control: Option<&ControlTask>,
    status: ConnectStatus,
    stage: ConnectionStage<E>,
) -> ConnectError<E> {
    let status_report = control.and_then(|control| control.report(status).err());
    ConnectError::Stage {
        stage,
        status_report,
    }
}

#[cfg(test)]
mod tests;
