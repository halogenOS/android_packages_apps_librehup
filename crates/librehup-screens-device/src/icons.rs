// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Icon;
use lavashell_lucide as lucide;
use librehup_settings_core::AppAccess;
use librehup_wireless_transport::WirelessStage;
use librehup_wireless_wait::IdleReason;

use crate::controls::ButtonAction;
use crate::presentation::{Blocker, Offer};
use crate::state::VehicleCertificate;

#[derive(Clone, Copy)]
pub(crate) struct Icons {
    pub wifi: &'static Icon,
    pub bluetooth: &'static Icon,
    pub bluetooth_off: &'static Icon,
    pub back: &'static Icon,
    pub forward: &'static Icon,
    pub refresh: &'static Icon,
    pub stop: &'static Icon,
    pub clock: &'static Icon,
    pub alert: &'static Icon,
    pub vehicle: &'static Icon,
    pub broken_link: &'static Icon,
    pub loader: &'static Icon,
    pub done: &'static Icon,
    pub failed: &'static Icon,
    pub wifi_details: &'static Icon,
    pub vehicle_wifi: &'static Icon,
    pub projection: &'static Icon,
    pub chevron: &'static Icon,
    pub usb: &'static Icon,
    pub forwarded: &'static Icon,
    pub settings: &'static Icon,
    pub certificate_ready: &'static Icon,
    pub download: &'static Icon,
    pub revoke_permission: &'static Icon,
    pub remove: &'static Icon,
    pub diagnostics: &'static Icon,
    pub share: &'static Icon,
    pub safe_mode: &'static Icon,
    pub require_unlock: &'static Icon,
    pub lock_all_apps: &'static Icon,
    pub smartphone: &'static Icon,
    pub info: &'static Icon,
    pub launcher_apps: &'static Icon,
    pub app_fallback: &'static Icon,
    pub search: &'static Icon,
    pub clear: &'static Icon,
    pub access_show: &'static Icon,
    pub access_lock: &'static Icon,
    pub access_hide: &'static Icon,
}

impl Icons {
    pub(crate) fn decode() -> Result<Self, lucide::Error> {
        Ok(Self {
            wifi: lucide::WIFI.icon()?,
            bluetooth: lucide::BLUETOOTH.icon()?,
            bluetooth_off: lucide::BLUETOOTH_OFF.icon()?,
            back: lucide::ARROW_LEFT.icon()?,
            forward: lucide::ARROW_RIGHT.icon()?,
            refresh: lucide::REFRESH_CW.icon()?,
            stop: lucide::CIRCLE_STOP.icon()?,
            clock: lucide::CLOCK.icon()?,
            alert: lucide::SHIELD_EXCLAMATION_POINT.icon()?,
            vehicle: lucide::CAR_FRONT.icon()?,
            broken_link: lucide::LINK_2_OFF.icon()?,
            loader: lucide::LOADER_CIRCLE.icon()?,
            done: lucide::CHECK.icon()?,
            failed: lucide::X.icon()?,
            wifi_details: lucide::KEY_ROUND.icon()?,
            vehicle_wifi: lucide::ROUTER.icon()?,
            projection: lucide::CAST.icon()?,
            chevron: lucide::CHEVRON_RIGHT.icon()?,
            usb: lucide::USB.icon()?,
            forwarded: lucide::TERMINAL.icon()?,
            settings: lucide::SETTINGS.icon()?,
            certificate_ready: lucide::SHIELD_CHECK.icon()?,
            download: lucide::DOWNLOAD.icon()?,
            revoke_permission: lucide::CLOUD_OFF.icon()?,
            remove: lucide::TRASH.icon()?,
            diagnostics: lucide::FLASK_CONICAL.icon()?,
            share: lucide::SHARE_2.icon()?,
            safe_mode: lucide::SHIELD.icon()?,
            require_unlock: lucide::LOCK_KEYHOLE.icon()?,
            lock_all_apps: lucide::SHIELD_CHECK.icon()?,
            smartphone: lucide::SMARTPHONE.icon()?,
            info: lucide::INFO.icon()?,
            launcher_apps: lucide::LAYOUT_GRID.icon()?,
            app_fallback: lucide::APP_WINDOW.icon()?,
            search: lucide::SEARCH.icon()?,
            clear: lucide::X.icon()?,
            access_show: lucide::EYE.icon()?,
            access_lock: lucide::LOCK.icon()?,
            access_hide: lucide::EYE_OFF.icon()?,
        })
    }

