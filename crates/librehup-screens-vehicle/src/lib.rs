// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod compose;
mod disc_growth;
mod home;
mod included_cards;
mod keyboard;
mod page_slides;
mod session_lock_gate;
mod taps;
mod taskbar;
mod templated_apps;
#[cfg(test)]
mod tests;
mod trampoline;
mod unlock_gate;
mod unlock_overlay;
mod video;
mod windows;
mod words;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;
use std::time::Duration;

use lavashell_core::prelude::{Derived, NodeRef, NumberError, State, StreamImage, Ui, Viewport};
use librehup_hosted_windows::ShownField;
use librehup_language::Language;
use librehup_media_core::TransportAction;
use librehup_projection_api::{ShellKey, UnlockKey, UnlockPromptState};
use librehup_screens_launcher::{
    Apps, LaunchTarget, LaunchableActivities, LaunchableActivity, LauncherIcons,
    LauncherIconsError, LauncherMenu, ProjectedApp, ProjectedApps,
};
use librehup_screens_taskbar::{ShownTrack, Taskbar, TaskbarAction, TaskbarError, TaskbarMenu};
use librehup_screens_templated_apps::{TemplateImages, TemplatedAppScreens};
use librehup_screens_theme::{PartThemes, Spacing, VehicleLook, VehicleTheme};
use librehup_screens_vehicle_home::{CardContents, CardFrames, WindowContents};
use librehup_settings_core::{
    AppAccess, AppAccessPolicy, DeviceStatus, HourCycle, KeyboardChange, KeyboardPosition,
    LayoutError, SettingsChange, SettingsSource, SettingsWatch, Side, TimeOfDay,
};
use librehup_shell_model::{
    ActivityName, CardError, CardId, HomeWindow, HostedApp, ProviderId, Shell, ShellWindow,
    WindowError, WindowRequest, WindowState,
};
use librehup_templated_apps::{TemplatedAppCatalog, TemplatedAppId, TemplatedAppInteraction};
use librehup_vehicle_apps::{
    AvailableHomeApp, CardsOnHomeChoice, HomeAppsChoice, MeasurementSystem, VehicleApp,
};

use compose::{Composition, Inputs, Screens, VehicleTaps};
use home::{DeviceApps, HomeHolding};
use included_cards::IncludedAppCards;
pub use keyboard::{FieldRequests, KeyboardError};
use keyboard::{PositionRequests, VehicleKeyboard};
pub use librehup_screens_launcher::ShellApp;
use taps::{TapCalls, show_activity, show_templated_app};
use templated_apps::{TemplatedAppCards, TemplatedAppInputs};
use trampoline::TrampolineCandidate;
use unlock_overlay::{PendingUnlockAction, UnlockOrigin, UnlockOverlay};
pub use video::Projection;
use windows::presence;
pub use windows::{HostedWindowFrame, HostedWindowFrames};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum VehiclePart {
    Cards,
    Taskbar,
    Page,
    Surface,
    Frost,
    Keyboard,
    TemplatedApp,
    TemplatedAppMap,
    UnlockScrim,
    UnlockCard,
    UnlockDotFirst,
    UnlockDotSecond,
    UnlockCancel,
    SessionLockGate,
    SessionLockCard,
    SessionLockIcon,
    SessionLockTitle,
    SessionLockBody,
}

