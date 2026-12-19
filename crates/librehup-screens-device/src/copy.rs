// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;

use librehup_aap_identity::CertificateFailure;
use librehup_projection_api::{VehicleDisplay, VehicleScreen};
use librehup_settings_core::{AppAccess, AppAccessPolicy, Clock, HourCycle};
use librehup_usb_transport::{UsbCable, VehicleApproval};
use librehup_wireless_transport::{FailureReason, PairedVehicle, WirelessStage};

use crate::controls::ButtonAction;
use crate::presentation::{Blocker, Offer, Status};
use crate::state::{
    Connection, IdleSurroundings, NearbyDevicesAsk, UsbApproval, VehicleCertificate,
};
use crate::words::{
    SettingsAppAccessLockedAndHiddenValues, SinceHalfOfDayValues, StepValues,
    VehicleScreenSizeValues, Words,
};

pub(crate) fn status_label(words: &Words, status: Status, hour_cycle: HourCycle) -> String {
    match status {
        Status::AppName => words.app_name.to_owned(),
        Status::Step { number, count } => words.step.with(StepValues {
            number: &number,
            count: &count,
        }),
        Status::Since(time) => {
            let clock = Clock { time, hour_cycle };
            match clock.half_of_day() {
                Some(half) => words.since_half_of_day.with(SinceHalfOfDayValues {
                    time: &clock,
                    half: &half,
                }),
                None => words.since.with(clock),
            }
        }
        Status::NotConnected => words.not_connected.to_owned(),
    }
}

pub(crate) const fn title(words: &Words, connection: &Connection) -> &'static str {
    match connection {
        Connection::NotConnected(_) => words.not_connected,
        Connection::UsbApproval(_) => words.usb_approval_title,
        Connection::UsbConfirmation { .. } => words.usb_confirm_title,
        Connection::NearbyDevices(_) => words.permissions_needed_title,
        Connection::VehicleCertificate(certificate) => match certificate {
            VehicleCertificate::Needed {
                updates_allowed: false,
                ..
            } => words.vehicle_cert_consent_title,
            VehicleCertificate::Needed {
                updates_allowed: true,
                ..
            } => words.vehicle_cert_needed_title,
            VehicleCertificate::Declined { .. } => words.vehicle_cert_declined_title,
            VehicleCertificate::Working => words.vehicle_cert_working_title,
            VehicleCertificate::Ready { .. } => words.vehicle_cert_ready_title,
            VehicleCertificate::Failed { .. } => words.vehicle_cert_failed_title,
        },
        Connection::ChoosingVehicle { .. } => words.choose_vehicle_title,
        Connection::Connecting(_) => words.connecting_title,
        Connection::Connected { .. } => words.connected_title,
        Connection::Failed { reason, .. } => match reason {
            FailureReason::BluetoothOff | FailureReason::BluetoothUnavailable => {
                words.bluetooth_needed_title
            }
            FailureReason::PermissionMissing => words.permissions_needed_title,
            FailureReason::WifiNotJoined => words.wifi_not_joined_title,
            FailureReason::VehicleWifiNotStarted => words.vehicle_wifi_not_started_title,
            FailureReason::VehicleWifiDisabled => words.vehicle_wifi_disabled_title,
            FailureReason::ProjectionAlreadyStarted => words.projection_already_started_title,
            FailureReason::SetupUnsupported => words.setup_unsupported_title,
            FailureReason::ConnectionFailed => words.connection_failed_title,
            FailureReason::VpnCoversVehicle | FailureReason::VpnRequired => words.vpn_blocks_title,
            FailureReason::VehicleNotPaired => words.vehicle_not_paired_title,
            FailureReason::CheckDevice => words.check_device_title,
        },
    }
}

