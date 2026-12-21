// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_core::prelude::{Derived, State};
use librehup_media_core::TransportAction;
use librehup_screens_controls::Taps;
use librehup_screens_launcher::{
    HostedIdentity, LaunchTarget, LaunchableTemplatedApps, LauncherAction, LauncherMenu,
    ProjectedApps,
};
use librehup_screens_taskbar::{LauncherButton, TaskbarAction, TaskbarMenu};
use librehup_screens_templated_apps::TemplatedAppCardTap;
use librehup_settings_core::{AppAccess, AppAccessPolicy};
use librehup_shell_model::{
    BackAction, HomeApp, HomeAppsChange, HostedApp, ProviderId, ShellWindow, WindowRequest,
    WindowState,
};
use librehup_templated_apps::{TemplatedAppId, TemplatedAppInteraction};
use librehup_vehicle_apps::HomeAppsChoice;

use crate::ShellApp;
use crate::compose::{Inputs, Screens, VehicleTaps};
use crate::home::{self, HomeHolding};
use crate::keyboard::VehicleKeyboard;
use crate::templated_apps::{TemplatedAppInputs, TemplatedAppInteractions};
use crate::trampoline::TrampolineCandidate;
use crate::unlock_overlay::{
    AuthorizedProjectedOpens, PendingUnlockAction, UnlockOrigin, UnlockOverlay,
};
use crate::windows::{ACTIVITY_PAGE, INCLUDED_PAGE, TEMPLATED_APP_PAGE, hosted_window};

pub(crate) struct TapCalls {
    pub transport: Box<dyn Fn(TransportAction)>,
    pub back: Box<dyn Fn(ShellWindow<HostedApp>)>,
    pub open_now_playing: Box<dyn Fn()>,
    pub open_projected_app: Box<dyn Fn(ProviderId)>,
    pub templated_app: TemplatedAppInteractions,
    pub open_templated_app: Rc<dyn Fn(TemplatedAppId)>,
}

pub(crate) struct Launching {
    windows: State<WindowState<ShellApp>>,
    homes: HomeHolding,
    open_projected_app: Box<dyn Fn(ProviderId)>,
    open_templated_app: Rc<dyn Fn(TemplatedAppId)>,
    authorized_projected_opens: AuthorizedProjectedOpens,
    trampoline: TrampolineCandidate,
}

impl VehicleTaps {
    pub(crate) fn new(
        inputs: &Inputs,
        screens: Rc<Screens>,
        keyboard: Rc<VehicleKeyboard>,
        calls: TapCalls,
    ) -> Self {
        let TapCalls {
            transport: on_transport,
            back: on_back,
            open_now_playing: on_open_now_playing,
            open_projected_app,
            templated_app: on_templated_app,
            open_templated_app,
        } = calls;
        let gate = LockGate {
            app_access: inputs.app_access.clone(),
            unlock: inputs.unlock.clone(),
            launcher_menu: inputs.launcher_menu.clone(),
            taskbar_menu: inputs.taskbar_menu.clone(),
            keyboard,
            screens: Rc::clone(&screens),
            projected_apps: inputs.projected_apps.clone(),
            templated_apps: inputs.launchable_templated_apps.clone(),
        };
        let back = BackRouting {
            windows: inputs.windows.clone(),
            launcher_menu: inputs.launcher_menu.clone(),
            taskbar_menu: inputs.taskbar_menu.clone(),
            unlock: inputs.unlock.clone(),
            screens,
            templated_apps: inputs.templated_apps.clone(),
            on_templated_app: Rc::clone(&on_templated_app),
            on_back,
        };
        let launching = Rc::new(Launching {
            windows: inputs.windows.clone(),
            homes: inputs.homes.clone(),
            open_projected_app,
            open_templated_app,
            authorized_projected_opens: inputs.unlock.authorized_projected_opens(),
            trampoline: inputs.trampoline.clone(),
        });
        let taskbar = taskbar_taps(
            inputs,
            gate.clone(),
            back,
            on_transport,
            on_open_now_playing,
        );
        let launcher = launcher_taps(
            inputs.windows.clone(),
            inputs.homes.choice.clone(),
            inputs.trampoline.clone(),
            gate.clone(),
            Rc::clone(&launching),
        );
        let interacts = Rc::clone(&on_templated_app);
        let card_opening = Rc::clone(&launching);
        let card_gate = gate.clone();
        let card_trampoline = inputs.trampoline.clone();
        let templated_app_cards = Taps::new(move |tap| match tap {
            TemplatedAppCardTap::Open(app) => {
                card_trampoline.discard();
                let hosted = HostedApp::TemplatedApp(app.clone());
                if card_gate.is_hidden(&hosted) {
                    return;
                }
                let target = LaunchTarget::TemplatedApp(app);
                if !card_gate.prompt_if_locked(
                    &hosted,
                    PendingUnlockAction::Launch(target.clone()),
                    UnlockOrigin::Direct,
                ) {
                    card_opening.launch(target);
                }
            }
            TemplatedAppCardTap::Interact { app, interaction } => interacts(app, interaction),
        });
        let templated_apps =
            Taps::new(move |(app, interaction)| on_templated_app(app, interaction));
        Self {
            taskbar,
            launcher,
            templated_app_cards,
            templated_apps,
            gate,
            launching,
        }
    }
}