impl VehiclePart {
    const fn tag(self) -> &'static str {
        match self {
            Self::Cards => "vehicle-cards",
            Self::Taskbar => "vehicle-taskbar",
            Self::Page => "vehicle-page",
            Self::Surface => "vehicle-surface",
            Self::Frost => "vehicle-frost",
            Self::Keyboard => "vehicle-keyboard",
            Self::TemplatedApp => "templated-app",
            Self::TemplatedAppMap => "templated-app-home-map",
            Self::UnlockScrim => "unlock-overlay-scrim",
            Self::UnlockCard => "unlock-overlay-card",
            Self::UnlockDotFirst => "unlock-overlay-dot-0",
            Self::UnlockDotSecond => "unlock-overlay-dot-1",
            Self::UnlockCancel => "unlock-overlay-cancel",
            Self::SessionLockGate => "session-lock-gate",
            Self::SessionLockCard => "session-lock-card",
            Self::SessionLockIcon => "session-lock-icon",
            Self::SessionLockTitle => "session-lock-title",
            Self::SessionLockBody => "session-lock-body",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceFormats {
    pub hour_cycle: HourCycle,
    pub units: MeasurementSystem,
    pub language: Language,
}

pub struct VehicleApps {
    pub apps: Vec<VehicleApp>,
    pub activities: Vec<LaunchableActivity>,
    pub templated_app_screens: TemplatedAppScreens,
    pub cards_on_home: CardsOnHomeChoice,
    pub home_apps: HomeAppsChoice,
    pub available_homes: State<Vec<AvailableHomeApp>>,
}

pub struct VehicleCalls {
    pub on_transport: Box<dyn Fn(TransportAction)>,
    pub on_back: Box<dyn Fn(ShellWindow<HostedApp>)>,
    pub on_open_now_playing: Box<dyn Fn()>,
    pub on_open_projected_app: Box<dyn Fn(ProviderId)>,
    pub on_templated_app: Box<dyn Fn(TemplatedAppId, TemplatedAppInteraction)>,
    pub on_open_templated_app: Box<dyn Fn(TemplatedAppId)>,
    pub on_field_request: FieldRequests,
    pub on_settings_refused: Box<dyn Fn(LayoutError)>,
    pub on_unlock_prompt: Box<dyn Fn(UnlockPromptState)>,
    pub on_discard_parked_activity: Box<dyn Fn(ActivityName)>,
}

struct SplitVehicleCalls {
    taps: TapCalls,
    on_field_request: FieldRequests,
    on_settings_refused: Box<dyn Fn(LayoutError)>,
    on_unlock_prompt: Box<dyn Fn(UnlockPromptState)>,
    on_discard_parked_activity: Box<dyn Fn(ActivityName)>,
}

impl VehicleCalls {
    fn split(self) -> SplitVehicleCalls {
        SplitVehicleCalls {
            taps: TapCalls {
                transport: self.on_transport,
                back: self.on_back,
                open_now_playing: self.on_open_now_playing,
                open_projected_app: self.on_open_projected_app,
                templated_app: Rc::from(self.on_templated_app),
                open_templated_app: Rc::from(self.on_open_templated_app),
            },
            on_field_request: self.on_field_request,
            on_settings_refused: self.on_settings_refused,
            on_unlock_prompt: self.on_unlock_prompt,
            on_discard_parked_activity: self.on_discard_parked_activity,
        }
    }
}

fn follow_settings(
    settings: &SettingsSource,
    inputs: &Inputs,
    keyboard: &Rc<VehicleKeyboard>,
) -> SettingsWatch {
    let (display, keyboard) = (inputs.display.clone(), Rc::clone(keyboard));
    settings.watch(move |settings| {
        display.set_if_changed(settings.display().clone());
        keyboard.choose(settings.keyboard().clone());
    })
}

fn available_homes_of(inputs: &Inputs, screens: &Rc<Screens>) -> Derived<Vec<AvailableHomeApp>> {
    let (homes, projected_apps, screens) = (
        inputs.homes.clone(),
        inputs.projected_apps.clone(),
        Rc::clone(screens),
    );
    let templated_apps = inputs.launchable_templated_apps.clone();
    Derived::new(move || {
        templated_apps.with(|templated_apps| {
            projected_apps.with(|projected_apps| {
                homes.available(&DeviceApps {
                    activities: &screens.activities,
                    projected_apps,
                    templated_apps,
                })
            })
        })
    })
}

fn home_card_frames(
    inputs: &Inputs,
    spacing: &Derived<Spacing>,
    (app_cards, templated_app_cards): &(Rc<IncludedAppCards>, Rc<TemplatedAppCards>),
) -> (Derived<CardFrames>, Derived<Vec<(ShellApp, CardId)>>) {
    let card_frames = {
        let (inputs, spacing) = (inputs.clone(), spacing.clone());
        let cards = (Rc::clone(app_cards), Rc::clone(templated_app_cards));
        Derived::new(move || {
            spacing.with(|spacing| inputs.card_frames((&cards.0, &cards.1), spacing))
        })
    };
    let shown_cards = {
        let inputs = inputs.clone();
        let cards = (Rc::clone(app_cards), Rc::clone(templated_app_cards));
        Derived::new(move || inputs.shown_cards((&cards.0, &cards.1)))
    };
    (card_frames, shown_cards)
}

fn keep_keyboard_positions(
    settings: &SettingsSource,
    refused: Box<dyn Fn(LayoutError)>,
) -> PositionRequests {
    let settings = settings.clone();
    Rc::new(move |position: KeyboardPosition| {
        let change = SettingsChange::Keyboard(KeyboardChange::Position(position));
        if let Err(refusal) = settings.change(change) {
            refused(refusal);
        }
    })
}

pub struct VehicleScreen {
    screens: Rc<Screens>,
    themes: Derived<PartThemes>,
    spacing: Derived<Spacing>,
    inputs: Inputs,
    card_frames: Derived<CardFrames>,
    shown_cards: Derived<Vec<(ShellApp, CardId)>>,
    app_cards: Rc<IncludedAppCards>,
    templated_app_cards: Rc<TemplatedAppCards>,
    taps: Rc<VehicleTaps>,
    keyboard: Rc<VehicleKeyboard>,
    available_homes: State<Vec<AvailableHomeApp>>,
    available: Derived<Vec<AvailableHomeApp>>,
    shown_templated_apps: Derived<BTreeSet<TemplatedAppId>>,
    _settings_watch: SettingsWatch,
}

impl VehicleScreen {
    /// # Errors
    /// Returns an error when the icons of the taskbar or of the launcher cannot be decoded or when
    /// two apps offer a card with the same id.
    pub fn new(
        projection: Projection,
        settings: &SettingsSource,
        apps: VehicleApps,
        device: DeviceFormats,
        time: TimeOfDay,
        look: VehicleLook,
        calls: VehicleCalls,
    ) -> Result<Self, VehicleScreenError> {
        let VehicleApps {
            apps,
            activities,
            templated_app_screens,
            cards_on_home,
            home_apps,
            available_homes,
        } = apps;
        let chosen = settings.current();
        let screen_height = projection.content_size().height;
        let templated_apps = TemplatedAppInputs::new();
        let app_access = State::new(AppAccessPolicy::default());
        let screens = build_screens(apps, activities, templated_app_screens.clone())?;
        let homes = HomeHolding::new(
            home_apps,
            templated_apps.clone(),
            &screens.activities,
            app_access.clone(),
            &screens.apps,
        );
        let split = calls.split();
        let inputs = Inputs {
            projection: State::new(projection),
            windows: State::new(WindowState::new()),
            display: State::new(chosen.display().clone()),
            reported_driver_side: State::new(None),
            reported_vehicle_shows_clock: State::new(false),
            device_hour_cycle: State::new(device.hour_cycle),
            time: State::new(time),
            device: State::new(DeviceStatus::default()),
            now_playing: State::new(None),
            shell: State::new(Shell::new()),
            card_contents: State::new(CardContents::default()),
            window_contents: State::new(WindowContents::default()),
            look: State::new(look),
            units: device.units,
            language: device.language,
            homes,
            projected_apps: State::new(ProjectedApps::default()),
            launchable_templated_apps: templated_apps.launchable(),
            templated_apps,
            launcher_menu: LauncherMenu::default(),
            taskbar_menu: TaskbarMenu::default(),
            app_access,
            unlock: UnlockOverlay::new(split.on_unlock_prompt),
            session_locked: State::new(false),
            trampoline: TrampolineCandidate::new(split.on_discard_parked_activity),
        };
        let app_cards = IncludedAppCards::new(&screens.apps, cards_on_home, &inputs)
            .map_err(VehicleScreenError::RepeatedAppCard)?;
        let app_cards = Rc::new(app_cards);
        let screens = Rc::new(screens);
        let keyboard = VehicleKeyboard::new(
            chosen.keyboard().clone(),
            device.language,
            screen_height,
            split.on_field_request,
            &keep_keyboard_positions(settings, split.on_settings_refused),
        )
        .map_err(VehicleScreenError::Keyboard)?;
        let keyboard = Rc::new(keyboard);
        let settings_watch = follow_settings(settings, &inputs, &keyboard);
        let taps = VehicleTaps::new(
            &inputs,
            Rc::clone(&screens),
            Rc::clone(&keyboard),
            split.taps,
        );
        let templated_app_cards =
            TemplatedAppCards::new(&templated_app_screens, &inputs, &taps.templated_app_cards)
                .map_err(VehicleScreenError::RepeatedAppCard)?;
        let templated_app_cards = Rc::new(templated_app_cards);
        let hosted_cards = CardContents::default();
        (inputs.card_contents)
            .set(templated_app_cards.contents_after(app_cards.contents_after(hosted_cards)));
        let available = available_homes_of(&inputs, &screens);
        let (themes, spacing) = derive_themes(&inputs.look);
        let cards = (Rc::clone(&app_cards), Rc::clone(&templated_app_cards));
        let (card_frames, shown_cards) = home_card_frames(&inputs, &spacing, &cards);
        let shown_templated_apps = shown_templated_apps_of(&inputs.windows, &inputs.session_locked);
        let vehicle = Self {
            screens,
            themes,
            spacing,
            inputs,
            card_frames,
            shown_cards,
            app_cards,
            templated_app_cards,
            taps: Rc::new(taps),
            keyboard,
            available_homes,
            available,
            shown_templated_apps,
            _settings_watch: settings_watch,
        };
        vehicle.follow_home();
        Ok(vehicle)
    }

    pub fn composition(&self) -> impl FnMut(&mut Ui) + 'static {
        let composition = Composition {
            screens: Rc::clone(&self.screens),
            page_slides: RefCell::default(),
            disc_growth: RefCell::default(),
            themes: self.themes.clone(),
            spacing: self.spacing.clone(),
            inputs: self.inputs.clone(),
            card_frames: self.card_frames.clone(),
            app_cards: Rc::clone(&self.app_cards),
            taps: Rc::clone(&self.taps),
            keyboard: Rc::clone(&self.keyboard),
            keyboard_node: NodeRef::new(),
            taskbar_bounds: NodeRef::new(),
        };
        move |ui| composition.compose(ui)
    }

    #[must_use]
    pub fn viewport(&self) -> Viewport {
        self.inputs.projection.get().viewport()
    }

    pub fn press_key(&self, key: ShellKey) {
        if self.inputs.session_locked.peek() {
            return;
        }
        match key {
            ShellKey::Back => {
                if self.inputs.unlock.dismiss_if_open() {
                    return;
                }
                if !self.keyboard.hide_shown() {
                    self.taps.taskbar.send(TaskbarAction::Back);
                }
            }
            ShellKey::NowPlaying => self.taps.taskbar.send(TaskbarAction::OpenMediaApp),
        }
    }

    pub fn set_session_locked(&self, locked: bool) {
        if locked {
            self.inputs.trampoline.discard();
            self.inputs.unlock.dismiss();
            self.inputs.launcher_menu.close();
            self.inputs.taskbar_menu.close();
            self.keyboard.hide();
            self.inputs.windows.update(WindowState::hide_launcher);
        }
        self.inputs.session_locked.set_if_changed(locked);
        self.follow_fields();
    }

    #[must_use]
    pub fn is_session_locked(&self) -> bool {
        self.inputs.session_locked.peek()
    }

    pub fn set_app_access(&self, policy: AppAccessPolicy) {
        let previous = self.inputs.app_access.peek();
        self.taps.clear_authorized_projected_opens();
        self.inputs.unlock.follow_policy(&policy);
        self.inputs.trampoline.discard_if(|activity| {
            let hosted = HostedApp::Activity(activity.clone());
            policy.is_hidden(&hosted) || policy.is_locked(&hosted)
        });
        let closing: Vec<ShellApp> = self.inputs.windows.peek_with(|windows| {
            windows
                .open_apps_last_used_first()
                .filter(|app| match app {
                    ShellApp::Included(_) => false,
                    ShellApp::Hosted(hosted) => {
                        policy.is_hidden(hosted)
                            || (policy.is_locked(hosted) && !previous.is_locked(hosted))
                    }
                })
                .cloned()
                .collect()
        });
        self.inputs.app_access.set_if_changed(policy);
        if !closing.is_empty() {
            self.inputs.windows.update(|windows| {
                for app in &closing {
                    windows.close_app(app);
                }
            });
        }
        self.follow_home();
        self.follow_cards();
        self.follow_fields();
    }

    #[must_use]
    pub fn press_unlock_key(&self, key: UnlockKey) -> bool {
        if self.inputs.session_locked.peek() {
            return false;
        }
        self.inputs.unlock.press_key(key)
    }

    pub fn advance(&self, passed: Duration) {
        if let Some(action) = self.inputs.unlock.advance(passed) {
            self.taps.execute_unlocked(action);
        }
    }

    #[must_use]
    pub fn next_advance(&self) -> Option<Duration> {
        self.inputs.unlock.confirmation_remaining()
    }

    pub fn open_projected_app(&self, provider: ProviderId) {
        if self.is_session_locked() {
            return;
        }
        self.inputs.trampoline.discard();
        let hosted = HostedApp::Projected(provider.clone());
        match self
            .inputs
            .app_access
            .peek_with(|policy| policy.access_of(&hosted))
        {
            AppAccess::Hidden => {}
            AppAccess::Locked => self.taps.gate.prompt(
                &hosted,
                PendingUnlockAction::Launch(LaunchTarget::Projected(provider)),
                UnlockOrigin::Direct,
            ),
            AppAccess::Shown => self
                .taps
                .launching
                .launch(LaunchTarget::Projected(provider)),
        }
    }

    pub fn set_projection(&self, projection: Projection) {
        self.inputs.projection.set_if_changed(projection);
    }

    pub fn follow_sources(&self) {
        self.screens
            .apps
            .iter()
            .for_each(|(_, app)| app.page.follow_sources());
        self.app_cards.follow_sources();
    }

    pub fn set_projected_apps(&self, apps: Vec<ProjectedApp>) {
        (self.inputs.projected_apps).set_if_changed(ProjectedApps::new(apps));
    }

    pub fn set_offered_homes(&self, offered: Vec<ProviderId>) {
        self.inputs.homes.projected.set_if_changed(offered);
        self.follow_home();
    }

    pub fn follow_home(&self) {
        self.inputs.homes.follow(&self.inputs.windows);
        self.available.with(|available| {
            if self.available_homes.peek_with(|shown| shown != available) {
                self.available_homes.set(available.clone());
            }
        });
    }

    #[must_use]
    pub fn apply_window_requests(
        &self,
        requests: Vec<WindowRequest<ProviderId>>,
    ) -> Vec<WindowError<ShellApp>> {
        if requests.is_empty() {
            return Vec::new();
        }
        let session_locked = self.is_session_locked();
        self.follow_cards();
        let mut allowed = Vec::with_capacity(requests.len());
        for request in requests {
            match request {
                WindowRequest::OpenApp { .. }
                | WindowRequest::OpenPage { .. }
                | WindowRequest::ShowLauncher
                | WindowRequest::ShowHome
                | WindowRequest::Press(_)
                | WindowRequest::BackDeclined(_)
                    if session_locked => {}
                WindowRequest::OpenApp { app, first_page } => {
                    let authorized = self.taps.take_authorized_projected_open(&app);
                    let access = self
                        .inputs
                        .app_access
                        .peek_with(|policy| policy.access_of_provider(&app));
                    match access {
                        AppAccess::Shown => {
                            allowed.push(WindowRequest::OpenApp { app, first_page });
                        }
                        AppAccess::Hidden => {}
                        AppAccess::Locked => {
                            if authorized {
                                allowed.push(WindowRequest::OpenApp { app, first_page });
                            } else {
                                let hosted = HostedApp::Projected(app.clone());
                                self.taps.gate.prompt(
                                    &hosted,
                                    PendingUnlockAction::ApplyOpenApp { app, first_page },
                                    UnlockOrigin::Direct,
                                );
                            }
                        }
                    }
                }
                other => allowed.push(other),
            }
        }
        if allowed.is_empty() {
            return Vec::new();
        }
        if allowed.iter().any(|request| {
            matches!(
                request,
                WindowRequest::OpenApp { .. }
                    | WindowRequest::OpenPage { .. }
                    | WindowRequest::ShowLauncher
                    | WindowRequest::ShowHome
                    | WindowRequest::Press(_)
            )
        }) {
            self.inputs.trampoline.discard();
        }
        let errors = self.inputs.windows.update(|windows| {
            (allowed.into_iter())
                .filter_map(|request| windows.apply(request.map_app(projected)).err())
                .collect()
        });
        if !self.inputs.windows.peek_with(WindowState::launcher_shown) {
            self.inputs.unlock.dismiss_launcher_origin();
        }
        errors
    }

    /// # Errors
    /// Returns why the shell refused to end the app.
    pub fn end_activity(&self, activity: ActivityName) -> Result<(), WindowError<ShellApp>> {
        let app = ShellApp::Hosted(HostedApp::Activity(activity.clone()));
        let was_active = self.inputs.windows.peek_with(|windows| {
            windows.home().map(HomeWindow::app) == Some(&app)
                || windows.open_apps_last_used_first().any(|open| open == &app)
        });
        let ended = self.end_app(app);
        if ended.is_ok() && was_active && !self.is_session_locked() {
            self.inputs.trampoline.arm(activity);
        }
        ended
    }

    pub fn activity_foregrounded(&self, activity: ActivityName, top_package: &str) {
        if self.is_session_locked() || self.inputs.unlock.is_open() {
            self.inputs
                .trampoline
                .discard_if(|candidate| candidate == &activity);
            return;
        }
        if !self.inputs.trampoline.is_candidate(&activity) {
            return;
        }
        let same_package = top_package == activity.package();
        let hosted = HostedApp::Activity(activity);
        let allowed = self.inputs.app_access.peek_with(|policy| {
            !policy.is_hidden(&hosted)
                && (same_package
                    || policy.effective_package_access(top_package) == AppAccess::Shown)
        });
        if !allowed {
            self.inputs.trampoline.discard();
            return;
        }
        self.inputs.trampoline.consume();
        let app = ShellApp::Hosted(hosted);
        self.inputs
            .windows
            .update(|windows| show_activity(windows, app));
        if !self.inputs.windows.peek_with(WindowState::launcher_shown) {
            self.inputs.unlock.dismiss_launcher_origin();
        }
    }

    pub fn open_templated_app(&self, app: TemplatedAppId) {
        if self.is_session_locked() {
            return;
        }
        self.inputs.trampoline.discard();
        let hosted = HostedApp::TemplatedApp(app.clone());
        match self
            .inputs
            .app_access
            .peek_with(|policy| policy.access_of(&hosted))
        {
            AppAccess::Hidden => return,
            AppAccess::Locked => {
                self.taps.gate.prompt(
                    &hosted,
                    PendingUnlockAction::OpenTemplatedApp(app),
                    UnlockOrigin::Direct,
                );
                return;
            }
            AppAccess::Shown => {}
        }
        let app = ShellApp::Hosted(hosted);
        self.inputs
            .windows
            .update(|windows| show_templated_app(windows, app));
        if !self.inputs.windows.peek_with(WindowState::launcher_shown) {
            self.inputs.unlock.dismiss_launcher_origin();
        }
    }

    /// # Errors
    /// Returns why the shell refused to end the app.
    pub fn end_templated_app(&self, app: TemplatedAppId) -> Result<(), WindowError<ShellApp>> {
        self.end_app(ShellApp::Hosted(HostedApp::TemplatedApp(app)))
    }

    #[must_use]
    pub fn shown_templated_apps(&self) -> Derived<BTreeSet<TemplatedAppId>> {
        self.shown_templated_apps.clone()
    }

    fn end_app(&self, app: ShellApp) -> Result<(), WindowError<ShellApp>> {
        self.inputs.windows.update(|windows| {
            if windows.home().map(HomeWindow::app) == Some(&app) {
                windows.end_home();
            }
            windows.apply(WindowRequest::AppEnded(app))
        })
    }

    pub fn presser(
        &self,
    ) -> impl Fn(&ShellWindow<HostedApp>) -> Result<(), WindowError<ShellApp>> + 'static {
        let (windows, trampoline) = (self.inputs.windows.clone(), self.inputs.trampoline.clone());
        move |window| {
            trampoline.discard();
            let pressed = WindowRequest::Press(window.clone().map_app(ShellApp::Hosted));
            windows.update(|windows| windows.apply(pressed))
        }
    }

