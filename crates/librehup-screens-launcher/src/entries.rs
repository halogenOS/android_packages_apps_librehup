// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;

use librehup_screens_controls::AppBadge;
use librehup_settings_core::{AppAccess, AppAccessPolicy};
use librehup_shell_model::{ActivityName, HostedApp, ProviderId};
use librehup_templated_apps::TemplatedAppId;
use librehup_vehicle_apps::VehicleApp;

use crate::Part;
use crate::activities::{ActivityPlace, LaunchableActivities, LaunchableActivity};
use crate::apps::{AppId, Apps};
use crate::disc::{AppFace, badge_of};
use crate::projected_apps::{ProjectedApp, ProjectedApps, ProjectedPlace};
use crate::shell_app::ShellApp;
use crate::templated_apps::{LaunchableTemplatedApp, LaunchableTemplatedApps, TemplatedAppPlace};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LaunchTarget {
    Included(AppId),
    Activity(ActivityName),
    Projected(ProviderId),
    TemplatedApp(TemplatedAppId),
}

impl LaunchTarget {
    #[must_use]
    pub fn app(&self) -> ShellApp {
        match self {
            Self::Included(app) => ShellApp::Included(*app),
            Self::Activity(activity) => ShellApp::Hosted(HostedApp::Activity(activity.clone())),
            Self::Projected(provider) => ShellApp::Hosted(HostedApp::Projected(provider.clone())),
            Self::TemplatedApp(app) => ShellApp::Hosted(HostedApp::TemplatedApp(app.clone())),
        }
    }

    #[must_use]
    pub fn of(app: &ShellApp) -> Self {
        match app {
            ShellApp::Included(id) => Self::Included(*id),
            ShellApp::Hosted(HostedApp::Activity(name)) => Self::Activity(name.clone()),
            ShellApp::Hosted(HostedApp::Projected(provider)) => Self::Projected(provider.clone()),
            ShellApp::Hosted(HostedApp::TemplatedApp(id)) => Self::TemplatedApp(id.clone()),
        }
    }

