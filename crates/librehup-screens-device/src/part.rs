// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{AppAccess, AppAccessKey};
use librehup_wireless_transport::WirelessStage;

use crate::action::DeviceAction;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Panel,
    Overview,
    LiveStatus,
    AboutLink,
    AboutDialog,
    AboutClose,
    DiagnosticsOpen,
    DiagnosticsDialog,
    DiagnosticsClose,
    SettingsOpen,
    SettingsBack,
    SettingsPhoneOnlyBadge,
    SettingsRequireUnlock,
    SettingsRelockWhenSetDown,
    SettingsLockAllApps,
    SettingsAppAccess,
    SettingsSecurityNotice,
    SettingsLockAllBanner,
    LauncherAppsSearch,
    LauncherAppsSearchClear,
    AppAccessRow(AppAccessKey),
    AppAccessCycle(AppAccessKey),
    AppAccessTooltip(AppAccessKey),
    ActionBar,
    VehicleScreen,
    Stage(WirelessStage),
    Control(DeviceAction),
    ButtonLabel(DeviceAction),
}

impl Part {
    pub(crate) fn tag(&self) -> String {
        match self {
            Self::Panel => "panel".to_owned(),
            Self::Overview => "overview".to_owned(),
            Self::LiveStatus => "live-status".to_owned(),
            Self::AboutLink => "about-link".to_owned(),
            Self::AboutDialog => "about-dialog".to_owned(),
            Self::AboutClose => "about-close".to_owned(),
            Self::DiagnosticsOpen => "diagnostics-open".to_owned(),
            Self::DiagnosticsDialog => "diagnostics-dialog".to_owned(),
            Self::DiagnosticsClose => "diagnostics-close".to_owned(),
            Self::SettingsOpen => "settings-open".to_owned(),
            Self::SettingsBack => "settings-back".to_owned(),
            Self::SettingsPhoneOnlyBadge => "settings-phone-only-badge".to_owned(),
            Self::SettingsRequireUnlock => "settings-require-unlock".to_owned(),
            Self::SettingsRelockWhenSetDown => "settings-relock-when-set-down".to_owned(),
            Self::SettingsLockAllApps => "settings-lock-all-apps".to_owned(),
            Self::SettingsAppAccess => "settings-app-access".to_owned(),
            Self::SettingsSecurityNotice => "settings-security-notice".to_owned(),
            Self::SettingsLockAllBanner => "settings-lock-all-banner".to_owned(),
            Self::LauncherAppsSearch => "launcher-apps-search".to_owned(),
            Self::LauncherAppsSearchClear => "launcher-apps-search-clear".to_owned(),
            Self::AppAccessRow(key) => format!("app-access-row-{key}"),
            Self::AppAccessCycle(key) => format!("app-access-cycle-{key}"),
            Self::AppAccessTooltip(key) => format!("app-access-tooltip-{key}"),
            Self::ActionBar => "action-bar".to_owned(),
            Self::VehicleScreen => "vehicle-screen".to_owned(),
            Self::Stage(stage) => stage_tag(*stage).to_owned(),
            Self::Control(action) => control_tag(action),
            Self::ButtonLabel(action) => ["label-", &control_tag(action)].concat(),
        }
    }
}

const fn stage_tag(stage: WirelessStage) -> &'static str {
    match stage {
        WirelessStage::Bluetooth => "stage-bluetooth",
        WirelessStage::WifiDetails => "stage-wifi-details",
        WirelessStage::VehicleWifiStart => "stage-vehicle-wifi-start",
        WirelessStage::WifiJoin => "stage-wifi-join",
        WirelessStage::Projection => "stage-projection",
    }
}

fn control_tag(action: &DeviceAction) -> String {
    match action {
        DeviceAction::ConnectWirelessly => "connect-wirelessly".to_owned(),
        DeviceAction::ChooseAnotherVehicle => "choose-another-vehicle".to_owned(),
        DeviceAction::ChooseVehicle(address) => ["choose-vehicle-", address.as_str()].concat(),
        DeviceAction::RefreshVehicles => "refresh-vehicles".to_owned(),
        DeviceAction::OpenBluetoothSettings => "open-bluetooth-settings".to_owned(),
        DeviceAction::OpenAppSettings => "open-app-settings".to_owned(),
        DeviceAction::GoBack => "go-back".to_owned(),
        DeviceAction::StopConnection => "stop-connection".to_owned(),
        DeviceAction::ConnectOverUsb => "connect-over-usb".to_owned(),
        DeviceAction::ConfirmUsbVehicle => "confirm-usb-vehicle".to_owned(),
        DeviceAction::DismissUsbVehicle => "dismiss-usb-vehicle".to_owned(),
        DeviceAction::ContinueUsbApproval => "continue-usb-approval".to_owned(),
        DeviceAction::SkipUsbApproval => "skip-usb-approval".to_owned(),
        DeviceAction::AskForNearbyDevices => "ask-for-nearby-devices".to_owned(),
        DeviceAction::SkipNearbyDevices => "skip-nearby-devices".to_owned(),
        DeviceAction::OpenVpnSettings => "open-vpn-settings".to_owned(),
        DeviceAction::OpenVehicleCertificate => "open-vehicle-certificate".to_owned(),
        DeviceAction::AllowVehicleCertificate => "allow-vehicle-certificate".to_owned(),
        DeviceAction::AllowVehicleCertificateUpdates => {
            "allow-vehicle-certificate-updates".to_owned()
        }
        DeviceAction::DownloadVehicleCertificate => "download-vehicle-certificate".to_owned(),
        DeviceAction::DeclineVehicleCertificate => "decline-vehicle-certificate".to_owned(),
        DeviceAction::CheckVehicleCertificateUpdate => {
            "check-vehicle-certificate-update".to_owned()
        }
        DeviceAction::RevokeVehicleCertificateConsent => {
            "revoke-vehicle-certificate-consent".to_owned()
        }
        DeviceAction::RemoveVehicleCertificate => "remove-vehicle-certificate".to_owned(),
        DeviceAction::RetryVehicleCertificate => "retry-vehicle-certificate".to_owned(),
        DeviceAction::ShareLogs => "share-logs".to_owned(),
        DeviceAction::ConnectInSafeMode => "connect-safe-mode".to_owned(),
        DeviceAction::ExitSafeMode => "exit-safe-mode".to_owned(),
        DeviceAction::OpenSettings => "open-settings".to_owned(),
        DeviceAction::RefreshSecuritySettings => "refresh-security-settings".to_owned(),
        DeviceAction::SetRequireUnlock(enabled) => {
            if *enabled {
                "set-require-unlock-on".to_owned()
            } else {
                "set-require-unlock-off".to_owned()
            }
        }
        DeviceAction::SetRelockWhenSetDown(enabled) => {
            if *enabled {
                "set-relock-when-set-down-on".to_owned()
            } else {
                "set-relock-when-set-down-off".to_owned()
            }
        }
        DeviceAction::SetLockAllApps(enabled) => {
            if *enabled {
                "set-lock-all-apps-on".to_owned()
            } else {
                "set-lock-all-apps-off".to_owned()
            }
        }
        DeviceAction::RefreshManagedApps => "refresh-managed-apps".to_owned(),
        DeviceAction::SetAppAccess { key, access } => {
            format!("app-access-{key}-{}", app_access_tag(*access))
        }
    }
}

const fn app_access_tag(access: AppAccess) -> &'static str {
    match access {
        AppAccess::Shown => "show",
        AppAccess::Locked => "lock",
        AppAccess::Hidden => "hide",
    }
}
