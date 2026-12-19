// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;

use librehup_screens_launcher::ProjectedApp;
use librehup_shell_model::ProviderId;

use crate::now_playing::AppIcon;
use crate::offered_windows::OfferedWindows;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct ProjectedIcons(BTreeMap<ProviderId, AppIcon>);

impl ProjectedIcons {
    pub(crate) fn apps(&mut self, offered: &OfferedWindows) -> Vec<ProjectedApp> {
        let mut earlier = std::mem::take(&mut self.0);
        (offered.identities.iter())
            .map(|(provider, identity)| ProjectedApp {
                provider: provider.clone(),
                label: identity.label.clone(),
                icon: identity.icon.as_ref().map(|picture| {
                    let icon = AppIcon::of(earlier.remove(provider), picture);
                    let image = icon.image().clone();
                    drop(self.0.insert(provider.clone(), icon));
                    image
                }),
                opens_full_screen: offered.full_screen.contains(provider),
                offers_home: offered.homes.iter().any(|home| home.app == *provider),
            })
            .collect()
    }
}
