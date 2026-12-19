// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Image;
use librehup_shell_model::ActivityName;

#[derive(Clone)]
pub struct LaunchableActivity {
    pub name: ActivityName,
    pub label: String,
    pub icon: Option<Image>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ActivityPlace(usize);

impl ActivityPlace {
    pub(crate) const fn place(self) -> usize {
        self.0
    }
}

#[derive(Clone, Default)]
pub struct LaunchableActivities(Vec<LaunchableActivity>);

impl LaunchableActivities {
    #[must_use]
    pub fn new(mut activities: Vec<LaunchableActivity>) -> Self {
        activities.sort_by(|first, second| {
            (first.label.as_str(), &first.name).cmp(&(second.label.as_str(), &second.name))
        });
        Self(activities)
    }

    #[must_use]
    pub fn named(&self, name: &ActivityName) -> Option<&LaunchableActivity> {
        self.0.iter().find(|activity| activity.name == *name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (ActivityPlace, &LaunchableActivity)> {
        self.0
            .iter()
            .enumerate()
            .map(|(place, activity)| (ActivityPlace(place), activity))
    }
}