fn taskbar_taps(
    inputs: &Inputs,
    gate: LockGate,
    back: BackRouting,
    on_transport: Box<dyn Fn(TransportAction)>,
    on_open_now_playing: Box<dyn Fn()>,
) -> Taps<TaskbarAction<HomeApp>> {
    let (windows, homes, unlock, taskbar_menu, trampoline) = (
        inputs.windows.clone(),
        inputs.homes.clone(),
        inputs.unlock.clone(),
        inputs.taskbar_menu.clone(),
        inputs.trampoline.clone(),
    );
    Taps::new(move |action| match action {
        TaskbarAction::Media(transport) => on_transport(transport),
        TaskbarAction::OpenMediaApp => on_open_now_playing(),
        TaskbarAction::Back => back.go_back(),
        TaskbarAction::Launcher(button) => {
            trampoline.discard();
            taskbar_menu.close();
            unlock.dismiss();
            windows.update(|windows| press(windows, button));
        }
        TaskbarAction::ShowHomeApp(HomeApp::Hosted(app)) => {
            trampoline.discard();
            if gate.is_hidden(&app) {
                return;
            }
            if !gate.prompt_if_locked(
                &app,
                PendingUnlockAction::ShowHomeApp(app.clone()),
                UnlockOrigin::Direct,
            ) {
                show_home_app(&homes, &windows, HomeApp::Hosted(app));
            }
        }
        TaskbarAction::ShowHomeApp(app @ HomeApp::Included(_)) => {
            trampoline.discard();
            show_home_app(&homes, &windows, app);
        }
        TaskbarAction::RemoveHomeApp(app) => {
            trampoline.discard();
            homes.choice.change(HomeAppsChange::Remove(app));
        }
    })
}

fn launcher_taps(
    windows: State<WindowState<ShellApp>>,
    homes: HomeAppsChoice,
    trampoline: TrampolineCandidate,
    gate: LockGate,
    opening: Rc<Launching>,
) -> Taps<LauncherAction> {
    Taps::new(move |action| match action {
        LauncherAction::Launch(target) => {
            trampoline.discard();
            let pending = PendingUnlockAction::Launch(target.clone());
            let blocked = pending.hosted_app().is_some_and(|hosted| {
                gate.is_hidden(&hosted)
                    || gate.prompt_if_locked(&hosted, pending, UnlockOrigin::Launcher)
            });
            if !blocked {
                opening.launch(target);
            }
        }
        LauncherAction::ShowOpenApp(app) => {
            trampoline.discard();
            let blocked = match &app {
                ShellApp::Hosted(hosted) => {
                    gate.is_hidden(hosted)
                        || gate.prompt_if_locked(
                            hosted,
                            PendingUnlockAction::ShowOpenApp(app.clone()),
                            UnlockOrigin::Launcher,
                        )
                }
                ShellApp::Included(_) => false,
            };
            if !blocked {
                windows.update(|windows| windows.show_open_app(&app));
            }
        }
        LauncherAction::CloseApp(app) => {
            trampoline.discard();
            windows.update(|windows| windows.close_app(&app));
        }
        LauncherAction::ChangeHome(change) => {
            trampoline.discard();
            let allowed = match &change {
                HomeAppsChange::Add(HomeApp::Hosted(app))
                | HomeAppsChange::Select(HomeApp::Hosted(app)) => gate.is_shown(app),
                HomeAppsChange::Add(HomeApp::Included(_))
                | HomeAppsChange::Select(HomeApp::Included(_))
                | HomeAppsChange::Remove(_)
                | HomeAppsChange::Hide
                | HomeAppsChange::Show
                | HomeAppsChange::ToggleHidden => true,
            };
            if allowed {
                homes.change(change);
            }
        }
    })
}

#[derive(Clone)]
pub(crate) struct LockGate {
    app_access: State<AppAccessPolicy>,
    unlock: UnlockOverlay,
    launcher_menu: LauncherMenu,
    taskbar_menu: TaskbarMenu<HomeApp>,
    keyboard: Rc<VehicleKeyboard>,
    screens: Rc<Screens>,
    projected_apps: State<ProjectedApps>,
    templated_apps: Derived<LaunchableTemplatedApps>,
}