    pub fn set_window_contents(&self, contents: WindowContents) {
        self.inputs.window_contents.set(contents);
    }

    #[must_use]
    pub fn hosted_window_frames(&self) -> HostedWindowFrames {
        HostedWindowFrames::new(
            self.inputs.clone(),
            self.card_frames.clone(),
            Rc::clone(&self.keyboard),
        )
    }

    pub fn set_text_field(&self, window: ShellWindow<HostedApp>, field: Option<ShownField>) {
        self.keyboard.show_field(window, field);
        self.follow_fields();
    }

    /// # Errors
    /// Returns an error when the room of the keyboard is no length.
    pub fn follow_keyboard(&self) -> Result<(), NumberError> {
        let projection = self.inputs.projection.peek();
        self.keyboard.fit(projection.content_size().height)?;
        let margin = self.spacing.with(|spacing| spacing.page);
        self.keyboard
            .arrange(self.inputs.apps_driver_side(), margin)?;
        self.follow_fields();
        Ok(())
    }

    fn follow_fields(&self) {
        let windows = &self.inputs.windows;
        let hidden_by_overlay = self.inputs.unlock.is_open() || self.inputs.session_locked.peek();
        (self.keyboard).follow_fields(|window| {
            windows.peek_with(|windows| presence(windows, window, hidden_by_overlay))
        });
        if self.keyboard.has_active_field() {
            self.inputs.taskbar_menu.close();
        }
    }

