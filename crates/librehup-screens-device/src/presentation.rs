// SPDX-License-Identifier: GPL-3.0-only
use std::cmp::Reverse;

use librehup_aap_identity::CertificateFailure;
use librehup_projection_api::{VehicleDisplay, VehicleScreen};
use librehup_settings_core::TimeOfDay;
use librehup_usb_transport::{UsbCable, VehicleApproval};
use librehup_wireless_transport::{FailureReason, PairedVehicle, WirelessStage};
use librehup_wireless_wait::LiveStatus;

use crate::action::DeviceAction;
use crate::controls::Emphasis;
use crate::state::{
    AutomaticStart, Connection, ConnectionStart, IdleSurroundings, NearbyDevicesAsk, UsbApproval,
    VehicleCertificate,
};

#[derive(Debug, PartialEq)]
pub(crate) struct Presentation<'a> {
    pub status: Status,
    pub refresh: Option<Refresh>,
    pub overview: Option<Overview>,
    pub rows: Vec<Row<'a>>,
    pub actions: Actions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    AppName,
    Step { number: usize, count: usize },
    Since(TimeOfDay),
    NotConnected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Refresh;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Overview {
    VehicleNotReached,
    NoVehiclePaired,
    BrokenLink,
    Stages {
        stages: &'static [WirelessStage],
        current: WirelessStage,
        progress: StageProgress,
    },
    VehicleReached {
        stages: &'static [WirelessStage],
        display: VehicleDisplay,
        screen: Option<VehicleScreen>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageProgress {
    Waiting,
    Running,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row<'a> {
    LiveStatus(&'a LiveStatus),
    Vehicle(&'a PairedVehicle, VehicleRow),
    Usb,
    UsbVehicle(VehicleApproval),
    UsbVehicleLabel(&'a str),
    AutomaticStartBlocked,
    NearbyDevices(NearbyRow),
    VehicleCertificate(&'a VehicleCertificate),
    VehicleCertificateFailed(CertificateFailure),
    VehicleCertificateRejected,
    Forwarded,
    Blocked(Blocker),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VehicleRow {
    Choosable,
    Changeable,
    Shown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NearbyRow {
    Asked,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Blocker {
    BluetoothOff,
    BluetoothUnavailable,
    PermissionMissing,
}

impl Blocker {
    const fn of(reason: FailureReason) -> Option<Self> {
        match reason {
            FailureReason::BluetoothOff => Some(Self::BluetoothOff),
            FailureReason::BluetoothUnavailable => Some(Self::BluetoothUnavailable),
            FailureReason::PermissionMissing => Some(Self::PermissionMissing),
            FailureReason::WifiNotJoined
            | FailureReason::VehicleWifiNotStarted
            | FailureReason::VehicleWifiDisabled
            | FailureReason::ProjectionAlreadyStarted
            | FailureReason::SetupUnsupported
            | FailureReason::ConnectionFailed
            | FailureReason::VpnCoversVehicle
            | FailureReason::VpnRequired
            | FailureReason::VehicleNotPaired
            | FailureReason::CheckDevice => None,
        }
    }
}

const fn remedy(reason: FailureReason) -> Option<Offer> {
    match reason {
        FailureReason::BluetoothOff
        | FailureReason::BluetoothUnavailable
        | FailureReason::VehicleNotPaired => Some(Offer::OpenBluetoothSettings),
        FailureReason::PermissionMissing => Some(Offer::OpenAppSettings),
        FailureReason::VpnCoversVehicle | FailureReason::VpnRequired => {
            Some(Offer::OpenVpnSettings)
        }
        FailureReason::WifiNotJoined
        | FailureReason::VehicleWifiNotStarted
        | FailureReason::VehicleWifiDisabled
        | FailureReason::ProjectionAlreadyStarted
        | FailureReason::SetupUnsupported
        | FailureReason::ConnectionFailed
        | FailureReason::CheckDevice => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Actions {
    MainAndSecond {
        main: Offer,
        second: Option<Offer>,
    },
    BackAndBluetoothSettings {
        settings: Emphasis,
    },
    BackAndMain {
        main: Offer,
        middle: Option<Offer>,
        beside_back: Offer,
    },
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Offer {
    ConnectWirelessly,
    OpenBluetoothSettings,
    OpenAppSettings,
    ConnectOverUsb,
    ConfirmUsbVehicle,
    DismissUsbVehicle,
    ContinueUsbApproval,
    SkipUsbApproval,
    AskForNearbyDevices,
    SkipNearbyDevices,
    OpenVpnSettings,
    GoBack,
    AllowVehicleCertificate,
    AllowVehicleCertificateUpdates,
    DownloadVehicleCertificate,
    DeclineVehicleCertificate,
    CheckVehicleCertificateUpdate,
    RevokeVehicleCertificateConsent,
    RemoveVehicleCertificate,
    RetryVehicleCertificate,
}

impl Offer {
    pub(crate) const fn action(self) -> DeviceAction {
        match self {
            Self::ConnectWirelessly => DeviceAction::ConnectWirelessly,
            Self::OpenBluetoothSettings => DeviceAction::OpenBluetoothSettings,
            Self::OpenAppSettings => DeviceAction::OpenAppSettings,
            Self::ConnectOverUsb => DeviceAction::ConnectOverUsb,
            Self::ConfirmUsbVehicle => DeviceAction::ConfirmUsbVehicle,
            Self::DismissUsbVehicle => DeviceAction::DismissUsbVehicle,
            Self::ContinueUsbApproval => DeviceAction::ContinueUsbApproval,
            Self::SkipUsbApproval => DeviceAction::SkipUsbApproval,
            Self::AskForNearbyDevices => DeviceAction::AskForNearbyDevices,
            Self::SkipNearbyDevices => DeviceAction::SkipNearbyDevices,
            Self::OpenVpnSettings => DeviceAction::OpenVpnSettings,
            Self::GoBack => DeviceAction::GoBack,
            Self::AllowVehicleCertificate => DeviceAction::AllowVehicleCertificate,
            Self::AllowVehicleCertificateUpdates => DeviceAction::AllowVehicleCertificateUpdates,
            Self::DownloadVehicleCertificate => DeviceAction::DownloadVehicleCertificate,
            Self::DeclineVehicleCertificate => DeviceAction::DeclineVehicleCertificate,
            Self::CheckVehicleCertificateUpdate => DeviceAction::CheckVehicleCertificateUpdate,
            Self::RevokeVehicleCertificateConsent => DeviceAction::RevokeVehicleCertificateConsent,
            Self::RemoveVehicleCertificate => DeviceAction::RemoveVehicleCertificate,
            Self::RetryVehicleCertificate => DeviceAction::RetryVehicleCertificate,
        }
    }
}

impl<'a> Presentation<'a> {
    pub(crate) fn of(connection: &'a Connection, live_status: &'a LiveStatus) -> Self {
        match connection {
            Connection::NotConnected(surroundings) => {
                Self::not_connected(surroundings, live_status)
            }
            Connection::UsbApproval(approval) => Self {
                status: Status::NotConnected,
                refresh: None,
                overview: Some(Overview::VehicleNotReached),
                rows: Vec::new(),
                actions: match approval {
                    UsbApproval::Explained => Actions::MainAndSecond {
                        main: Offer::ContinueUsbApproval,
                        second: Some(Offer::SkipUsbApproval),
                    },
                    UsbApproval::Refused => Actions::MainAndSecond {
                        main: Offer::ConnectOverUsb,
                        second: Some(Offer::ConnectWirelessly),
                    },
                },
            },
            Connection::UsbConfirmation { label } => Self {
                status: Status::NotConnected,
                refresh: None,
                overview: Some(Overview::VehicleNotReached),
                rows: label
                    .as_deref()
                    .map(Row::UsbVehicleLabel)
                    .into_iter()
                    .collect(),
                actions: Actions::MainAndSecond {
                    main: Offer::ConfirmUsbVehicle,
                    second: Some(Offer::DismissUsbVehicle),
                },
            },
            Connection::NearbyDevices(ask) => Self::nearby_devices(*ask),
            Connection::VehicleCertificate(certificate) => Self::vehicle_certificate(certificate),
            Connection::ChoosingVehicle { vehicles } => Self {
                status: Status::AppName,
                refresh: Some(Refresh),
                overview: Some(if vehicles.is_empty() {
                    Overview::NoVehiclePaired
                } else {
                    Overview::VehicleNotReached
                }),
                rows: vehicles
                    .iter()
                    .map(|vehicle| Row::Vehicle(vehicle, VehicleRow::Choosable))
                    .collect(),
                actions: Actions::BackAndBluetoothSettings {
                    settings: if vehicles.is_empty() {
                        Emphasis::Filled
                    } else {
                        Emphasis::Tonal
                    },
                },
            },
            Connection::Connecting(connecting) => {
                let (start, stage) = (connecting.start(), connecting.stage());
                let mut rows = vec![start_row(start)];
                if matches!(start, ConnectionStart::Wireless(_))
                    && let Some(row) = live_status_row(live_status)
                {
                    rows.push(row);
                }
                Self {
                    status: step(start.stages(), stage),
                    refresh: None,
                    overview: Some(Overview::Stages {
                        stages: start.stages(),
                        current: stage,
                        progress: StageProgress::Running,
                    }),
                    rows,
                    actions: Actions::Stop,
                }
            }
            Connection::Connected {
                start,
                since,
                display,
                screen,
            } => Self {
                status: since.map_or(Status::AppName, Status::Since),
                refresh: None,
                overview: Some(Overview::VehicleReached {
                    stages: start.stages(),
                    display: *display,
                    screen: *screen,
                }),
                rows: vec![start_row(start)],
                actions: Actions::Stop,
            },
            Connection::Failed {
                reason,
                stage,
                remembered_vehicle,
            } => Self::failed(*reason, *stage, remembered_vehicle.as_ref(), live_status),
        }
    }

    fn not_connected(surroundings: &'a IdleSurroundings, live_status: &'a LiveStatus) -> Self {
        let automatic_start = match surroundings.automatic_start {
            AutomaticStart::Available => None,
            AutomaticStart::NeedsNearbyDevices => Some(Row::AutomaticStartBlocked),
        };
        let usb_vehicle = match surroundings.usb {
            UsbCable::Vehicle(approval) => Some(approval),
            UsbCable::Detached | UsbCable::HostOnly => None,
        };
        let remembered_row = surroundings
            .remembered_vehicle
            .as_ref()
            .map(|vehicle| Row::Vehicle(vehicle, VehicleRow::Changeable));
        Self {
            status: Status::AppName,
            refresh: None,
            overview: Some(Overview::VehicleNotReached),
            rows: automatic_start
                .into_iter()
                .chain(usb_vehicle.map(Row::UsbVehicle))
                .chain(live_status_row(live_status))
                .chain(remembered_row)
                .chain([Row::VehicleCertificate(&surroundings.vehicle_certificate)])
                .collect(),
            actions: match usb_vehicle {
                Some(_) => Actions::MainAndSecond {
                    main: Offer::ConnectOverUsb,
                    second: Some(Offer::ConnectWirelessly),
                },
                None => Actions::MainAndSecond {
                    main: Offer::ConnectWirelessly,
                    second: None,
                },
            },
        }
    }

    fn nearby_devices(ask: NearbyDevicesAsk) -> Self {
        let (row, main) = match ask {
            NearbyDevicesAsk::Explained => (NearbyRow::Asked, Offer::AskForNearbyDevices),
            NearbyDevicesAsk::RefusedOnce => (NearbyRow::Refused, Offer::AskForNearbyDevices),
            NearbyDevicesAsk::NoLongerAsked => (NearbyRow::Refused, Offer::OpenAppSettings),
        };
        Self {
            status: Status::AppName,
            refresh: None,
            overview: Some(Overview::VehicleNotReached),
            rows: vec![Row::NearbyDevices(row)],
            actions: Actions::MainAndSecond {
                main,
                second: Some(Offer::SkipNearbyDevices),
            },
        }
    }

    fn vehicle_certificate(certificate: &VehicleCertificate) -> Self {
        let actions = match certificate {
            VehicleCertificate::Needed {
                updates_allowed: false,
                ..
            } => Actions::BackAndMain {
                main: Offer::AllowVehicleCertificate,
                middle: None,
                beside_back: Offer::DeclineVehicleCertificate,
            },
            VehicleCertificate::Needed {
                updates_allowed: true,
                ..
            } => Actions::BackAndMain {
                main: Offer::DownloadVehicleCertificate,
                middle: None,
                beside_back: Offer::RevokeVehicleCertificateConsent,
            },
            VehicleCertificate::Declined { .. }
            | VehicleCertificate::Failed {
                has_saved: false,
                updates_allowed: false,
                ..
            } => Actions::MainAndSecond {
                main: Offer::AllowVehicleCertificate,
                second: Some(Offer::GoBack),
            },
            VehicleCertificate::Working => Actions::MainAndSecond {
                main: Offer::GoBack,
                second: None,
            },
            VehicleCertificate::Ready {
                consent_granted: true,
                ..
            } => Actions::BackAndMain {
                main: Offer::CheckVehicleCertificateUpdate,
                middle: Some(Offer::RevokeVehicleCertificateConsent),
                beside_back: Offer::RemoveVehicleCertificate,
            },
            VehicleCertificate::Ready {
                consent_granted: false,
                ..
            }
            | VehicleCertificate::Failed {
                has_saved: true,
                updates_allowed: false,
                ..
            } => Actions::BackAndMain {
                main: Offer::AllowVehicleCertificateUpdates,
                middle: None,
                beside_back: Offer::RemoveVehicleCertificate,
            },
            VehicleCertificate::Failed {
                has_saved: true,
                updates_allowed: true,
                ..
            } => Actions::BackAndMain {
                main: Offer::RetryVehicleCertificate,
                middle: Some(Offer::RevokeVehicleCertificateConsent),
                beside_back: Offer::RemoveVehicleCertificate,
            },
            VehicleCertificate::Failed {
                has_saved: false,
                updates_allowed: true,
                ..
            } => Actions::BackAndMain {
                main: Offer::RetryVehicleCertificate,
                middle: None,
                beside_back: Offer::RevokeVehicleCertificateConsent,
            },
        };
        Self {
            status: Status::AppName,
            refresh: None,
            overview: None,
            rows: (certificate
                .failure()
                .map(Row::VehicleCertificateFailed)
                .into_iter())
            .chain(
                certificate
                    .rejected_by_vehicle()
                    .then_some(Row::VehicleCertificateRejected),
            )
            .collect(),
            actions,
        }
    }

    fn failed(
        reason: FailureReason,
        stage: Option<WirelessStage>,
        remembered_vehicle: Option<&'a PairedVehicle>,
        live_status: &'a LiveStatus,
    ) -> Self {
        let blocker = Blocker::of(reason);
        let (main, second) = match remedy(reason) {
            Some(remedy) => (remedy, Offer::ConnectWirelessly),
            None => (Offer::ConnectWirelessly, Offer::OpenBluetoothSettings),
        };
        let vehicle_row =
            remembered_vehicle.map(|vehicle| Row::Vehicle(vehicle, VehicleRow::Changeable));
        let status_row = live_status_row(live_status);
        Self {
            status: Status::NotConnected,
            refresh: None,
            overview: Some(
                stage.map_or(Overview::BrokenLink, |current| Overview::Stages {
                    stages: &WirelessStage::ALL,
                    current,
                    progress: StageProgress::Failed,
                }),
            ),
            rows: blocker
                .map(Row::Blocked)
                .into_iter()
                .chain(status_row)
                .chain(vehicle_row)
                .collect(),
            actions: Actions::MainAndSecond {
                main,
                second: Some(second),
            },
        }
    }
}

fn live_status_row(live_status: &LiveStatus) -> Option<Row<'_>> {
    (*live_status != LiveStatus::INITIAL).then_some(Row::LiveStatus(live_status))
}

fn start_row(start: &ConnectionStart) -> Row<'_> {
    match start {
        ConnectionStart::Usb => Row::Usb,
        ConnectionStart::Forwarded => Row::Forwarded,
        ConnectionStart::Wireless(vehicle) => Row::Vehicle(vehicle, VehicleRow::Shown),
    }
}

fn step(stages: &[WirelessStage], stage: WirelessStage) -> Status {
    Status::Step {
        number: stages
            .iter()
            .filter(|other| other.step() <= stage.step())
            .count(),
        count: stages.len(),
    }
}

pub(crate) fn stage_rows(
    stages: &[WirelessStage],
    current: WirelessStage,
    progress: StageProgress,
) -> (Vec<WirelessStage>, Vec<(WirelessStage, StageProgress)>) {
    let mut stages = stages.to_vec();
    stages.sort_by_key(|stage| Reverse(stage.step()));
    let (waiting, reached): (Vec<_>, Vec<_>) = stages
        .into_iter()
        .partition(|stage| stage.step() > current.step());
    let reached = reached
        .into_iter()
        .map(|stage| {
            let shown = if stage == current {
                progress
            } else {
                StageProgress::Done
            };
            (stage, shown)
        })
        .collect();
    (waiting, reached)
}
