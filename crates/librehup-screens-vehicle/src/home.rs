// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::rc::Rc;

use lavashell_core::prelude::{Icon, State};
use librehup_screens_controls::AppFace;
use librehup_screens_launcher::{
    AppId, Apps, HostedIdentity, LaunchableActivities, LaunchableTemplatedApps, ProjectedApps,
};
use librehup_settings_core::{AppAccess, AppAccessPolicy};
use librehup_shell_model::{
    ActivityName, HomeApp, HomeWindow, HostedApp, IncludedAppKey, ProviderId, ShellWindow,
    WindowState,
};
use librehup_templated_apps::TemplatedAppId;
use librehup_vehicle_apps::{AvailableHomeApp, HomeAppsChoice};

use crate::ShellApp;
use crate::templated_apps::TemplatedAppInputs;

#[derive(Clone)]
pub(crate) struct HomeHolding {
    pub choice: HomeAppsChoice,
    pub projected: State<Vec<ProviderId>>,
    pub templated_apps: TemplatedAppInputs,
    pub activities: Rc<BTreeSet<ActivityName>>,
    pub app_access: State<AppAccessPolicy>,
    included: Rc<Vec<IncludedHome>>,
}

struct IncludedHome {
    key: IncludedAppKey,
    app: AppId,
    name: &'static str,
    glyph: &'static Icon,
}

struct Offering<'a> {
    projected: &'a [ProviderId],
    activities: &'a BTreeSet<ActivityName>,
    templated_apps: &'a [TemplatedAppId],
    included: &'a [IncludedHome],
    app_access: &'a AppAccessPolicy,
}

pub(crate) struct DeviceApps<'a> {
    pub activities: &'a LaunchableActivities,
    pub projected_apps: &'a ProjectedApps,
    pub templated_apps: &'a LaunchableTemplatedApps,
}

impl HomeHolding {
    pub(crate) fn new(
        choice: HomeAppsChoice,
        templated_apps: TemplatedAppInputs,
        activities: &LaunchableActivities,
        app_access: State<AppAccessPolicy>,
        apps: &Apps,
    ) -> Self {
        let included = (apps.homes())
            .map(|(app, key, listed)| IncludedHome {
                key: key.clone(),
                app,
                name: listed.name,
                glyph: listed.icon,
            })
            .collect();
        Self {
            choice,
            projected: State::new(Vec::new()),
            templated_apps,
            activities: Rc::new(
                (activities.iter())
                    .map(|(_, listed)| listed.name.clone())
                    .collect(),
            ),
            app_access,
            included: Rc::new(included),
        }
    }

    pub(crate) fn held_app(&self) -> Option<HomeApp> {
        self.with_offering(|offering| {
            self.choice
                .with(|apps| apps.shown(|app| offering.offers(app)).cloned())
        })
    }

    pub(crate) fn offering(&self) -> Vec<HomeApp> {
        self.with_offering(|offering| {
            self.choice.with(|apps| {
                (apps.listed().iter())
                    .filter(|app| offering.offers(app))
                    .cloned()
                    .collect()
            })
        })
    }

    pub(crate) fn shell_app(&self, app: &HomeApp) -> Option<ShellApp> {
        match app {
            HomeApp::Hosted(hosted) => Some(ShellApp::Hosted(hosted.clone())),
            HomeApp::Included(key) => (self.included.iter())
                .find(|included| included.key == *key)
                .map(|included| ShellApp::Included(included.app)),
        }
    }

    pub(crate) fn identity(
        &self,
        app: &HomeApp,
        device: &DeviceApps<'_>,
    ) -> (String, Option<AppFace>) {
        match app {
            HomeApp::Hosted(hosted) => {
                let identity = HostedIdentity::of(
                    hosted,
                    device.activities,
                    device.projected_apps,
                    device.templated_apps,
                );
                let face = identity.icon.cloned().map(AppFace::Picture);
                (identity.name.into_owned(), face)
            }
            HomeApp::Included(key) => (self.included.iter())
                .find(|included| included.key == *key)
                .map_or_else(
                    || (key.to_string(), None),
                    |included| {
                        (
                            included.name.to_owned(),
                            Some(AppFace::Glyph(included.glyph)),
                        )
                    },
                ),
        }
    }

