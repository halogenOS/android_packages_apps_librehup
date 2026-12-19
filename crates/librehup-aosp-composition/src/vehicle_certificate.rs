// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_identity::{
    CertificateFailure, Consent, IdentityOrigin, StoredState, should_check_for_update,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VehicleCertificateStatus {
    Needed {
        updates_allowed: bool,
        rejected_by_vehicle: bool,
    },
    Declined {
        rejected_by_vehicle: bool,
    },
    Working,
    Ready {
        version: Option<String>,
        from_installed_app: bool,
        consent_granted: bool,
        rejected_by_vehicle: bool,
    },
    Failed {
        has_saved: bool,
        updates_allowed: bool,
        rejected_by_vehicle: bool,
        cause: CertificateFailure,
    },
}

impl VehicleCertificateStatus {
    pub(crate) const fn unreadable_storage(rejected_by_vehicle: bool) -> Self {
        Self::Failed {
            has_saved: false,
            updates_allowed: false,
            rejected_by_vehicle,
            cause: CertificateFailure::LocalStorage,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckReason {
    Due,
    AskedByPerson,
}

impl CheckReason {
    pub(crate) fn wants_repository(
        self,
        state: &StoredState,
        has_identity: bool,
        now_unix: u64,
        rejected_by_vehicle: bool,
    ) -> bool {
        match self {
            Self::Due => {
                should_check_for_update(state, has_identity, now_unix, rejected_by_vehicle)
            }
            Self::AskedByPerson => state.consent == Consent::Allowed,
        }
    }

    const fn merged(self, other: Self) -> Self {
        match (self, other) {
            (Self::AskedByPerson, _) | (_, Self::AskedByPerson) => Self::AskedByPerson,
            (Self::Due, Self::Due) => Self::Due,
        }
    }
}

pub(crate) fn wants_installed_package(state: &StoredState, has_identity: bool) -> bool {
    !has_identity && state.consent != Consent::Declined && !state.certificate_removed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunScope {
    InstalledPackageOnly,
    Repository,
}

#[derive(Debug, Default)]
pub(crate) struct UpdateRuns {
    running: Option<RunScope>,
    queued: Option<CheckReason>,
    failure: Option<CertificateFailure>,
    superseded: bool,
}

impl UpdateRuns {
    pub(crate) fn start_or_queue(&mut self, reason: CheckReason) -> bool {
        if self.running.is_some() {
            self.queued = Some(self.queued.map_or(reason, |queued| queued.merged(reason)));
            false
        } else {
            true
        }
    }

    pub(crate) const fn started(&mut self, scope: RunScope) {
        self.running = Some(scope);
        self.superseded = false;
        if matches!(scope, RunScope::Repository) {
            self.failure = None;
        }
    }

    pub(crate) fn finished(&mut self, failure: Option<CertificateFailure>) -> Option<CheckReason> {
        let superseded = std::mem::replace(&mut self.superseded, false);
        if self.running.take() == Some(RunScope::Repository) && !superseded {
            self.failure = failure;
        }
        self.queued.take()
    }

    pub(crate) const fn failed_to_start(&mut self, cause: CertificateFailure) {
        self.failure = Some(cause);
    }

    pub(crate) const fn withdrawn(&mut self) {
        self.failure = None;
        self.queued = None;
        self.superseded = self.running.is_some();
    }

    pub(crate) fn status(
        &self,
        state: &StoredState,
        has_identity: bool,
        rejected_by_vehicle: bool,
    ) -> VehicleCertificateStatus {
        if self.running == Some(RunScope::Repository)
            && (!self.superseded || self.queued == Some(CheckReason::AskedByPerson))
            && state.consent == Consent::Allowed
        {
            return VehicleCertificateStatus::Working;
        }
        if let Some(cause) = self.failure {
            return VehicleCertificateStatus::Failed {
                has_saved: has_identity,
                updates_allowed: state.consent == Consent::Allowed,
                rejected_by_vehicle,
                cause,
            };
        }
        if has_identity {
            return VehicleCertificateStatus::Ready {
                version: state.extracted_version_name.clone(),
                from_installed_app: state.extracted_origin
                    == Some(IdentityOrigin::InstalledPackage),
                consent_granted: state.consent == Consent::Allowed,
                rejected_by_vehicle,
            };
        }
        match state.consent {
            Consent::Declined => VehicleCertificateStatus::Declined {
                rejected_by_vehicle,
            },
            Consent::Undecided => VehicleCertificateStatus::Needed {
                updates_allowed: false,
                rejected_by_vehicle,
            },
            Consent::Allowed => VehicleCertificateStatus::Needed {
                updates_allowed: true,
                rejected_by_vehicle,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct VehicleVerdict {
    rejected: bool,
}

impl VehicleVerdict {
    pub(crate) const fn is_rejected(self) -> bool {
        self.rejected
    }

    pub(crate) const fn rejected(&mut self) {
        self.rejected = true;
    }

    pub(crate) const fn accepted(&mut self) -> bool {
        std::mem::replace(&mut self.rejected, false)
    }

    pub(crate) const fn replaced(&mut self) {
        self.rejected = false;
    }
}

pub(crate) fn removed(state: &StoredState) -> StoredState {
    StoredState {
        consent: state.consent,
        last_verified_metadata_time: state.last_verified_metadata_time,
        last_checked_unix: state.last_checked_unix,
        extracted_version_code: None,
        extracted_version_name: None,
        extracted_origin: None,
        certificate_not_after_unix: None,
        certificate_removed: true,
    }
}

#[cfg(test)]
mod tests;
