// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aosp_permissions::SessionAccess;
use librehup_settings_core::{IntegrationsStatus, MediaAccess, VehicleCertificateState};

use crate::vehicle_certificate::VehicleCertificateStatus;

#[cfg(test)]
mod tests;

pub(crate) fn integrations_status(
    access: Option<SessionAccess>,
    certificate: &VehicleCertificateStatus,
) -> IntegrationsStatus {
    IntegrationsStatus {
        media_access: access.map(media_access),
        vehicle_certificate: Some(vehicle_certificate_state(certificate)),
    }
}

const fn media_access(access: SessionAccess) -> MediaAccess {
    match access {
        SessionAccess::MediaContentControl | SessionAccess::NotificationListener => {
            MediaAccess::Granted
        }
        SessionAccess::Unavailable => MediaAccess::NotGranted,
    }
}

const fn vehicle_certificate_state(status: &VehicleCertificateStatus) -> VehicleCertificateState {
    match *status {
        VehicleCertificateStatus::Working => VehicleCertificateState::Updating,
        VehicleCertificateStatus::Needed {
            rejected_by_vehicle: true,
            ..
        }
        | VehicleCertificateStatus::Declined {
            rejected_by_vehicle: true,
        } => VehicleCertificateState::RejectedByVehicle {
            updates_allowed: false,
        },
        VehicleCertificateStatus::Ready {
            consent_granted: updates_allowed,
            rejected_by_vehicle: true,
            ..
        }
        | VehicleCertificateStatus::Failed {
            updates_allowed,
            rejected_by_vehicle: true,
            ..
        } => VehicleCertificateState::RejectedByVehicle { updates_allowed },
        VehicleCertificateStatus::Needed {
            rejected_by_vehicle: false,
            ..
        } => VehicleCertificateState::Needed,
        VehicleCertificateStatus::Declined {
            rejected_by_vehicle: false,
        } => VehicleCertificateState::Declined,
        VehicleCertificateStatus::Ready {
            consent_granted,
            rejected_by_vehicle: false,
            ..
        } => VehicleCertificateState::Ready {
            updates_allowed: consent_granted,
        },
        VehicleCertificateStatus::Failed {
            updates_allowed,
            rejected_by_vehicle: false,
            ..
        } => VehicleCertificateState::Failed { updates_allowed },
    }
}