impl LockGate {
    pub(crate) fn is_shown(&self, hosted: &HostedApp) -> bool {
        self.app_access
            .peek_with(|policy| policy.access_of(hosted) == AppAccess::Shown)
    }

    pub(crate) fn is_hidden(&self, hosted: &HostedApp) -> bool {
        self.app_access.peek_with(|policy| policy.is_hidden(hosted))
    }

    pub(crate) fn prompt(
        &self,
        hosted: &HostedApp,
        action: PendingUnlockAction,
        origin: UnlockOrigin,
    ) {
        let app_name = self.app_name(hosted);
        self.keyboard.hide();
        self.launcher_menu.close();
        self.taskbar_menu.close();
        self.unlock.open(action, app_name, origin);
    }

    pub(crate) fn prompt_if_locked(
        &self,
        hosted: &HostedApp,
        action: PendingUnlockAction,
        origin: UnlockOrigin,
    ) -> bool {
        if !self.app_access.peek_with(|policy| policy.is_locked(hosted)) {
            return false;
        }
        self.prompt(hosted, action, origin);
        true
    }

    fn app_name(&self, hosted: &HostedApp) -> String {
        let templated_apps = self.templated_apps.get();
        self.projected_apps.peek_with(|projected_apps| {
            HostedIdentity::of(
                hosted,
                &self.screens.activities,
                projected_apps,
                &templated_apps,
            )
            .name
            .into_owned()
        })
    }
}

struct BackRouting {
    windows: State<WindowState<ShellApp>>,
    launcher_menu: LauncherMenu,
    taskbar_menu: TaskbarMenu<HomeApp>,
    unlock: UnlockOverlay,
    screens: Rc<Screens>,
    templated_apps: TemplatedAppInputs,
    on_templated_app: TemplatedAppInteractions,
    on_back: Box<dyn Fn(ShellWindow<HostedApp>)>,
}

impl BackRouting {
    fn go_back(&self) {
        if self.unlock.dismiss_if_open() {
            return;
        }
        if self.taskbar_menu.is_open() {
            self.taskbar_menu.close();
            return;
        }
        if self.launcher_menu.is_open() && self.windows.peek_with(WindowState::launcher_shown) {
            self.launcher_menu.close();
            return;
        }
        if self.included_page_went_back() || self.templated_app_went_back() {
            return;
        }
        if let Some(BackAction::ToApp(window)) = self.windows.update(WindowState::go_back)
            && let Some(window) = self.windows.peek_with(|shown| hosted_window(shown, window))
        {
            (self.on_back)(window);
        }
    }
}

impl BackRouting {
    fn included_page_went_back(&self) -> bool {
        let app = match self.windows.peek_with(WindowState::back_action) {
            Some(
                BackAction::ClosePage(ShellWindow::Page {
                    app: ShellApp::Included(app),
                    ..
                })
                | BackAction::CloseApp(ShellWindow::Page {
                    app: ShellApp::Included(app),
                    ..
                }),
            ) => app,
            None => match self.windows.peek_with(home::focused_home_app) {
                Some(ShellApp::Included(app)) => app,
                Some(_) | None => return false,
            },
            Some(
                BackAction::HideLauncher
                | BackAction::ToApp(_)
                | BackAction::ClosePage(_)
                | BackAction::CloseApp(_),
            ) => return false,
        };
        (self.screens.apps.get(app)).is_some_and(|app| app.page.go_back())
    }
}

impl BackRouting {
    fn templated_app_went_back(&self) -> bool {
        let (app, within) = match self.windows.peek_with(WindowState::back_action) {
            Some(
                BackAction::ClosePage(ShellWindow::Page {
                    app: ShellApp::Hosted(HostedApp::TemplatedApp(app)),
                    ..
                })
                | BackAction::CloseApp(ShellWindow::Page {
                    app: ShellApp::Hosted(HostedApp::TemplatedApp(app)),
                    ..
                }),
            ) => {
                let within = self.templated_apps.goes_back_within(&app);
                (app, within)
            }
            None => match self.windows.peek_with(home::focused_home_app) {
                Some(ShellApp::Hosted(HostedApp::TemplatedApp(app))) => {
                    let within = self.templated_apps.goes_back_on_home(&app);
                    (app, within)
                }
                Some(_) | None => return false,
            },
            Some(
                BackAction::HideLauncher
                | BackAction::ToApp(_)
                | BackAction::ClosePage(_)
                | BackAction::CloseApp(_),
            ) => return false,
        };
        if within {
            (self.on_templated_app)(app, TemplatedAppInteraction::Back);
        }
        within
    }
}

