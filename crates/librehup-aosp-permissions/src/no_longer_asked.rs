// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[cfg(any(target_os = "android", test))]
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[cfg(any(target_os = "android", test))]
use librehup_permissions::Grant;

use crate::model::Permission;

pub trait NoLongerAskedStore {
    type Error;

    /// # Errors
    /// Returns the failure to read the permissions that the system no longer asks for.
    fn read(&mut self) -> Result<BTreeSet<Permission>, Self::Error>;

    /// # Errors
    /// Returns the failure to save `permissions`.
    fn save(&mut self, permissions: &BTreeSet<Permission>) -> Result<(), Self::Error>;
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn no_longer_asked_after(
    earlier: &BTreeSet<Permission>,
    grants: &BTreeMap<Permission, Grant>,
) -> BTreeSet<Permission> {
    let unanswered = earlier
        .iter()
        .filter(|permission| !grants.contains_key(permission));
    let refused = grants
        .iter()
        .filter(|(_, grant)| **grant == Grant::DeniedNoLongerAsked)
        .map(|(permission, _)| permission);
    unanswered.chain(refused).copied().collect()
}

#[cfg(any(target_os = "android", test))]
pub(crate) fn grants_without_prompt(
    permissions: &BTreeSet<Permission>,
    granted: &BTreeSet<Permission>,
    no_longer_asked: &BTreeSet<Permission>,
) -> BTreeMap<Permission, Grant> {
    permissions
        .iter()
        .map(|permission| {
            let grant = if granted.contains(permission) {
                Grant::Granted
            } else if no_longer_asked.contains(permission) {
                Grant::DeniedNoLongerAsked
            } else {
                Grant::Denied
            };
            (*permission, grant)
        })
        .collect()
}