pub(crate) fn message(words: &Words, connection: &Connection) -> &'static str {
    match connection {
        Connection::NotConnected(IdleSurroundings {
            usb: UsbCable::HostOnly,
            ..
        }) => words.waiting_for_usb_vehicle,
        Connection::NotConnected(_) => words.plug_in_or_connect_wirelessly,
        Connection::UsbApproval(UsbApproval::Explained) => words.usb_approval_explain_body,
        Connection::UsbApproval(UsbApproval::Refused) => words.usb_approval_refused_body,
        Connection::UsbConfirmation { .. } => words.usb_confirm_body,
        Connection::NearbyDevices(NearbyDevicesAsk::Explained) => words.nearby_explain_body,
        Connection::NearbyDevices(NearbyDevicesAsk::RefusedOnce) => words.nearby_refused_once_body,
        Connection::NearbyDevices(NearbyDevicesAsk::NoLongerAsked) => {
            words.nearby_permanently_denied_body
        }
        Connection::VehicleCertificate(certificate) => match certificate {
            VehicleCertificate::Needed {
                updates_allowed: false,
                ..
            } => words.vehicle_cert_consent_body,
            VehicleCertificate::Needed {
                updates_allowed: true,
                ..
            } => words.vehicle_cert_needed_body,
            VehicleCertificate::Declined { .. } => words.vehicle_cert_declined_body,
            VehicleCertificate::Working => words.vehicle_cert_working_body,
            VehicleCertificate::Ready {
                consent_granted: true,
                ..
            } => words.vehicle_cert_ready_body,
            VehicleCertificate::Ready {
                from_installed_app: true,
                consent_granted: false,
                ..
            } => words.vehicle_cert_ready_local_body,
            VehicleCertificate::Ready {
                from_installed_app: false,
                consent_granted: false,
                ..
            } => words.vehicle_cert_ready_offline_body,
            VehicleCertificate::Failed {
                has_saved: true, ..
            } => words.vehicle_cert_failed_body,
            VehicleCertificate::Failed {
                has_saved: false, ..
            } => words.vehicle_cert_failed_no_saved_body,
        },
        Connection::ChoosingVehicle { .. } => words.choose_vehicle_body,
        Connection::Connecting(connecting) => match connecting.stage() {
            WirelessStage::Bluetooth => words.reaching_vehicle_over_bluetooth,
            WirelessStage::WifiDetails => words.receiving_wifi_details,
            WirelessStage::VehicleWifiStart => words.waiting_for_vehicle_wifi,
            WirelessStage::WifiJoin => words.joining_vehicle_wifi,
            WirelessStage::Projection => words.opening_connection,
        },
        Connection::Connected { display, .. } => match display {
            VehicleDisplay::Device => words.vehicle_shows_device,
            VehicleDisplay::OwnScreen => words.vehicle_shows_own_screen,
        },
        Connection::Failed { reason, .. } => match reason {
            FailureReason::BluetoothOff => words.bluetooth_off_body,
            FailureReason::BluetoothUnavailable => words.bluetooth_unavailable_body,
            FailureReason::PermissionMissing => words.permission_missing_body,
            FailureReason::WifiNotJoined => words.wifi_not_joined_body,
            FailureReason::VehicleWifiNotStarted => words.vehicle_wifi_not_started_body,
            FailureReason::VehicleWifiDisabled => words.vehicle_wifi_disabled_body,
            FailureReason::ProjectionAlreadyStarted => words.projection_already_started_body,
            FailureReason::SetupUnsupported => words.setup_unsupported_body,
            FailureReason::ConnectionFailed => words.connection_failed_body,
            FailureReason::VpnCoversVehicle => words.vpn_covers_vehicle_body,
            FailureReason::VpnRequired => words.vpn_required_body,
            FailureReason::VehicleNotPaired => words.vehicle_not_paired_body,
            FailureReason::CheckDevice => words.check_device_body,
        },
    }
}

