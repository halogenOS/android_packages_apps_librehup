// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_control::VehicleDescription;
use librehup_aap_driver::{DriverEvent, SessionEvent};
use librehup_aap_media::VideoEvent;
use librehup_aosp_composition::{
    AppAccessFailure, CompositionError, Event, VehicleCertificateStatus,
};
use librehup_device_app::{Fact, display_of, screen_of};
use librehup_projection_api::{PixelAspectRatio, SessionId, TransportKind};
use librehup_screens_device::{Connecting, VehicleCertificate};
use librehup_wireless_transport::FailureReason;

pub(crate) fn fact_of(event: Event) -> Option<Fact> {
    match event {
        Event::WaitShown { vehicle, shown } => Some(Fact::WaitShown { vehicle, shown }),
        Event::WaitEnded { end, .. } => Some(Fact::WaitEnded(end)),
        Event::WirelessConnected { vehicle, id } => Some(Fact::WirelessConnected {
            vehicle,
            session: id,
        }),
        Event::UsbCable(usb) => Some(Fact::UsbCable(usb)),
        Event::UsbVehicleConfirmationNeeded(identity) => {
            Some(Fact::UsbVehicleConfirmationNeeded(identity))
        }
        Event::UsbVehicleConfirmationCleared => Some(Fact::UsbVehicleConfirmationCleared),
        Event::BondsChanged => Some(Fact::BondsChanged),
        Event::RememberedVehicle(vehicle) => Some(Fact::RememberedVehicle(vehicle)),
        Event::LiveStatusChanged(status) => Some(Fact::LiveStatusChanged(status)),
        Event::LauncherResumed => Some(Fact::LauncherResumed),
        Event::AppAccessChanged(policy) => Some(Fact::AppAccessChanged(policy)),
        Event::AppAccessFailed(failure) => app_access_failure(&failure),
        Event::AppAccessSaveFailed { policy, .. } => Some(Fact::AppAccessSaveFailed(Some(policy))),
        Event::SecuritySettingsChanged(settings) => Some(Fact::SecuritySettingsChanged(settings)),
        Event::SecuritySettingsFailed(failure) => Some(if failure.is_load_failure() {
            Fact::SecuritySettingsLoadFailed
        } else {
            Fact::SecuritySettingsSaveFailed(None)
        }),
        Event::SecuritySettingsSaveFailed { settings, .. } => {
            Some(Fact::SecuritySettingsSaveFailed(Some(settings)))
        }
        Event::NotificationSettingsChanged(settings) => {
            Some(Fact::NotificationSettingsChanged(settings))
        }
        Event::NotificationSettingsFailed(failure) => Some(if failure.is_load_failure() {
            Fact::NotificationSettingsLoadFailed
        } else {
            Fact::NotificationSettingsSaveFailed(None)
        }),
        Event::NotificationSettingsSaveFailed { settings, .. } => {
            Some(Fact::NotificationSettingsSaveFailed(Some(settings)))
        }
        Event::NotificationAccessChanged(access) => Some(Fact::NotificationAccessChanged(access)),
        Event::VehicleCertificateChanged(status) => Some(Fact::VehicleCertificateChanged(
            vehicle_certificate_of(status),
        )),
        Event::ProjectionModeChanged(mode) => Some(Fact::ProjectionModeChanged(mode)),
        Event::SessionProjectionMode { id, mode } => {
            Some(Fact::SessionProjectionMode { session: id, mode })
        }
        Event::AwaitingConsent { id, transport } => {
            attached(transport.kind()).map(|connecting| Fact::StreamAttached {
                session: id,
                connecting,
            })
        }
        Event::Session {
            id,
            event: DriverEvent::Session(event),
        } => fact_of_session(id, &event),
        Event::SessionFinished { id, outcome: Ok(_) } => Some(Fact::SessionEnded(id)),
        Event::SessionStartFailed { id, .. }
        | Event::SessionWorkerStopped(id)
        | Event::SessionFinished {
            id,
            outcome: Err(_),
        } => Some(Fact::SessionFailed(id)),
        Event::PermissionRequestFailed(_)
        | Event::WaitFailed(_)
        | Event::AccessorySubscriptionFailed(_)
        | Event::AccessoryOpenFailed(_)
        | Event::ServiceFailed(_)
        | Event::MaterialFailed(_)
        | Event::CompositionFailed(_)
        | Event::OperationBusy(_)
        | Event::VehicleVideoFailed { .. }
        | Event::VehicleScreenFailed { .. }
        | Event::HostedAppsFailed(_)
        | Event::HostedAudioFailed(_)
        | Event::PlaybackCaptureFailed(_)
        | Event::NowPlayingFailed(_)
        | Event::VehicleMediaFailed(_)
        | Event::TemplatedAppsFailed(_)
        | Event::ReceiverBench(_)
        | Event::CardsOnHomeFailed(_)
        | Event::HomeAppsFailed(_)
        | Event::SettingsFailed(_)
        | Event::IntegrationsFailed(_)
        | Event::NotificationsChanged(_)
        | Event::NotificationsFailed(_)
        | Event::SessionAuthorizationChanged(_)
        | Event::RememberedUsbVehiclesFailed(_)
        | Event::Session {
            event: DriverEvent::VideoCodec(_),
            ..
        } => None,
    }
}