    pub fn follow_cards(&self) {
        let changed = self.shown_cards.with(|shown| {
            self.inputs.windows.peek_with(|windows| {
                let open = (windows.cards().iter()).map(|card| (card.app(), card.card()));
                !open.eq(shown.iter().map(|(app, card)| (app, card)))
            })
        });
        if changed {
            let shown = self.shown_cards.get();
            self.inputs
                .windows
                .update(|windows| windows.set_cards(shown));
        }
    }

    pub fn set_reported_driver_side(&self, side: Option<Side>) {
        self.inputs.reported_driver_side.set_if_changed(side);
    }

    pub fn set_reported_vehicle_shows_clock(&self, shows_clock: bool) {
        self.inputs
            .reported_vehicle_shows_clock
            .set_if_changed(shows_clock);
    }

    pub fn set_device_hour_cycle(&self, hour_cycle: HourCycle) {
        self.inputs.device_hour_cycle.set_if_changed(hour_cycle);
    }

    pub fn set_time(&self, time: TimeOfDay) {
        self.inputs.time.set_if_changed(time);
    }

    pub fn set_device_status(&self, device: DeviceStatus) {
        self.inputs.device.set_if_changed(device);
    }

    pub fn set_now_playing(&self, now_playing: Option<ShownTrack>) {
        self.inputs.now_playing.set_if_changed(now_playing);
    }