pub(crate) const fn usb_vehicle_state(words: &Words, approval: VehicleApproval) -> &'static str {
    match approval {
        VehicleApproval::Granted => words.usb_vehicle_ready,
        VehicleApproval::Needed | VehicleApproval::Refused => words.usb_vehicle_needs_approval,
    }
}

pub(crate) fn vehicle_screen_size(words: &Words, screen: VehicleScreen) -> String {
    words.vehicle_screen_size.with(VehicleScreenSizeValues {
        width: &screen.width,
        height: &screen.height,
    })
}

pub(crate) const fn stage_label(words: &Words, stage: WirelessStage) -> &'static str {
    match stage {
        WirelessStage::Bluetooth => words.stage_bluetooth,
        WirelessStage::WifiDetails => words.stage_wifi_details,
        WirelessStage::VehicleWifiStart => words.stage_vehicle_wifi,
        WirelessStage::WifiJoin => words.stage_wifi_connection,
        WirelessStage::Projection => words.stage_projection,
    }
}

pub(crate) const fn blocker_title(words: &Words, blocker: Blocker) -> &'static str {
    match blocker {
        Blocker::BluetoothOff => words.bluetooth_off_blocker,
        Blocker::BluetoothUnavailable => words.bluetooth_unavailable_blocker,
        Blocker::PermissionMissing => words.nearby_devices_blocker,
    }
}

pub(crate) fn certificate_failure_texts(
    words: &Words,
    cause: CertificateFailure,
) -> (Cow<'static, str>, &'static str) {
    match cause {
        CertificateFailure::NetworkUnreachable => (
            words.vehicle_cert_failure_unreachable.into(),
            words.vehicle_cert_next_unreachable,
        ),
        CertificateFailure::HttpStatus(status) => (
            words.vehicle_cert_failure_http_status.with(status).into(),
            words.vehicle_cert_next_http_status,
        ),
        CertificateFailure::MetadataUnverified => (
            words.vehicle_cert_failure_metadata.into(),
            words.vehicle_cert_next_metadata,
        ),
        CertificateFailure::DownloadUnverified => (
            words.vehicle_cert_failure_download.into(),
            words.vehicle_cert_next_download,
        ),
        CertificateFailure::SignerMismatch => (
            words.vehicle_cert_failure_signer.into(),
            words.vehicle_cert_next_signer,
        ),
        CertificateFailure::ExtractionUnsupported => (
            words.vehicle_cert_failure_extraction.into(),
            words.vehicle_cert_next_extraction,
        ),
        CertificateFailure::LocalStorage => (
            words.vehicle_cert_failure_storage.into(),
            words.vehicle_cert_next_storage,
        ),
        CertificateFailure::Internal => (
            words.vehicle_cert_failure_internal.into(),
            words.vehicle_cert_next_internal,
        ),
    }
}

pub(crate) fn vehicle_certificate_row_texts(
    words: &Words,
    certificate: &VehicleCertificate,
) -> (&'static str, Cow<'static, str>) {
    match certificate {
        VehicleCertificate::Needed { .. } => (
            words.vehicle_cert_row_needed_title,
            words.vehicle_cert_row_needed_subtitle.into(),
        ),
        VehicleCertificate::Declined { .. } => (
            words.vehicle_cert_row_declined_title,
            words.vehicle_cert_row_declined_subtitle.into(),
        ),
        VehicleCertificate::Working => (
            words.vehicle_cert_row_working_title,
            words.vehicle_cert_row_working_subtitle.into(),
        ),
        VehicleCertificate::Ready {
            version,
            from_installed_app,
            ..
        } => {
            let subtitle = match (from_installed_app, version) {
                (true, _) => words.vehicle_cert_row_ready_local_subtitle.into(),
                (false, Some(version)) => {
                    words.vehicle_cert_row_ready_subtitle.with(version).into()
                }
                (false, None) => words.vehicle_cert_row_ready_no_version_subtitle.into(),
            };
            (words.vehicle_cert_row_ready_title, subtitle)
        }
        VehicleCertificate::Failed { .. } => (
            words.vehicle_cert_row_failed_title,
            words.vehicle_cert_row_failed_subtitle.into(),
        ),
    }
}