    pub(crate) fn matches_app(&self, app: &ShellApp) -> bool {
        match (self, app) {
            (Self::Included(a), ShellApp::Included(b)) => a == b,
            (Self::Activity(a), ShellApp::Hosted(HostedApp::Activity(b))) => a == b,
            (Self::Projected(a), ShellApp::Hosted(HostedApp::Projected(b))) => a == b,
            (Self::TemplatedApp(a), ShellApp::Hosted(HostedApp::TemplatedApp(b))) => a == b,
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Entry<'a> {
    Included(AppId, &'a VehicleApp),
    Activity(ActivityPlace, &'a LaunchableActivity),
    Projected(ProjectedPlace, &'a ProjectedApp),
    TemplatedApp(TemplatedAppPlace, &'a LaunchableTemplatedApp),
}

impl<'a> Entry<'a> {
    pub(crate) fn listed(
        apps: &'a Apps,
        activities: &'a LaunchableActivities,
        projected_apps: &'a ProjectedApps,
        templated_apps: &'a LaunchableTemplatedApps,
        app_access: &AppAccessPolicy,
    ) -> Vec<Self> {
        let included = apps.iter().map(|(id, app)| Self::Included(id, app));
        let hosted = (activities.iter()).map(|(place, activity)| Self::Activity(place, activity));
        let projected = (projected_apps.iter())
            .filter(|(_, app)| app.opens_full_screen)
            .map(|(place, app)| Self::Projected(place, app));
        let vehicle = templated_apps
            .iter()
            .map(|(place, app)| Self::TemplatedApp(place, app));
        let mut entries: Vec<Self> = (included.chain(hosted).chain(projected))
            .chain(vehicle)
            .filter(|entry| entry.access(app_access) != AppAccess::Hidden)
            .collect();
        entries.sort_by(|first, second| first.order().cmp(&second.order()));
        entries
    }

    pub(crate) fn is_locked(self, app_access: &AppAccessPolicy) -> bool {
        self.access(app_access) == AppAccess::Locked
    }

    fn access(self, app_access: &AppAccessPolicy) -> AppAccess {
        match self.target().app() {
            ShellApp::Included(_) => AppAccess::Shown,
            ShellApp::Hosted(hosted) => app_access.access_of(&hosted),
        }
    }

    pub(crate) const fn locked_part(self) -> Option<Part> {
        match self {
            Self::Included(_, _) => None,
            Self::Activity(place, _) => Some(Part::LockedActivity(place)),
            Self::Projected(place, _) => Some(Part::LockedProjected(place)),
            Self::TemplatedApp(place, _) => Some(Part::LockedTemplatedApp(place)),
        }
    }

    pub(crate) fn badge(self) -> Option<AppBadge> {
        badge_of(&self.app())
    }

    pub(crate) const fn badge_part(self) -> Option<Part> {
        match self {
            Self::TemplatedApp(place, _) => Some(Part::TemplatedAppBadge(place)),
            Self::Included(_, _) | Self::Activity(_, _) | Self::Projected(_, _) => None,
        }
    }

    pub(crate) fn owned_name(self) -> Cow<'static, str> {
        match self {
            Self::Included(_, app) => Cow::Borrowed(app.name),
            Self::Activity(_, activity) => Cow::Owned(activity.label.clone()),
            Self::Projected(_, app) => Cow::Owned(app.label.clone()),
            Self::TemplatedApp(_, app) => Cow::Owned(app.label.clone()),
        }
    }

    pub(crate) fn matches_target(self, target: &LaunchTarget) -> bool {
        match (self, target) {
            (Self::Included(id, _), LaunchTarget::Included(other)) => id == *other,
            (Self::Activity(_, activity), LaunchTarget::Activity(other)) => activity.name == *other,
            (Self::Projected(_, app), LaunchTarget::Projected(other)) => app.provider == *other,
            (Self::TemplatedApp(_, app), LaunchTarget::TemplatedApp(other)) => app.id == *other,
            _ => false,
        }
    }

    pub(crate) fn matches_app(self, app: &ShellApp) -> bool {
        match (self, app) {
            (Self::Included(id, _), ShellApp::Included(other)) => id == *other,
            (Self::Activity(_, activity), ShellApp::Hosted(HostedApp::Activity(other))) => {
                activity.name == *other
            }
            (Self::Projected(_, app), ShellApp::Hosted(HostedApp::Projected(other))) => {
                app.provider == *other
            }
            (Self::TemplatedApp(_, app), ShellApp::Hosted(HostedApp::TemplatedApp(other))) => {
                app.id == *other
            }
            _ => false,
        }
    }

    pub(crate) fn app(self) -> ShellApp {
        match self {
            Self::Included(id, _) => ShellApp::Included(id),
            Self::Activity(_, activity) => {
                ShellApp::Hosted(HostedApp::Activity(activity.name.clone()))
            }
            Self::Projected(_, app) => ShellApp::Hosted(HostedApp::Projected(app.provider.clone())),
            Self::TemplatedApp(_, app) => ShellApp::Hosted(HostedApp::TemplatedApp(app.id.clone())),
        }
    }

    pub(crate) fn face(self) -> AppFace<'a> {
        match self {
            Self::Included(_, app) => AppFace::Glyph(app.icon),
            Self::Activity(_, activity) => activity
                .icon
                .as_ref()
                .map_or(AppFace::Blank, AppFace::Picture),
            Self::Projected(_, app) => app.icon.as_ref().map_or(AppFace::Blank, AppFace::Picture),
            Self::TemplatedApp(_, app) => {
                app.icon.as_ref().map_or(AppFace::Blank, AppFace::Picture)
            }
        }
    }

    pub(crate) const fn part(self) -> Part {
        match self {
            Self::Included(id, _) => Part::App(id),
            Self::Activity(place, _) => Part::Activity(place),
            Self::Projected(place, _) => Part::Projected(place),
            Self::TemplatedApp(place, _) => Part::TemplatedApp(place),
        }
    }

    pub(crate) fn target(self) -> LaunchTarget {
        match self {
            Self::Included(id, _) => LaunchTarget::Included(id),
            Self::Activity(_, activity) => LaunchTarget::Activity(activity.name.clone()),
            Self::Projected(_, app) => LaunchTarget::Projected(app.provider.clone()),
            Self::TemplatedApp(_, app) => LaunchTarget::TemplatedApp(app.id.clone()),
        }
    }

    fn order(self) -> (&'a str, u8, usize) {
        match self {
            Self::Included(id, app) => (app.name, EntryKind::Included.rank(), id.place()),
            Self::Activity(place, activity) => {
                (&activity.label, EntryKind::Activity.rank(), place.place())
            }
            Self::Projected(place, app) => (&app.label, EntryKind::Projected.rank(), place.place()),
            Self::TemplatedApp(place, app) => {
                (&app.label, EntryKind::TemplatedApp.rank(), place.place())
            }
        }
    }
}

#[derive(Clone, Copy)]
enum EntryKind {
    Included,
    Activity,
    Projected,
    TemplatedApp,
}

impl EntryKind {
    const fn rank(self) -> u8 {
        match self {
            Self::Included => 0,
            Self::Activity => 1,
            Self::Projected => 2,
            Self::TemplatedApp => 3,
        }
    }
}
