// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;

use lavashell_core::prelude::Image;
use librehup_shell_model::HostedApp;

use crate::activities::LaunchableActivities;
use crate::projected_apps::ProjectedApps;
use crate::templated_apps::LaunchableTemplatedApps;

pub struct HostedIdentity<'a> {
    pub name: Cow<'a, str>,
    pub icon: Option<&'a Image>,
}

impl<'a> HostedIdentity<'a> {
    #[must_use]
    pub fn of(
        app: &'a HostedApp,
        activities: &'a LaunchableActivities,
        projected_apps: &'a ProjectedApps,
        templated_apps: &'a LaunchableTemplatedApps,
    ) -> Self {
        match app {
            HostedApp::Activity(activity) => activities.named(activity).map_or_else(
                || Self {
                    name: Cow::Owned(activity.to_string()),
                    icon: None,
                },
                |listed| Self {
                    name: Cow::Borrowed(&listed.label),
                    icon: listed.icon.as_ref(),
                },
            ),
            HostedApp::Projected(provider) => projected_apps.of(provider).map_or_else(
                || Self {
                    name: Cow::Borrowed(provider.as_str()),
                    icon: None,
                },
                |projected| Self {
                    name: Cow::Borrowed(&projected.label),
                    icon: projected.icon.as_ref(),
                },
            ),
            HostedApp::TemplatedApp(id) => templated_apps.of(id).map_or_else(
                || Self {
                    name: Cow::Owned(id.to_string()),
                    icon: None,
                },
                |listed| Self {
                    name: Cow::Borrowed(&listed.label),
                    icon: listed.icon.as_ref(),
                },
            ),
        }
    }
}