fn app_access_failure(failure: &AppAccessFailure) -> Option<Fact> {
    if failure.is_load_failure() {
        Some(Fact::AppAccessLoadFailed)
    } else if matches!(failure, AppAccessFailure::InvalidRule(_)) {
        None
    } else {
        Some(Fact::AppAccessSaveFailed(None))
    }
}

pub(crate) fn vehicle_certificate_of(status: VehicleCertificateStatus) -> VehicleCertificate {
    match status {
        VehicleCertificateStatus::Needed {
            updates_allowed,
            rejected_by_vehicle,
        } => VehicleCertificate::Needed {
            updates_allowed,
            rejected_by_vehicle,
        },
        VehicleCertificateStatus::Declined {
            rejected_by_vehicle,
        } => VehicleCertificate::Declined {
            rejected_by_vehicle,
        },
        VehicleCertificateStatus::Working => VehicleCertificate::Working,
        VehicleCertificateStatus::Ready {
            version,
            from_installed_app,
            consent_granted,
            rejected_by_vehicle,
        } => VehicleCertificate::Ready {
            version,
            from_installed_app,
            consent_granted,
            rejected_by_vehicle,
        },
        VehicleCertificateStatus::Failed {
            has_saved,
            updates_allowed,
            rejected_by_vehicle,
            cause,
        } => VehicleCertificate::Failed {
            has_saved,
            updates_allowed,
            rejected_by_vehicle,
            cause,
        },
    }
}

fn attached(kind: TransportKind) -> Option<Connecting> {
    match kind {
        TransportKind::Usb => Some(Connecting::usb()),
        TransportKind::Forwarded => Some(Connecting::forwarded()),
        TransportKind::Wireless => None,
    }
}

fn fact_of_session(session: SessionId, event: &SessionEvent) -> Option<Fact> {
    if event.get::<VehicleDescription>().is_some() {
        return Some(Fact::VehicleReached(session));
    }
    match event.get::<VideoEvent>()? {
        VideoEvent::FocusReported { mode, .. } => {
            display_of(*mode).map(|display| Fact::VehicleDisplayChanged { session, display })
        }
        VideoEvent::DisplayChanged(display) => {
            let ratio = PixelAspectRatio::from_fraction(display.pixel_aspect_ratio.as_fraction());
            screen_of(display.shown, ratio)
                .map(|screen| Fact::VehicleScreenReported { session, screen })
        }
        VideoEvent::OpenRefused
        | VideoEvent::WritabilityChanged(_)
        | VideoEvent::FramesAcknowledged(_)
        | VideoEvent::PacketNotSent(_)
        | VideoEvent::UiConfigUpdateRejected(_) => None,
    }
}

pub(crate) const fn reason_of_composition(error: &CompositionError) -> FailureReason {
    match error {
        CompositionError::NotInstalled
        | CompositionError::PermissionQuery(_)
        | CompositionError::WorkerStopped
        | CompositionError::SessionIdsExhausted
        | CompositionError::Consent(_)
        | CompositionError::SessionNotActive(_)
        | CompositionError::SessionStart(_)
        | CompositionError::Command(_)
        | CompositionError::Service(_)
        | CompositionError::LocateAppAccess(_)
        | CompositionError::AppAccessUnread
        | CompositionError::StartAppAccessSaving(_)
        | CompositionError::AppAccessSave(_)
        | CompositionError::LocateSecuritySettings(_)
        | CompositionError::SecuritySettingsUnread
        | CompositionError::StartSecuritySettingsSaving(_)
        | CompositionError::SecuritySettingsSave(_)
        | CompositionError::StartManagedAppsListing(_)
        | CompositionError::ListManagedApps(_)
        | CompositionError::LocateNotificationSettings(_)
        | CompositionError::NotificationSettingsUnread
        | CompositionError::StartNotificationSettingsSaving(_)
        | CompositionError::NotificationSettingsSave(_)
        | CompositionError::Notifications(_)
        | CompositionError::LocateRememberedUsbVehicles(_)
        | CompositionError::OpenUsb(_) => FailureReason::ConnectionFailed,
    }
}
