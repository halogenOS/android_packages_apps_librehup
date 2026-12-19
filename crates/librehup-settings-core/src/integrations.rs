// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MediaAccess {
    Granted,
    NotGranted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VehicleCertificateState {
    Needed,
    Declined,
    Updating,
    Ready { updates_allowed: bool },
    RejectedByVehicle { updates_allowed: bool },
    Failed { updates_allowed: bool },
}

impl VehicleCertificateState {
    #[must_use]
    pub const fn can_check_for_update(self) -> bool {
        match self {
            Self::Needed | Self::Declined | Self::Updating => false,
            Self::Ready { updates_allowed }
            | Self::RejectedByVehicle { updates_allowed }
            | Self::Failed { updates_allowed } => updates_allowed,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IntegrationsStatus {
    pub media_access: Option<MediaAccess>,
    pub vehicle_certificate: Option<VehicleCertificateState>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntegrationsAction {
    NotifyDeviceForMediaAccess,
    CheckVehicleCertificate,
}
