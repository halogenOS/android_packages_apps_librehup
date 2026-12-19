// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};

use librehup_media_core::{PackageName, SourceApp};

#[cfg(test)]
mod tests;

pub(crate) struct AppIdentities(BTreeMap<PackageName, SourceApp>);

impl AppIdentities {
    pub(crate) const fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub(crate) fn of(&self, package: &PackageName) -> Option<&SourceApp> {
        self.0.get(package)
    }

    pub(crate) fn invalidate(&mut self, package: &PackageName) {
        drop(self.0.remove(package));
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn read_missing<E>(
        &mut self,
        packages: impl IntoIterator<Item = PackageName>,
        read: impl Fn(PackageName) -> Result<SourceApp, E>,
    ) -> Vec<E> {
        let unread: BTreeSet<PackageName> = (packages.into_iter())
            .filter(|package| !self.0.contains_key(package))
            .collect();
        let mut failures = Vec::new();
        let identified = unread.into_iter().filter_map(|package| {
            read(package.clone())
                .map(|identity| (package, identity))
                .map_err(|failure| failures.push(failure))
                .ok()
        });
        self.0.extend(identified);
        failures
    }
}
