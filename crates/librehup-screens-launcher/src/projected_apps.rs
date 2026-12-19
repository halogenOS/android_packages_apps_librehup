// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Image;
use librehup_shell_model::ProviderId;

#[derive(Clone)]
pub struct ProjectedApp {
    pub provider: ProviderId,
    pub label: String,
    pub icon: Option<Image>,
    pub opens_full_screen: bool,
    pub offers_home: bool,
}

impl PartialEq for ProjectedApp {
    fn eq(&self, other: &Self) -> bool {
        self.provider == other.provider
            && self.label == other.label
            && self.icon.as_ref().map(Image::id) == other.icon.as_ref().map(Image::id)
            && self.opens_full_screen == other.opens_full_screen
            && self.offers_home == other.offers_home
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ProjectedPlace(usize);

impl ProjectedPlace {
    pub(crate) const fn place(self) -> usize {
        self.0
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct ProjectedApps(Vec<ProjectedApp>);

impl ProjectedApps {
    #[must_use]
    pub const fn new(apps: Vec<ProjectedApp>) -> Self {
        Self(apps)
    }

    #[must_use]
    pub fn of(&self, provider: &ProviderId) -> Option<&ProjectedApp> {
        self.0.iter().find(|app| app.provider == *provider)
    }

    pub fn iter(&self) -> impl Iterator<Item = (ProjectedPlace, &ProjectedApp)> {
        self.0
            .iter()
            .enumerate()
            .map(|(place, app)| (ProjectedPlace(place), app))
    }
}