    pub(crate) const fn app_access(&self, access: AppAccess) -> &'static Icon {
        match access {
            AppAccess::Shown => self.access_show,
            AppAccess::Locked => self.access_lock,
            AppAccess::Hidden => self.access_hide,
        }
    }

    pub(crate) const fn button(&self, action: ButtonAction) -> &'static Icon {
        match action {
            ButtonAction::Offer(offer) => match offer {
                Offer::ConnectWirelessly => self.wifi,
                Offer::OpenBluetoothSettings => self.bluetooth,
                Offer::OpenAppSettings | Offer::OpenVpnSettings => self.settings,
                Offer::GoBack
                | Offer::SkipUsbApproval
                | Offer::SkipNearbyDevices
                | Offer::DismissUsbVehicle => self.back,
                Offer::ConnectOverUsb | Offer::ConfirmUsbVehicle => self.usb,
                Offer::ContinueUsbApproval | Offer::AskForNearbyDevices => self.forward,
                Offer::AllowVehicleCertificate
                | Offer::AllowVehicleCertificateUpdates
                | Offer::DownloadVehicleCertificate
                | Offer::RetryVehicleCertificate => self.download,
                Offer::DeclineVehicleCertificate => self.failed,
                Offer::CheckVehicleCertificateUpdate => self.refresh,
                Offer::RevokeVehicleCertificateConsent => self.revoke_permission,
                Offer::RemoveVehicleCertificate => self.remove,
            },
            ButtonAction::StopConnection | ButtonAction::ExitSafeMode => self.stop,
            ButtonAction::RefreshVehicles => self.refresh,
            ButtonAction::ShareLogs => self.share,
            ButtonAction::ConnectInSafeMode => self.safe_mode,
        }
    }

    pub(crate) fn stage(&self, stage: WirelessStage) -> &'static Icon {
        match stage {
            WirelessStage::Bluetooth => self.bluetooth,
            WirelessStage::WifiDetails => self.wifi_details,
            WirelessStage::VehicleWifiStart => self.vehicle_wifi,
            WirelessStage::WifiJoin => self.wifi,
            WirelessStage::Projection => self.projection,
        }
    }

    pub(crate) fn blocker(&self, blocker: Blocker) -> &'static Icon {
        match blocker {
            Blocker::BluetoothOff | Blocker::BluetoothUnavailable => self.bluetooth_off,
            Blocker::PermissionMissing => self.alert,
        }
    }

    pub(crate) const fn vehicle_certificate(
        &self,
        certificate: &VehicleCertificate,
    ) -> &'static Icon {
        match certificate {
            VehicleCertificate::Ready { .. } => self.certificate_ready,
            VehicleCertificate::Working => self.loader,
            VehicleCertificate::Needed { .. }
            | VehicleCertificate::Declined { .. }
            | VehicleCertificate::Failed { .. } => self.alert,
        }
    }

    pub(crate) fn live_status(&self, reason: IdleReason) -> &'static Icon {
        match reason {
            IdleReason::BluetoothOff => self.bluetooth_off,
            IdleReason::WifiOff
            | IdleReason::VehicleRefusingStart { .. }
            | IdleReason::NeedsUserAction(_) => self.alert,
            IdleReason::UsbReady(_) => self.usb,
            IdleReason::StoppedByUser { .. } | IdleReason::EndedOnVehicle => self.stop,
            IdleReason::WaitingForVehicle { .. } => self.bluetooth,
            IdleReason::Held(_) => self.clock,
            IdleReason::Connecting(stage) => self.stage(stage),
            IdleReason::Projecting => self.done,
            IdleReason::NoRememberedVehicle | IdleReason::VehicleOutOfRange { .. } => self.vehicle,
        }
    }
}