    fn with_offering<T>(&self, read: impl FnOnce(&Offering<'_>) -> T) -> T {
        self.app_access.with(|app_access| {
            self.templated_apps.homes.with(|templated_apps| {
                self.projected.with(|projected| {
                    read(&Offering {
                        projected,
                        activities: &self.activities,
                        templated_apps,
                        included: &self.included,
                        app_access,
                    })
                })
            })
        })
    }

    pub(crate) fn available(&self, device: &DeviceApps<'_>) -> Vec<AvailableHomeApp> {
        self.with_offering(|offering| {
            self.choice.with(|apps| {
                let mut seen = Vec::new();
                let offered = (offering.projected.iter().cloned())
                    .map(|provider| HomeApp::Hosted(HostedApp::Projected(provider)))
                    .chain(
                        (offering.templated_apps.iter().cloned())
                            .map(|app| HomeApp::Hosted(HostedApp::TemplatedApp(app))),
                    )
                    .chain(
                        (offering.included.iter())
                            .map(|included| HomeApp::Included(included.key.clone())),
                    )
                    .chain((device.activities.iter()).map(|(_, listed)| {
                        HomeApp::Hosted(HostedApp::Activity(listed.name.clone()))
                    }));
                apps.listed()
                    .iter()
                    .chain(apps.removed())
                    .cloned()
                    .chain(offered)
                    .filter(|app| offering.offers(app))
                    .filter(|app| {
                        if seen.contains(app) {
                            false
                        } else {
                            seen.push(app.clone());
                            true
                        }
                    })
                    .map(|app| {
                        let (name, icon) = self.identity(&app, device);
                        AvailableHomeApp { app, name, icon }
                    })
                    .collect()
            })
        })
    }

    pub(crate) fn follow(&self, windows: &State<WindowState<ShellApp>>) {
        let held = self.held_app().and_then(|app| self.shell_app(&app));
        if !windows.peek_with(|windows| holds(windows, held.as_ref())) {
            windows.update(|windows| hold(windows, held));
        }
    }
}

impl Offering<'_> {
    fn offers(&self, app: &HomeApp) -> bool {
        match app {
            HomeApp::Included(key) => self.included.iter().any(|included| included.key == *key),
            HomeApp::Hosted(hosted) => {
                self.app_access.access_of(hosted) == AppAccess::Shown
                    && match hosted {
                        HostedApp::Projected(provider) => self.projected.contains(provider),
                        HostedApp::Activity(activity) => self.activities.contains(activity),
                        HostedApp::TemplatedApp(app) => self.templated_apps.contains(app),
                    }
            }
        }
    }
}

pub(crate) fn focused_home_app(windows: &WindowState<ShellApp>) -> Option<ShellApp> {
    if windows.back_action().is_some() {
        return None;
    }
    match windows.focus() {
        Some(ShellWindow::Home(app)) => Some(app),
        Some(ShellWindow::Card(_) | ShellWindow::Page { .. }) | None => None,
    }
}

pub(crate) fn holds(windows: &WindowState<ShellApp>, held: Option<&ShellApp>) -> bool {
    let running_or_ended = (windows.home().map(HomeWindow::app)).or_else(|| windows.ended_home());
    running_or_ended == held
}

pub(crate) fn hold(windows: &mut WindowState<ShellApp>, held: Option<ShellApp>) {
    match held {
        Some(app @ ShellApp::Hosted(HostedApp::Activity(_))) => {
            windows.close_app(&app);
            windows.set_home_handling_back(app);
        }
        Some(app @ (ShellApp::Hosted(HostedApp::TemplatedApp(_)) | ShellApp::Included(_))) => {
            windows.close_app(&app);
            windows.set_home(Some(app));
        }
        projected => windows.set_home(projected),
    }
}
