// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_identity::{CertificateFailure, Consent, StoredState};
use librehup_aosp_permissions::SessionAccess;
use librehup_settings_core::{IntegrationsStatus, MediaAccess, VehicleCertificateState};

use super::integrations_status;
use crate::vehicle_certificate::{CheckReason, RunScope, UpdateRuns, VehicleCertificateStatus};

fn ready(consent_granted: bool) -> VehicleCertificateStatus {
    ready_and_rejected(consent_granted, false)
}

fn ready_and_rejected(
    consent_granted: bool,
    rejected_by_vehicle: bool,
) -> VehicleCertificateStatus {
    VehicleCertificateStatus::Ready {
        version: Some("2026.11".to_owned()),
        from_installed_app: false,
        consent_granted,
        rejected_by_vehicle,
    }
}

fn failed_and_rejected(updates_allowed: bool) -> VehicleCertificateStatus {
    VehicleCertificateStatus::Failed {
        has_saved: true,
        updates_allowed,
        rejected_by_vehicle: true,
        cause: CertificateFailure::NetworkUnreachable,
    }
}

fn shown_on_the_vehicle(status: &VehicleCertificateStatus) -> Option<VehicleCertificateState> {
    integrations_status(Some(SessionAccess::Unavailable), status).vehicle_certificate
}

#[test]
fn either_way_to_read_media_sessions_grants_media_access() {
    for access in [
        SessionAccess::MediaContentControl,
        SessionAccess::NotificationListener,
    ] {
        let status = integrations_status(Some(access), &ready(true));

        assert_eq!(status.media_access, Some(MediaAccess::Granted));
    }
}

#[test]
fn no_way_to_read_media_sessions_does_not_grant_media_access() {
    let status = integrations_status(Some(SessionAccess::Unavailable), &ready(true));

    assert_eq!(status.media_access, Some(MediaAccess::NotGranted));
}

#[test]
fn an_access_that_could_not_be_read_is_left_unknown() {
    let status = integrations_status(None, &ready(true));

    assert_eq!(
        status,
        IntegrationsStatus {
            media_access: None,
            vehicle_certificate: Some(VehicleCertificateState::Ready {
                updates_allowed: true
            }),
        }
    );
}

#[test]
fn each_certificate_status_shows_as_its_state_on_the_vehicle() {
    let shown = [
        (
            VehicleCertificateStatus::Needed {
                updates_allowed: false,
                rejected_by_vehicle: false,
            },
            VehicleCertificateState::Needed,
        ),
        (
            VehicleCertificateStatus::Needed {
                updates_allowed: true,
                rejected_by_vehicle: false,
            },
            VehicleCertificateState::Needed,
        ),
        (
            VehicleCertificateStatus::Declined {
                rejected_by_vehicle: false,
            },
            VehicleCertificateState::Declined,
        ),
        (
            VehicleCertificateStatus::Working,
            VehicleCertificateState::Updating,
        ),
        (
            ready(true),
            VehicleCertificateState::Ready {
                updates_allowed: true,
            },
        ),
        (
            ready(false),
            VehicleCertificateState::Ready {
                updates_allowed: false,
            },
        ),
        (
            VehicleCertificateStatus::Failed {
                has_saved: true,
                updates_allowed: true,
                rejected_by_vehicle: false,
                cause: CertificateFailure::NetworkUnreachable,
            },
            VehicleCertificateState::Failed {
                updates_allowed: true,
            },
        ),
        (
            VehicleCertificateStatus::Failed {
                has_saved: true,
                updates_allowed: false,
                rejected_by_vehicle: false,
                cause: CertificateFailure::NetworkUnreachable,
            },
            VehicleCertificateState::Failed {
                updates_allowed: false,
            },
        ),
    ];

    for (status, state) in shown {
        let integrations = integrations_status(Some(SessionAccess::Unavailable), &status);

        assert_eq!(integrations.vehicle_certificate, Some(state), "{status:?}");
    }
}

#[test]
fn a_certificate_that_the_vehicle_rejected_shows_as_rejected_with_the_consent_to_update_it() {
    let rejected = [
        (
            VehicleCertificateStatus::Needed {
                updates_allowed: false,
                rejected_by_vehicle: true,
            },
            false,
        ),
        (
            VehicleCertificateStatus::Needed {
                updates_allowed: true,
                rejected_by_vehicle: true,
            },
            false,
        ),
        (
            VehicleCertificateStatus::Declined {
                rejected_by_vehicle: true,
            },
            false,
        ),
        (ready_and_rejected(true, true), true),
        (ready_and_rejected(false, true), false),
        (failed_and_rejected(true), true),
        (failed_and_rejected(false), false),
    ];

    for (status, updates_allowed) in rejected {
        let integrations = integrations_status(Some(SessionAccess::Unavailable), &status);

        assert_eq!(
            integrations.vehicle_certificate,
            Some(VehicleCertificateState::RejectedByVehicle { updates_allowed }),
            "{status:?}"
        );
    }
}

#[test]
fn a_rejected_certificate_shows_as_updating_during_the_check_and_as_rejected_once_it_fails() {
    for (consent, updates_allowed) in [(Consent::Allowed, true), (Consent::Declined, false)] {
        let state = StoredState {
            consent,
            ..StoredState::default()
        };
        let mut runs = UpdateRuns::default();
        assert!(runs.start_or_queue(CheckReason::Due));
        runs.started(RunScope::Repository);

        let expected_during_the_check = if updates_allowed {
            VehicleCertificateState::Updating
        } else {
            VehicleCertificateState::RejectedByVehicle {
                updates_allowed: false,
            }
        };
        assert_eq!(
            shown_on_the_vehicle(&runs.status(&state, true, true)),
            Some(expected_during_the_check),
            "{consent:?}"
        );

        assert_eq!(
            runs.finished(Some(CertificateFailure::NetworkUnreachable)),
            None
        );

        assert_eq!(
            shown_on_the_vehicle(&runs.status(&state, true, true)),
            Some(VehicleCertificateState::RejectedByVehicle { updates_allowed }),
            "{consent:?}"
        );
    }
}