fn press(windows: &mut WindowState<ShellApp>, button: LauncherButton) {
    match button {
        LauncherButton::ShowLauncher => windows.show_launcher(),
        LauncherButton::HideLauncher => windows.hide_launcher(),
        LauncherButton::ShowHome => windows.show_home(),
    }
}

fn show_home_app(homes: &HomeHolding, windows: &State<WindowState<ShellApp>>, app: HomeApp) {
    homes.choice.change(HomeAppsChange::Select(app));
    homes.follow(windows);
    windows.update(WindowState::show_home);
}

fn show_if_open(windows: &mut WindowState<ShellApp>, app: &ShellApp) -> bool {
    if home::holds(windows, Some(app)) {
        windows.restart_home();
        windows.show_home();
        true
    } else if windows.open_apps_last_used_first().any(|open| open == app) {
        windows.show_open_app(app);
        true
    } else {
        false
    }
}

fn has_page(windows: &WindowState<ShellApp>, app: &ShellApp) -> bool {
    windows.open_apps_last_used_first().any(|open| open == app)
}

fn runs_templated_app(windows: &WindowState<ShellApp>, app: &ShellApp) -> bool {
    has_page(windows, app) || home::holds(windows, Some(app))
}

pub(crate) fn show_activity(windows: &mut WindowState<ShellApp>, app: ShellApp) {
    if !show_if_open(windows, &app) {
        windows.open_app_handling_back(app, ACTIVITY_PAGE);
    }
}

pub(crate) fn show_templated_app(windows: &mut WindowState<ShellApp>, app: ShellApp) {
    if has_page(windows, &app) {
        windows.show_open_app(&app);
    } else {
        windows.open_app(app, TEMPLATED_APP_PAGE);
    }
}

impl Launching {
    pub(crate) fn take_authorized_projected_open(&self, app: &ProviderId) -> bool {
        self.authorized_projected_opens.take(app)
    }

    pub(crate) fn clear_authorized_projected_opens(&self) {
        self.authorized_projected_opens.clear();
    }

    pub(crate) fn execute_pending(&self, action: PendingUnlockAction) {
        self.trampoline.discard();
        match action {
            PendingUnlockAction::Launch(LaunchTarget::Projected(provider)) => {
                self.launch_projected(provider, true);
            }
            PendingUnlockAction::Launch(target) => self.launch(target),
            PendingUnlockAction::ShowOpenApp(app) => {
                self.windows.update(|windows| windows.show_open_app(&app));
            }
            PendingUnlockAction::ShowHomeApp(app) => {
                show_home_app(&self.homes, &self.windows, HomeApp::Hosted(app));
            }
            PendingUnlockAction::ApplyOpenApp { app, first_page } => {
                let request = WindowRequest::OpenApp {
                    app: ShellApp::Hosted(HostedApp::Projected(app)),
                    first_page,
                };
                drop(self.windows.update(|windows| windows.apply(request)));
            }
            PendingUnlockAction::OpenTemplatedApp(id) => {
                let app = ShellApp::Hosted(HostedApp::TemplatedApp(id));
                self.windows
                    .update(|windows| show_templated_app(windows, app));
            }
        }
    }

    pub(crate) fn launch(&self, target: LaunchTarget) {
        self.trampoline.discard();
        let windows = &self.windows;
        match target {
            LaunchTarget::Included(app) => {
                windows.update(|windows| windows.open_app(ShellApp::Included(app), INCLUDED_PAGE));
            }
            LaunchTarget::Activity(activity) => windows.update(|windows| {
                let app = ShellApp::Hosted(HostedApp::Activity(activity));
                show_activity(windows, app);
            }),
            LaunchTarget::Projected(provider) => self.launch_projected(provider, false),
            LaunchTarget::TemplatedApp(id) => {
                let app = ShellApp::Hosted(HostedApp::TemplatedApp(id.clone()));
                let running = windows.update(|windows| {
                    let running = runs_templated_app(windows, &app);
                    show_templated_app(windows, app);
                    running
                });
                if !running {
                    (self.open_templated_app)(id);
                }
            }
        }
    }

    fn launch_projected(&self, provider: ProviderId, authorized: bool) {
        let app = ShellApp::Hosted(HostedApp::Projected(provider.clone()));
        if !self.windows.update(|windows| show_if_open(windows, &app)) {
            if authorized {
                self.authorized_projected_opens.authorize(provider.clone());
            }
            (self.open_projected_app)(provider);
        }
    }
}
