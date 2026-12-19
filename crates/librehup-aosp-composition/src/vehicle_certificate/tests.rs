// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_identity::{CertificateFailure, Consent, IdentityOrigin, StoredState};

use super::{
    CheckReason, RunScope, UpdateRuns, VehicleCertificateStatus, VehicleVerdict, removed,
    wants_installed_package,
};

const NOW: u64 = 1_800_000_000;
const UNREACHABLE: CertificateFailure = CertificateFailure::NetworkUnreachable;

fn consented(consent: Consent) -> StoredState {
    StoredState {
        consent,
        ..StoredState::default()
    }
}

fn downloaded() -> StoredState {
    StoredState {
        consent: Consent::Allowed,
        last_verified_metadata_time: Some(NOW - 60),
        last_checked_unix: Some(NOW - 30),
        extracted_version_code: Some(161_000),
        extracted_version_name: Some("16.1".to_owned()),
        extracted_origin: Some(IdentityOrigin::GrapheneOsRepo),
        certificate_not_after_unix: Some(NOW + 400 * 86_400),
        certificate_removed: false,
    }
}

#[test]
fn without_an_identity_the_status_follows_the_consent() {
    let runs = UpdateRuns::default();

    assert_eq!(
        runs.status(&consented(Consent::Undecided), false, true),
        VehicleCertificateStatus::Needed {
            updates_allowed: false,
            rejected_by_vehicle: true,
        }
    );
    assert_eq!(
        runs.status(&consented(Consent::Declined), false, false),
        VehicleCertificateStatus::Declined {
            rejected_by_vehicle: false,
        }
    );
    assert_eq!(
        runs.status(&consented(Consent::Allowed), false, false),
        VehicleCertificateStatus::Needed {
            updates_allowed: true,
            rejected_by_vehicle: false,
        }
    );
}

#[test]
fn a_stored_identity_is_ready_with_its_version_origin_and_consent() {
    let runs = UpdateRuns::default();
    let installed = StoredState {
        consent: Consent::Undecided,
        extracted_origin: Some(IdentityOrigin::InstalledPackage),
        ..StoredState::default()
    };

    assert_eq!(
        runs.status(&downloaded(), true, false),
        VehicleCertificateStatus::Ready {
            version: Some("16.1".to_owned()),
            from_installed_app: false,
            consent_granted: true,
            rejected_by_vehicle: false,
        }
    );
    assert_eq!(
        runs.status(&installed, true, true),
        VehicleCertificateStatus::Ready {
            version: None,
            from_installed_app: true,
            consent_granted: false,
            rejected_by_vehicle: true,
        }
    );
}

#[test]
fn only_a_run_that_asks_the_repository_shows_as_working() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::Due));
    runs.started(RunScope::InstalledPackageOnly);

    assert_eq!(
        runs.status(&consented(Consent::Undecided), false, false),
        VehicleCertificateStatus::Needed {
            updates_allowed: false,
            rejected_by_vehicle: false,
        }
    );

    assert_eq!(runs.finished(None), None);
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
    runs.started(RunScope::Repository);

    assert_eq!(
        runs.status(&downloaded(), true, false),
        VehicleCertificateStatus::Working
    );
}

#[test]
fn a_failed_repository_run_shows_whether_an_identity_is_kept_until_the_next_run() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
    runs.started(RunScope::Repository);
    assert_eq!(runs.finished(Some(UNREACHABLE)), None);

    assert_eq!(
        runs.status(&downloaded(), true, false),
        VehicleCertificateStatus::Failed {
            has_saved: true,
            updates_allowed: true,
            rejected_by_vehicle: false,
            cause: UNREACHABLE,
        }
    );
    assert_eq!(
        runs.status(&consented(Consent::Allowed), false, false),
        VehicleCertificateStatus::Failed {
            has_saved: false,
            updates_allowed: true,
            rejected_by_vehicle: false,
            cause: UNREACHABLE,
        }
    );

    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
    runs.started(RunScope::Repository);
    assert_eq!(
        runs.status(&downloaded(), true, false),
        VehicleCertificateStatus::Working
    );
}

