// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::Display;

use librehup_aosp_composition::{
    Event, HostedAppsFailure, HostedAudioFailure, ReceiverBenchReport, VehicleMediaFailure,
};
use librehup_aosp_host::{LOG_TAG, Priority, write_log};
use librehup_cause_chain::CauseChain;

use crate::aosp::java::JavaError;

pub(crate) fn record(event: &Event) {
    if let Some((priority, text)) = entry(event) {
        write(priority, &text);
    }
}

pub(crate) fn record_listing(error: &JavaError) {
    record_java("cannot list the paired vehicles", error);
}

pub(crate) fn record_java(what: &str, error: &dyn StdError) {
    let text = format!("{what}: {}", CauseChain(error));
    write(Priority::Error, &text);
}

fn write(priority: Priority, text: &str) {
    let _the_log_is_where_a_failure_ends = write_log(priority, LOG_TAG, text);
}

fn hosted_apps_priority(failure: &HostedAppsFailure) -> Priority {
    match failure {
        HostedAppsFailure::Open(_) | HostedAppsFailure::Windows(_) => Priority::Error,
        HostedAppsFailure::Hosting(_)
        | HostedAppsFailure::Activities(_)
        | HostedAppsFailure::ReadIdentity(_)
        | HostedAppsFailure::OpenFullScreen { .. } => Priority::Warning,
    }
}

const fn hosted_audio_priority(failure: &HostedAudioFailure) -> Priority {
    match failure {
        HostedAudioFailure::Clock(_) | HostedAudioFailure::Stopped => Priority::Error,
        HostedAudioFailure::Unplayable(_)
        | HostedAudioFailure::Platform(_)
        | HostedAudioFailure::AttachThread(_)
        | HostedAudioFailure::Command(_)
        | HostedAudioFailure::Tell(_)
        | HostedAudioFailure::Stream(_) => Priority::Warning,
    }
}

