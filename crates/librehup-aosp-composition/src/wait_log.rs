// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aosp_host::{Priority, log_warning, write_log};
use librehup_aosp_wireless::VehicleSignal;
use librehup_cause_chain::CauseChain;
use librehup_usb_transport::UsbCable;
use librehup_vehicle_memory::{Trip, TripEvent};
use librehup_wireless_transport::{
    BootstrapMessageDetails, FailureReason, PathNote, WirelessStage,
};
use librehup_wireless_wait::{Hold, WaitEnd, WirelessPath};

const TAG: &str = "Librehup";

pub(crate) enum WaitNote<'a> {
    Sighting(&'a VehicleSignal),
    Cable(UsbCable),
    NetworkUnreadable,
    Held {
        path: WirelessPath,
        hold: Hold,
    },
    Remembered {
        event: TripEvent,
        trip: Trip,
    },
    Started(WirelessPath),
    Stopped(WirelessPath),
    Stage {
        path: WirelessPath,
        stage: WirelessStage,
    },
    Progress {
        path: WirelessPath,
        note: PathNote,
    },
    Answered(WirelessPath),
    Granted(WirelessPath),
    GrantUnheard(WirelessPath),
    BackgroundStartRefused(&'a dyn StdError),
    Failed {
        path: WirelessPath,
        reason: FailureReason,
        error: &'a dyn StdError,
    },
    Ended(WirelessPath),
    Connected(WirelessPath),
    WaitEnded(WaitEnd),
}

impl WaitNote<'_> {
    pub(crate) fn write(&self) {
        if let Err(error) = write_log(Priority::Info, TAG, &self.to_string()) {
            log_warning("cannot write a note of the wait for the vehicle", &error);
        }
    }
}

impl Display for WaitNote<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sighting(signal) => write_sighting(formatter, signal),
            Self::Cable(cable) => write!(formatter, "the USB cable is now {cable:?}"),
            Self::NetworkUnreadable => {
                formatter.write_str("the remembered vehicle network is unreadable and forgotten")
            }
            Self::Held { path, hold } => write!(formatter, "path {path:?} is held: {hold:?}"),
            Self::Remembered { event, trip } => {
                write!(
                    formatter,
                    "the trip remembered {event:?} and is now {trip:?}"
                )
            }
            Self::Started(path) => write!(formatter, "path {path:?} started"),
            Self::Stopped(path) => write!(formatter, "path {path:?} is told to stop"),
            Self::Stage { path, stage } => {
                write!(formatter, "path {path:?} reached stage {stage:?}")
            }
            Self::Progress { path, note } => write_progress(formatter, *path, *note),
            Self::Answered(path) => write!(formatter, "path {path:?} got the first answer"),
            Self::Granted(path) => write!(formatter, "path {path:?} owns the vehicle"),
            Self::GrantUnheard(path) => write!(
                formatter,
                "path {path:?} ended before it heard that it owns the vehicle"
            ),
            Self::BackgroundStartRefused(error) => write!(
                formatter,
                "the wait ends until the next sighting, since the service cannot start in the \
                 background: {}",
                CauseChain(*error)
            ),
            Self::Failed {
                path,
                reason,
                error,
            } => write!(
                formatter,
                "path {path:?} failed with {reason:?}: {}",
                CauseChain(*error)
            ),
            Self::Ended(path) => write!(formatter, "path {path:?} ended"),
            Self::Connected(path) => write!(formatter, "path {path:?} projects to the vehicle"),
            Self::WaitEnded(end) => write!(formatter, "the wait for the vehicle ended: {end:?}"),
        }
    }
}

fn write_sighting(formatter: &mut Formatter<'_>, signal: &VehicleSignal) -> std::fmt::Result {
    match signal {
        VehicleSignal::LinkUp(vehicle) => {
            write!(formatter, "the link to {} is up", vehicle.masked())
        }
        VehicleSignal::LinkDown(vehicle) => {
            write!(formatter, "the link to {} is down", vehicle.masked())
        }
        VehicleSignal::LinkEncrypted(vehicle) => {
            write!(formatter, "the link to {} is encrypted", vehicle.masked())
        }
        VehicleSignal::AudioProfile {
            vehicle,
            profile,
            state,
        } => write!(
            formatter,
            "the {profile:?} profile of {} is {state:?}",
            vehicle.masked()
        ),
        VehicleSignal::AudioProfilePresent { vehicle, profile } => write!(
            formatter,
            "the {profile:?} profile of {} is already connected",
            vehicle.masked()
        ),
        VehicleSignal::BondsChanged => formatter.write_str("the paired devices changed"),
        VehicleSignal::BluetoothOn => formatter.write_str("Bluetooth turned on"),
        VehicleSignal::BluetoothOff => formatter.write_str("Bluetooth turned off"),
        VehicleSignal::WifiOn => formatter.write_str("Wi-Fi turned on"),
        VehicleSignal::WifiOff => formatter.write_str("Wi-Fi turned off"),
    }
}

fn write_progress(
    formatter: &mut Formatter<'_>,
    path: WirelessPath,
    note: PathNote,
) -> std::fmt::Result {
    match note {
        PathNote::BootstrapMessage {
            id,
            details: BootstrapMessageDetails::Version { length, version },
        } => {
            write!(
                formatter,
                "path {path:?} received bootstrap message {id} ({length} bytes, version {version})"
            )
        }
        PathNote::BootstrapMessage {
            id,
            details: BootstrapMessageDetails::Length(length),
        } => {
            write!(
                formatter,
                "path {path:?} received bootstrap message {id} ({length} bytes)"
            )
        }
        PathNote::BootstrapMessage {
            id,
            details: BootstrapMessageDetails::Redacted,
        } => {
            write!(formatter, "path {path:?} received bootstrap message {id}")
        }
        PathNote::BootstrapSent { id, payload_len } => {
            write!(
                formatter,
                "path {path:?} sent bootstrap message {id} ({payload_len} bytes)"
            )
        }
        PathNote::StartResponse(status) => {
            write!(
                formatter,
                "path {path:?} received bootstrap StartResponse: {status}"
            )
        }
        PathNote::VehicleWifiStarting => {
            write!(formatter, "path {path:?}: the vehicle starts its Wi-Fi")
        }
        PathNote::NetworkRequested => {
            write!(
                formatter,
                "path {path:?} filed the request for the vehicle network"
            )
        }
        PathNote::NetworkAvailable => {
            write!(formatter, "path {path:?}: the vehicle network is available")
        }
        PathNote::TcpConnected => {
            write!(
                formatter,
                "path {path:?} connected to the projection endpoint"
            )
        }
        PathNote::FirstProjectionBytes => {
            write!(
                formatter,
                "path {path:?} received the first projection bytes"
            )
        }
    }
}