    pub fn set_shell(&self, shell: Shell) {
        self.inputs.shell.set_if_changed(shell);
        self.follow_cards();
    }

    pub fn set_templated_apps(&self, catalog: TemplatedAppCatalog) {
        self.inputs.templated_apps.catalog.set_if_changed(catalog);
        self.follow_home();
        self.follow_cards();
    }

    pub fn set_templated_app_images(&self, images: TemplateImages) {
        self.inputs.templated_apps.images.set_if_changed(images);
    }

    pub fn set_templated_app_map_frame(&self, app: TemplatedAppId, frame: Option<StreamImage>) {
        self.inputs.templated_apps.map_frames.update(|frames| {
            frames.retain(|shown, _| *shown != app);
            frames.extend(frame.map(|frame| (app, frame)));
        });
    }

    pub fn set_card_contents(&self, contents: CardContents) {
        let contents = self.app_cards.contents_after(contents);
        (self.inputs.card_contents).set(self.templated_app_cards.contents_after(contents));
    }

    pub fn set_look(&self, look: VehicleLook) {
        self.inputs.look.set_if_changed(look);
    }

    #[must_use]
    pub fn theme(&self) -> VehicleTheme {
        self.themes.with(|themes| themes.vehicle.clone())
    }

    #[must_use]
    pub fn card_frames(&self) -> CardFrames {
        self.card_frames.get()
    }
}

