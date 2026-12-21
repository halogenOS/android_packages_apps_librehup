// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_screens_controls::AppBadge;
use librehup_screens_launcher::{Apps, LaunchableActivities};
use librehup_screens_taskbar::{
    BackButton, HomeSlot, LauncherButton, SlotPresence, TaskbarDock, TaskbarMode, TaskbarState,
};
use librehup_shell_insets::Layer;
use librehup_shell_model::{BackAction, HomeApp, HostedApp, WindowState};

use crate::ShellApp;
use crate::compose::Inputs;
use crate::home::{self, DeviceApps};
use crate::words::Words;

impl Inputs {
    pub(crate) fn taskbar_state(
        &self,
        activities: &LaunchableActivities,
        apps: &Apps,
    ) -> TaskbarState<HomeApp> {
        let mode = if self.session_locked.get() {
            let words = Words::of(self.language);
            TaskbarMode::Locked {
                label: words.session_locked_bar_label.to_owned(),
            }
        } else {
            let (launcher, back, home_in_front, dock) = self.windows.with(|windows| {
                let launcher = launcher_button(windows);
                (
                    launcher,
                    self.back_button(windows, launcher, apps),
                    home_in_front(windows),
                    taskbar_dock(windows),
                )
            });
            TaskbarMode::Interactive {
                media: self.now_playing.get(),
                back,
                launcher,
                home_slots: self.home_slots(activities, home_in_front),
                dock,
            }
        };
        TaskbarState {
            time: self.time.get(),
            device: self.device.get(),
            mode,
        }
    }

    pub(crate) fn home_slots(
        &self,
        activities: &LaunchableActivities,
        home_in_front: bool,
    ) -> Vec<HomeSlot<HomeApp>> {
        let held = self.homes.held_app();
        let offering = self.homes.offering();
        let templated_apps = self.launchable_templated_apps.get();
        self.projected_apps.with(|projected_apps| {
            (offering.into_iter())
                .map(|app| {
                    let presence = match (held.as_ref() == Some(&app), home_in_front) {
                        (true, true) => SlotPresence::Focused,
                        (true, false) => SlotPresence::Covered,
                        (false, _) => SlotPresence::Away,
                    };
                    let device = DeviceApps {
                        activities,
                        projected_apps,
                        templated_apps: &templated_apps,
                    };
                    let (name, icon) = self.homes.identity(&app, &device);
                    let badge = match &app {
                        HomeApp::Hosted(HostedApp::TemplatedApp(_)) => Some(AppBadge::TemplatedApp),
                        HomeApp::Included(_)
                        | HomeApp::Hosted(HostedApp::Activity(_) | HostedApp::Projected(_)) => None,
                    };
                    HomeSlot {
                        app,
                        name,
                        icon,
                        badge,
                        presence,
                    }
                })
                .collect()
        })
    }

    fn back_button(
        &self,
        windows: &WindowState<ShellApp>,
        launcher: LauncherButton,
        apps: &Apps,
    ) -> BackButton {
        if launcher == LauncherButton::HideLauncher {
            return BackButton::Hidden;
        }
        match windows.back_action() {
            Some(BackAction::HideLauncher) => BackButton::Hidden,
            Some(_) => BackButton::Shown,
            None => match home::focused_home_app(windows) {
                Some(ShellApp::Hosted(HostedApp::TemplatedApp(app)))
                    if self.templated_apps.goes_back_on_home(&app) =>
                {
                    BackButton::Shown
                }
                Some(ShellApp::Included(app))
                    if apps.get(app).is_some_and(|app| app.page.can_go_back()) =>
                {
                    BackButton::Shown
                }
                Some(_) | None => BackButton::Hidden,
            },
        }
    }
}

fn launcher_button(windows: &WindowState<ShellApp>) -> LauncherButton {
    if windows.launcher_shown() {
        LauncherButton::HideLauncher
    } else if windows.cover().is_some() {
        LauncherButton::ShowHome
    } else {
        LauncherButton::ShowLauncher
    }
}

fn home_in_front(windows: &WindowState<ShellApp>) -> bool {
    !windows.launcher_shown() && windows.cover().is_none()
}

pub(crate) const fn layer_dock(layer: Layer) -> TaskbarDock {
    match layer {
        Layer::Apps => TaskbarDock::Docked,
        Layer::Vehicle | Layer::Home | Layer::Cards | Layer::Chrome | Layer::Keyboard => {
            TaskbarDock::Floating
        }
    }
}

pub(crate) fn taskbar_dock(windows: &WindowState<ShellApp>) -> TaskbarDock {
    if !windows.launcher_shown() && windows.cover().is_some() {
        layer_dock(Layer::Apps)
    } else {
        layer_dock(Layer::Home)
    }
}
