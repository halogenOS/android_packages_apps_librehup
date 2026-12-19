// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Image;
use librehup_templated_apps::TemplatedAppId;

#[derive(Clone)]
pub struct LaunchableTemplatedApp {
    pub id: TemplatedAppId,
    pub label: String,
    pub icon: Option<Image>,
    pub can_be_home: bool,
}

impl PartialEq for LaunchableTemplatedApp {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.label == other.label
            && self.icon.as_ref().map(Image::id) == other.icon.as_ref().map(Image::id)
            && self.can_be_home == other.can_be_home
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct TemplatedAppPlace(usize);

impl TemplatedAppPlace {
    pub(crate) const fn place(self) -> usize {
        self.0
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct LaunchableTemplatedApps(Vec<LaunchableTemplatedApp>);

impl LaunchableTemplatedApps {
    #[must_use]
    pub const fn new(apps: Vec<LaunchableTemplatedApp>) -> Self {
        Self(apps)
    }

    #[must_use]
    pub fn of(&self, id: &TemplatedAppId) -> Option<&LaunchableTemplatedApp> {
        self.0.iter().find(|app| app.id == *id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (TemplatedAppPlace, &LaunchableTemplatedApp)> {
        self.0
            .iter()
            .enumerate()
            .map(|(place, app)| (TemplatedAppPlace(place), app))
    }
}
