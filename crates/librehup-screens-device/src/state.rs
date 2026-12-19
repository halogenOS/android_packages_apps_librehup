// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, Insets};
use librehup_aap_identity::CertificateFailure;
use librehup_language::Language;
use librehup_projection_api::{VehicleDisplay, VehicleScreen};
use librehup_settings_core::{
    AppAccessPolicy, ConnectionSecuritySettings, HourCycle, ManagedApp, TimeOfDay,
};
use librehup_usb_transport::UsbCable;
use librehup_wireless_transport::{FailureReason, PairedVehicle, WirelessStage};
use librehup_wireless_wait::LiveStatus;

use crate::action::DeviceAction;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ManagedAppsState {
    #[default]
    Loading,
    Loaded(Vec<ManagedApp>),
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppAccessStatus {
    #[default]
    Ready,
    LoadFailed,
    SaveFailed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SecuritySettingsStatus {
    #[default]
    Ready,
    LoadFailed,
    SaveFailed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SafeModeStatus {
    #[default]
    Off,
    ActiveSession,
    Override,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceState {
    pub connection: Connection,
    pub live_status: LiveStatus,
    pub hour_cycle: HourCycle,
    pub system_bars: Insets,
    pub ime_bottom: Dp,
    pub language: Language,
    pub app_access: AppAccessPolicy,
    pub managed_apps: ManagedAppsState,
    pub app_access_status: AppAccessStatus,
    pub security_settings: ConnectionSecuritySettings,
    pub security_settings_status: SecuritySettingsStatus,
    pub safe_mode: SafeModeStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    NotConnected(IdleSurroundings),
    UsbApproval(UsbApproval),
    UsbConfirmation {
        label: Option<String>,
    },
    NearbyDevices(NearbyDevicesAsk),
    VehicleCertificate(VehicleCertificate),
    ChoosingVehicle {
        vehicles: Vec<PairedVehicle>,
    },
    Connecting(Connecting),
    Connected {
        start: ConnectionStart,
        since: Option<TimeOfDay>,
        display: VehicleDisplay,
        screen: Option<VehicleScreen>,
    },
    Failed {
        reason: FailureReason,
        stage: Option<WirelessStage>,
        remembered_vehicle: Option<PairedVehicle>,
    },
}

impl Connection {
    #[must_use]
    pub const fn back_action(&self) -> Option<DeviceAction> {
        match self {
            Self::ChoosingVehicle { .. } | Self::VehicleCertificate(_) => {
                Some(DeviceAction::GoBack)
            }
            Self::UsbApproval(_) => Some(DeviceAction::SkipUsbApproval),
            Self::NearbyDevices(_) => Some(DeviceAction::SkipNearbyDevices),
            Self::UsbConfirmation { .. } => Some(DeviceAction::DismissUsbVehicle),
            Self::NotConnected(_)
            | Self::Connecting(_)
            | Self::Connected { .. }
            | Self::Failed { .. } => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdleSurroundings {
    pub usb: UsbCable,
    pub automatic_start: AutomaticStart,
    pub vehicle_certificate: VehicleCertificate,
    pub remembered_vehicle: Option<PairedVehicle>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutomaticStart {
    #[default]
    Available,
    NeedsNearbyDevices,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VehicleCertificate {
    Needed {
        updates_allowed: bool,
        rejected_by_vehicle: bool,
    },
    Declined {
        rejected_by_vehicle: bool,
    },
    Working,
    Ready {
        version: Option<String>,
        from_installed_app: bool,
        consent_granted: bool,
        rejected_by_vehicle: bool,
    },
    Failed {
        has_saved: bool,
        updates_allowed: bool,
        rejected_by_vehicle: bool,
        cause: CertificateFailure,
    },
}

impl Default for VehicleCertificate {
    fn default() -> Self {
        Self::Needed {
            updates_allowed: false,
            rejected_by_vehicle: false,
        }
    }
}

impl VehicleCertificate {
    pub(crate) const fn failure(&self) -> Option<CertificateFailure> {
        match self {
            Self::Failed { cause, .. } => Some(*cause),
            Self::Needed { .. } | Self::Declined { .. } | Self::Working | Self::Ready { .. } => {
                None
            }
        }
    }

    pub(crate) const fn rejected_by_vehicle(&self) -> bool {
        match self {
            Self::Needed {
                rejected_by_vehicle,
                ..
            }
            | Self::Declined {
                rejected_by_vehicle,
            }
            | Self::Ready {
                rejected_by_vehicle,
                ..
            }
            | Self::Failed {
                rejected_by_vehicle,
                ..
            } => *rejected_by_vehicle,
            Self::Working => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsbApproval {
    Explained,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NearbyDevicesAsk {
    Explained,
    RefusedOnce,
    NoLongerAsked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionStart {
    Usb,
    Wireless(PairedVehicle),
    Forwarded,
}

impl ConnectionStart {
    #[must_use]
    pub fn stages(&self) -> &'static [WirelessStage] {
        match self {
            Self::Usb | Self::Forwarded => &[WirelessStage::Projection],
            Self::Wireless(_) => &WirelessStage::ALL,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connecting {
    start: ConnectionStart,
    stage: WirelessStage,
}

impl Connecting {
    #[must_use]
    pub fn usb() -> Self {
        Self::at_projection(ConnectionStart::Usb)
    }

    #[must_use]
    pub fn forwarded() -> Self {
        Self::at_projection(ConnectionStart::Forwarded)
    }

    const fn at_projection(start: ConnectionStart) -> Self {
        Self {
            start,
            stage: WirelessStage::Projection,
        }
    }

    #[must_use]
    pub fn wireless(vehicle: PairedVehicle, stage: WirelessStage) -> Self {
        Self {
            start: ConnectionStart::Wireless(vehicle),
            stage,
        }
    }

    #[must_use]
    pub fn start(&self) -> &ConnectionStart {
        &self.start
    }

    #[must_use]
    pub fn stage(&self) -> WirelessStage {
        self.stage
    }
}