#[test]
fn a_rejection_by_the_vehicle_shows_as_working_while_the_check_runs_and_stays_when_it_fails() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::Due));
    runs.started(RunScope::Repository);

    assert_eq!(
        runs.status(&downloaded(), true, true),
        VehicleCertificateStatus::Working
    );

    assert_eq!(runs.finished(Some(UNREACHABLE)), None);

    assert_eq!(
        runs.status(&downloaded(), true, true),
        VehicleCertificateStatus::Failed {
            has_saved: true,
            updates_allowed: true,
            rejected_by_vehicle: true,
            cause: UNREACHABLE,
        }
    );
    assert_eq!(
        runs.status(&consented(Consent::Declined), false, true),
        VehicleCertificateStatus::Failed {
            has_saved: false,
            updates_allowed: false,
            rejected_by_vehicle: true,
            cause: UNREACHABLE,
        }
    );
}

#[test]
fn a_run_of_the_installed_app_alone_keeps_the_failure_of_the_repository() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
    runs.started(RunScope::Repository);
    assert_eq!(runs.finished(Some(UNREACHABLE)), None);
    assert!(runs.start_or_queue(CheckReason::Due));
    runs.started(RunScope::InstalledPackageOnly);
    assert_eq!(runs.finished(None), None);

    assert_eq!(
        runs.status(&consented(Consent::Allowed), false, false),
        VehicleCertificateStatus::Failed {
            has_saved: false,
            updates_allowed: true,
            rejected_by_vehicle: false,
            cause: UNREACHABLE,
        }
    );
}

#[test]
fn a_repository_run_that_cannot_start_shows_as_failed() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));

    runs.failed_to_start(CertificateFailure::LocalStorage);

    assert_eq!(
        runs.status(&consented(Consent::Allowed), false, false),
        VehicleCertificateStatus::Failed {
            has_saved: false,
            updates_allowed: true,
            rejected_by_vehicle: false,
            cause: CertificateFailure::LocalStorage,
        }
    );
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
}

#[test]
fn requests_during_a_run_wait_as_one_and_a_request_of_the_person_wins() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::Due));
    runs.started(RunScope::Repository);

    assert!(!runs.start_or_queue(CheckReason::Due));
    assert!(!runs.start_or_queue(CheckReason::AskedByPerson));
    assert!(!runs.start_or_queue(CheckReason::Due));

    assert_eq!(runs.finished(None), Some(CheckReason::AskedByPerson));
    assert!(runs.start_or_queue(CheckReason::Due));
}

#[test]
fn a_withdrawn_download_forgets_the_failure_and_the_waiting_request() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
    runs.started(RunScope::Repository);
    assert_eq!(runs.finished(Some(UNREACHABLE)), None);
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
    runs.started(RunScope::Repository);
    assert!(!runs.start_or_queue(CheckReason::AskedByPerson));

    runs.withdrawn();

    assert_eq!(
        runs.status(&consented(Consent::Declined), false, false),
        VehicleCertificateStatus::Declined {
            rejected_by_vehicle: false
        }
    );
    assert_eq!(runs.finished(None), None);
    assert_eq!(
        runs.status(&consented(Consent::Declined), false, false),
        VehicleCertificateStatus::Declined {
            rejected_by_vehicle: false
        }
    );
}

#[test]
fn withdrawing_while_running_with_allowed_consent_stops_working_and_ignores_its_failure() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
    runs.started(RunScope::Repository);

    runs.withdrawn();

    let allowed = consented(Consent::Allowed);
    assert_eq!(
        runs.status(&allowed, false, false),
        VehicleCertificateStatus::Needed {
            updates_allowed: true,
            rejected_by_vehicle: false,
        }
    );
    assert_eq!(runs.finished(Some(UNREACHABLE)), None);
    assert_eq!(
        runs.status(&allowed, false, false),
        VehicleCertificateStatus::Needed {
            updates_allowed: true,
            rejected_by_vehicle: false,
        }
    );
}