pub(crate) fn vehicle_row_texts(vehicle: &PairedVehicle) -> (&str, Option<&str>) {
    let address = vehicle.address.as_str();
    match &vehicle.name {
        Some(name) => (name.as_str(), Some(address)),
        None => (address, None),
    }
}

pub(crate) fn app_access_summary(words: &Words, policy: &AppAccessPolicy) -> Cow<'static, str> {
    let (locked, hidden) = policy.rule_counts();
    if policy.lock_all() {
        return match hidden {
            0 => words.settings_app_access_all_locked.into(),
            count => words
                .settings_app_access_all_locked_and_hidden
                .with(count)
                .into(),
        };
    }
    match (locked, hidden) {
        (0, 0) => words.settings_app_access_all_shown.into(),
        (locked, 0) => words.settings_app_access_locked.with(locked).into(),
        (0, hidden) => words.settings_app_access_hidden.with(hidden).into(),
        (locked, hidden) => words
            .settings_app_access_locked_and_hidden
            .with(SettingsAppAccessLockedAndHiddenValues {
                locked: &locked,
                hidden: &hidden,
            })
            .into(),
    }
}

pub(crate) const fn app_access_tooltip(words: &Words, access: AppAccess) -> &'static str {
    match access {
        AppAccess::Shown => words.app_access_tooltip_shown,
        AppAccess::Locked => words.app_access_tooltip_locked,
        AppAccess::Hidden => words.app_access_tooltip_hidden,
    }
}

pub(crate) fn app_access_cycle_name(words: &Words, app: &str, access: AppAccess) -> String {
    match access {
        AppAccess::Shown => words.app_access_cycle_shown.with(app),
        AppAccess::Locked => words.app_access_cycle_locked.with(app),
        AppAccess::Hidden => words.app_access_cycle_hidden.with(app),
    }
}

pub(crate) const fn button_label(words: &Words, action: ButtonAction) -> &'static str {
    match action {
        ButtonAction::Offer(offer) => match offer {
            Offer::ConnectWirelessly => words.action_connect_wirelessly,
            Offer::OpenBluetoothSettings => words.action_open_bluetooth_settings,
            Offer::OpenAppSettings => words.action_open_app_settings,
            Offer::GoBack => words.action_go_back,
            Offer::ConnectOverUsb => words.action_connect_over_usb,
            Offer::ConfirmUsbVehicle => words.action_connect,
            Offer::DismissUsbVehicle => words.action_not_now,
            Offer::ContinueUsbApproval | Offer::AskForNearbyDevices => words.action_continue,
            Offer::SkipUsbApproval | Offer::SkipNearbyDevices => words.action_skip_for_now,
            Offer::OpenVpnSettings => words.action_open_vpn_settings,
            Offer::AllowVehicleCertificate => words.action_allow_and_download,
            Offer::AllowVehicleCertificateUpdates => words.action_allow_updates,
            Offer::DownloadVehicleCertificate => words.action_download_certificate,
            Offer::DeclineVehicleCertificate => words.action_decline,
            Offer::CheckVehicleCertificateUpdate => words.action_check_updates,
            Offer::RevokeVehicleCertificateConsent => words.action_revoke_permission,
            Offer::RemoveVehicleCertificate => words.action_remove_certificate,
            Offer::RetryVehicleCertificate => words.action_try_again,
        },
        ButtonAction::StopConnection => words.action_stop_connection,
        ButtonAction::RefreshVehicles => words.action_reload_paired_devices,
        ButtonAction::ShareLogs => words.action_share_logs,
        ButtonAction::ConnectInSafeMode => words.action_connect_safe_mode,
        ButtonAction::ExitSafeMode => words.action_exit_safe_mode,
    }
}