fn derive_themes(look: &State<VehicleLook>) -> (Derived<PartThemes>, Derived<Spacing>) {
    let look = look.clone();
    let themes = Derived::new(move || look.with(VehicleLook::themes));
    let spacing = {
        let themes = themes.clone();
        Derived::new(move || themes.with(|themes| themes.vehicle.spacing))
    };
    (themes, spacing)
}

fn build_screens(
    apps: Vec<VehicleApp>,
    activities: Vec<LaunchableActivity>,
    templated_apps: TemplatedAppScreens,
) -> Result<Screens, VehicleScreenError> {
    Ok(Screens {
        taskbar: Taskbar::new().map_err(VehicleScreenError::Taskbar)?,
        launcher_icons: LauncherIcons::new().map_err(VehicleScreenError::LauncherIcons)?,
        unlock_icon: lavashell_lucide::LOCK
            .icon()
            .map_err(VehicleScreenError::UnlockIcon)?,
        session_lock_icon: lavashell_lucide::KEY_ROUND
            .icon()
            .map_err(VehicleScreenError::SessionLockIcon)?,
        apps: Apps::new(apps),
        activities: LaunchableActivities::new(activities),
        templated_apps,
    })
}

fn projected(provider: ProviderId) -> ShellApp {
    ShellApp::Hosted(HostedApp::Projected(provider))
}