#[test]
fn requesting_a_download_behind_a_withdrawn_run_shows_working_immediately() {
    let mut runs = UpdateRuns::default();
    assert!(runs.start_or_queue(CheckReason::AskedByPerson));
    runs.started(RunScope::Repository);

    runs.withdrawn();
    let allowed = consented(Consent::Allowed);
    assert_eq!(
        runs.status(&allowed, false, false),
        VehicleCertificateStatus::Needed {
            updates_allowed: true,
            rejected_by_vehicle: false,
        }
    );

    assert!(!runs.start_or_queue(CheckReason::AskedByPerson));
    assert_eq!(
        runs.status(&allowed, false, false),
        VehicleCertificateStatus::Working
    );
    assert_eq!(
        runs.finished(Some(UNREACHABLE)),
        Some(CheckReason::AskedByPerson)
    );
}

#[test]
fn only_a_due_check_or_a_rejection_by_the_vehicle_wants_the_repository_with_consent() {
    let checked_now = StoredState {
        last_checked_unix: Some(NOW),
        ..downloaded()
    };

    assert!(!CheckReason::Due.wants_repository(&checked_now, true, NOW, false));
    assert!(CheckReason::Due.wants_repository(&checked_now, true, NOW, true));
    assert!(CheckReason::AskedByPerson.wants_repository(&checked_now, true, NOW, false));
    for consent in [Consent::Undecided, Consent::Declined] {
        let state = StoredState {
            consent,
            ..checked_now.clone()
        };
        assert!(!CheckReason::Due.wants_repository(&state, false, NOW, true));
        assert!(!CheckReason::AskedByPerson.wants_repository(&state, false, NOW, true));
    }
}

#[test]
fn removing_forgets_the_identity_but_keeps_consent_and_the_rollback_floor() {
    let state = removed(&downloaded());

    assert_eq!(
        state,
        StoredState {
            consent: Consent::Allowed,
            last_verified_metadata_time: Some(NOW - 60),
            last_checked_unix: Some(NOW - 30),
            certificate_removed: true,
            ..StoredState::default()
        }
    );
}

#[test]
fn a_removed_certificate_does_not_want_the_installed_package() {
    let state = StoredState {
        consent: Consent::Allowed,
        certificate_removed: true,
        ..StoredState::default()
    };

    assert!(!wants_installed_package(&state, false));
}

#[test]
fn a_vehicle_that_accepts_the_certificate_again_withdraws_its_refusal() {
    let mut vehicle = VehicleVerdict::default();
    vehicle.rejected();
    assert!(vehicle.is_rejected());

    assert!(vehicle.accepted());

    assert!(!vehicle.is_rejected());
    assert_eq!(
        UpdateRuns::default().status(&downloaded(), true, vehicle.is_rejected()),
        VehicleCertificateStatus::Ready {
            version: Some("16.1".to_owned()),
            from_installed_app: false,
            consent_granted: true,
            rejected_by_vehicle: false,
        }
    );
}

#[test]
fn an_acceptance_without_an_earlier_refusal_changes_nothing() {
    let mut vehicle = VehicleVerdict::default();

    assert!(!vehicle.accepted());
    assert!(!vehicle.is_rejected());
}

#[test]
fn a_replaced_certificate_starts_without_a_refusal() {
    let mut vehicle = VehicleVerdict::default();
    vehicle.rejected();

    vehicle.replaced();

    assert!(!vehicle.is_rejected());
}

#[test]
fn unreadable_storage_status_reports_local_storage_and_preserves_rejection() {
    for rejected_by_vehicle in [false, true] {
        assert_eq!(
            VehicleCertificateStatus::unreadable_storage(rejected_by_vehicle),
            VehicleCertificateStatus::Failed {
                has_saved: false,
                updates_allowed: false,
                rejected_by_vehicle,
                cause: CertificateFailure::LocalStorage,
            }
        );
    }
}