fn entry(event: &Event) -> Option<(Priority, String)> {
    match event {
        Event::VehicleVideoFailed { id, error } => Some(error_entry(format_args!(
            "the vehicle video of session {} stopped: {}",
            id.as_u64(),
            CauseChain(error)
        ))),
        Event::VehicleScreenFailed { id, failure } => Some(warning_entry(format_args!(
            "the vehicle screen of session {} lost a part: {}",
            id.as_u64(),
            CauseChain(failure)
        ))),
        Event::HostedAppsFailed(failure) => Some((
            hosted_apps_priority(failure),
            CauseChain(failure).to_string(),
        )),
        Event::HostedAudioFailed(failure) => Some((
            hosted_audio_priority(failure),
            CauseChain(failure).to_string(),
        )),
        Event::VehicleMediaFailed(failure) => Some((
            vehicle_media_priority(failure),
            CauseChain(failure).to_string(),
        )),
        Event::PlaybackCaptureFailed(failure) => Some(warning_cause(failure)),
        Event::NowPlayingFailed(failure) => Some(warning_cause(failure)),
        Event::TemplatedAppsFailed(failure) => Some(warning_cause(failure)),
        Event::CardsOnHomeFailed(failure) => Some(warning_cause(failure)),
        Event::HomeAppsFailed(failure) => Some(warning_cause(failure)),
        Event::SettingsFailed(failure) => Some(warning_cause(failure)),
        Event::IntegrationsFailed(failure) => Some(warning_cause(failure)),
        Event::AppAccessFailed(failure) | Event::AppAccessSaveFailed { failure, .. } => {
            Some(warning_cause(failure))
        }
        Event::SecuritySettingsFailed(failure)
        | Event::SecuritySettingsSaveFailed { failure, .. } => Some(warning_cause(failure)),
        Event::NotificationSettingsFailed(failure)
        | Event::NotificationSettingsSaveFailed { failure, .. } => Some(warning_cause(failure)),
        Event::NotificationsFailed(failure) => Some(warning_cause(failure)),
        Event::RememberedUsbVehiclesFailed(failure) => Some(warning_cause(failure)),
        Event::PermissionRequestFailed(failure) => Some(error_cause(failure)),
        Event::AccessorySubscriptionFailed(error) => {
            Some(prefixed_error("cannot watch for USB accessories", error))
        }
        Event::AccessoryOpenFailed(error) => {
            Some(prefixed_error("cannot open the USB accessory", error))
        }
        Event::WaitFailed(failure) => Some(error_cause(failure)),
        Event::ServiceFailed(failure) => Some(error_cause(failure)),
        Event::MaterialFailed(error) => Some(error_cause(error)),
        Event::CompositionFailed(error) => Some(error_cause(error)),
        Event::SessionStartFailed {
            id,
            transport,
            error,
        } => Some(error_entry(format_args!(
            "session {} over {} cannot start: {}",
            id.as_u64(),
            transport.id().as_str(),
            CauseChain(error)
        ))),
        Event::SessionFinished {
            id,
            outcome: Err(error),
        } => Some(error_entry(format_args!(
            "session {} failed: {}",
            id.as_u64(),
            CauseChain(error)
        ))),
        Event::ReceiverBench(report) => Some(receiver_bench_entry(report)),
        Event::SessionWorkerStopped(id) => Some(error_entry(format_args!(
            "the worker of session {} stopped",
            id.as_u64()
        ))),
        Event::LauncherResumed
        | Event::AppAccessChanged(_)
        | Event::SecuritySettingsChanged(_)
        | Event::SessionAuthorizationChanged(_)
        | Event::NotificationSettingsChanged(_)
        | Event::NotificationAccessChanged(_)
        | Event::NotificationsChanged(_)
        | Event::VehicleCertificateChanged(_)
        | Event::ProjectionModeChanged(_)
        | Event::SessionProjectionMode { .. }
        | Event::UsbCable(_)
        | Event::UsbVehicleConfirmationNeeded(_)
        | Event::UsbVehicleConfirmationCleared
        | Event::BondsChanged
        | Event::RememberedVehicle(_)
        | Event::LiveStatusChanged(_)
        | Event::WaitShown { .. }
        | Event::WaitEnded { .. }
        | Event::WirelessConnected { .. }
        | Event::AwaitingConsent { .. }
        | Event::Session { .. }
        | Event::SessionFinished { outcome: Ok(_), .. }
        | Event::OperationBusy(_) => None,
    }
}

fn warning_cause(error: &dyn StdError) -> (Priority, String) {
    warning_entry(CauseChain(error))
}

fn error_cause(error: &dyn StdError) -> (Priority, String) {
    error_entry(CauseChain(error))
}

fn prefixed_error(prefix: &str, error: &dyn StdError) -> (Priority, String) {
    error_entry(format_args!("{prefix}: {}", CauseChain(error)))
}

fn receiver_bench_entry(report: &ReceiverBenchReport) -> (Priority, String) {
    match report {
        ReceiverBenchReport::Rejected { uid } => (
            Priority::Warning,
            format!(
                "the receiver bench rejected a connection from uid {uid}, which is not admitted"
            ),
        ),
        ReceiverBenchReport::Failed(failure) => error_entry(CauseChain(failure)),
    }
}

const fn vehicle_media_priority(failure: &VehicleMediaFailure) -> Priority {
    match failure {
        VehicleMediaFailure::SessionAccess(_) | VehicleMediaFailure::Follow(_) => Priority::Error,
        VehicleMediaFailure::LocatePausedByVehicle(_)
        | VehicleMediaFailure::PausedByVehicle(_)
        | VehicleMediaFailure::ControlTrack(_)
        | VehicleMediaFailure::ControlSession(_)
        | VehicleMediaFailure::DispatchMediaKey(_)
        | VehicleMediaFailure::StopFollowing(_) => Priority::Warning,
    }
}

fn warning_entry(text: impl Display) -> (Priority, String) {
    (Priority::Warning, text.to_string())
}

fn error_entry(text: impl Display) -> (Priority, String) {
    (Priority::Error, text.to_string())
}