#[derive(Debug)]
pub enum VehicleScreenError {
    Taskbar(TaskbarError),
    LauncherIcons(LauncherIconsError),
    UnlockIcon(lavashell_lucide::Error),
    SessionLockIcon(lavashell_lucide::Error),
    RepeatedAppCard(CardError),
    Keyboard(KeyboardError),
}

impl Display for VehicleScreenError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Taskbar(_) => {
                formatter.write_str("cannot build the taskbar of the vehicle screen")
            }
            Self::LauncherIcons(_) => {
                formatter.write_str("cannot build the launcher of the vehicle screen")
            }
            Self::UnlockIcon(_) => {
                formatter.write_str("cannot decode the unlock icon of the vehicle screen")
            }
            Self::SessionLockIcon(_) => {
                formatter.write_str("cannot decode the session lock icon of the vehicle screen")
            }
            Self::RepeatedAppCard(_) => {
                formatter.write_str("two apps of the vehicle screen offer a card with the same id")
            }
            Self::Keyboard(_) => {
                formatter.write_str("cannot build the keyboard of the vehicle screen")
            }
        }
    }
}

impl Error for VehicleScreenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Taskbar(error) => Some(error),
            Self::LauncherIcons(error) => Some(error),
            Self::UnlockIcon(error) | Self::SessionLockIcon(error) => Some(error),
            Self::RepeatedAppCard(error) => Some(error),
            Self::Keyboard(error) => Some(error),
        }
    }
}

fn shown_templated_apps_of(
    windows: &State<WindowState<ShellApp>>,
    session_locked: &State<bool>,
) -> Derived<BTreeSet<TemplatedAppId>> {
    let (windows, session_locked) = (windows.clone(), session_locked.clone());
    Derived::new(move || {
        if session_locked.get() {
            return BTreeSet::new();
        }
        windows.with(|windows| {
            let front = windows.cover().map(|cover| cover.window);
            let home = (windows.home())
                .filter(|_| windows.shows_home())
                .map(|home| ShellWindow::Home(home.app().clone()));
            front
                .into_iter()
                .chain(home)
                .filter_map(templated_app_of)
                .collect()
        })
    })
}

fn templated_app_of(window: ShellWindow<ShellApp>) -> Option<TemplatedAppId> {
    match window {
        ShellWindow::Home(ShellApp::Hosted(HostedApp::TemplatedApp(app)))
        | ShellWindow::Page {
            app: ShellApp::Hosted(HostedApp::TemplatedApp(app)),
            ..
        } => Some(app),
        ShellWindow::Home(_) | ShellWindow::Page { .. } | ShellWindow::Card(_) => None,
    }
}
