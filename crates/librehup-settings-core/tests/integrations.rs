// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::VehicleCertificateState;

#[test]
fn only_a_certificate_with_updates_allowed_can_be_checked_again() {
    let checkable = [
        VehicleCertificateState::Ready {
            updates_allowed: true,
        },
        VehicleCertificateState::RejectedByVehicle {
            updates_allowed: true,
        },
        VehicleCertificateState::Failed {
            updates_allowed: true,
        },
    ];
    let not_checkable = [
        VehicleCertificateState::Needed,
        VehicleCertificateState::Declined,
        VehicleCertificateState::Updating,
        VehicleCertificateState::Ready {
            updates_allowed: false,
        },
        VehicleCertificateState::RejectedByVehicle {
            updates_allowed: false,
        },
        VehicleCertificateState::Failed {
            updates_allowed: false,
        },
    ];
    assert!(checkable.iter().all(|state| state.can_check_for_update()));
    assert!(
        !not_checkable
            .iter()
            .any(|state| state.can_check_for_update())
    );
}
