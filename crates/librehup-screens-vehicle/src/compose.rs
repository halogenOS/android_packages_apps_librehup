// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Axis, Deferred, Derived, Dp, Icon, Insets, Modifier, NodeRef, Rect, State, Ui,
};
use librehup_language::Language;
use librehup_screens_controls::motion::crossfading;
use librehup_screens_controls::{Taps, whole};
use librehup_screens_launcher::{
    AppId, AppMorph, Apps, LaunchableActivities, LaunchableTemplatedApps, Launcher, LauncherAction,
    LauncherIcons, LauncherMenu, ProjectedApps, launcher_presence,
};
use librehup_screens_taskbar::{
    ScreenEdge, ShownTrack, Taskbar, TaskbarAction, TaskbarFrame, TaskbarMenu, TaskbarMenuFrame,
    TaskbarSettings,
};
use librehup_screens_templated_apps::{ShellCover, TemplatedAppCardTap, TemplatedAppScreens};
use librehup_screens_theme::{PartThemes, Spacing, VehicleLook, VehicleTheme};
use librehup_screens_vehicle_home::{
    CardContents, CardFrames, CardPlace, FixedCardContent, FixedFrame, HomeRoom, PassengerSide,
    WindowContents, compose_backdrop, compose_card_frames, frame_cards,
};
use librehup_settings_core::{
    AppAccess, AppAccessPolicy, DeviceStatus, DisplaySettings, HourCycle, Side, TimeOfDay,
};
use librehup_shell_insets::{Edge, Layer};
use librehup_shell_model::{
    AppStack, CardId, HomeApp, HomeWindow, HostedApp, PageNumber, PageWindow, ProviderId, Shell,
    ShellWindow, WindowState,
};
use librehup_templated_apps::{TemplatedAppId, TemplatedAppInteraction};
use librehup_vehicle_apps::{DriverSide, MeasurementSystem, PageArea};

use crate::disc_growth::DiscGrowth;
use crate::home::HomeHolding;
use crate::included_cards::IncludedAppCards;
use crate::keyboard::VehicleKeyboard;
use crate::page_slides::PageSlides;
use crate::session_lock_gate::compose_session_lock_gate;
use crate::taps::{Launching, LockGate};
use crate::taskbar::{layer_dock, taskbar_dock};
use crate::templated_apps::{TemplatedAppCards, TemplatedAppInputs};
use crate::trampoline::TrampolineCandidate;
use crate::unlock_overlay::{PendingUnlockAction, UnlockOverlay};
use crate::video::{Projection, between};
use crate::windows::{hosted_page_frame, hosted_window};
use crate::{ShellApp, VehiclePart};

pub(crate) struct Screens {
    pub taskbar: Taskbar,
    pub launcher_icons: LauncherIcons,
    pub unlock_icon: &'static Icon,
    pub session_lock_icon: &'static Icon,
    pub apps: Apps,
    pub activities: LaunchableActivities,
    pub templated_apps: TemplatedAppScreens,
}

pub(crate) struct VehicleTaps {
    pub taskbar: Taps<TaskbarAction<HomeApp>>,
    pub launcher: Taps<LauncherAction>,
    pub templated_app_cards: Taps<TemplatedAppCardTap>,
    pub templated_apps: Taps<(TemplatedAppId, TemplatedAppInteraction)>,
    pub gate: LockGate,
    pub launching: Rc<Launching>,
}

impl VehicleTaps {
    fn templated_app(&self, app: &TemplatedAppId) -> Taps<TemplatedAppInteraction> {
        let app = app.clone();
        (self.templated_apps).wrapping(move |interaction| (app.clone(), interaction))
    }

    pub(crate) fn execute_unlocked(&self, action: PendingUnlockAction) {
        self.launching.execute_pending(action);
    }

    pub(crate) fn take_authorized_projected_open(&self, app: &ProviderId) -> bool {
        self.launching.take_authorized_projected_open(app)
    }

    pub(crate) fn clear_authorized_projected_opens(&self) {
        self.launching.clear_authorized_projected_opens();
    }
}

#[derive(Clone)]
pub(crate) struct Inputs {
    pub projection: State<Projection>,
    pub windows: State<WindowState<ShellApp>>,
    pub display: State<DisplaySettings>,
    pub reported_driver_side: State<Option<Side>>,
    pub reported_vehicle_shows_clock: State<bool>,
    pub device_hour_cycle: State<HourCycle>,
    pub time: State<TimeOfDay>,
    pub device: State<DeviceStatus>,
    pub now_playing: State<Option<ShownTrack>>,
    pub shell: State<Shell>,
    pub card_contents: State<CardContents>,
    pub window_contents: State<WindowContents>,
    pub look: State<VehicleLook>,
    pub units: MeasurementSystem,
    pub language: Language,
    pub homes: HomeHolding,
    pub projected_apps: State<ProjectedApps>,
    pub templated_apps: TemplatedAppInputs,
    pub launchable_templated_apps: Derived<LaunchableTemplatedApps>,
    pub launcher_menu: LauncherMenu,
    pub taskbar_menu: TaskbarMenu<HomeApp>,
    pub app_access: State<AppAccessPolicy>,
    pub unlock: UnlockOverlay,
    pub session_locked: State<bool>,
    pub trampoline: TrampolineCandidate,
}

impl Inputs {
    fn driver_side(&self) -> Side {
        let reported = self.reported_driver_side.get();
        self.display
            .with(|display| display.driver_side().side(reported))
    }

    pub(crate) fn apps_driver_side(&self) -> DriverSide {
        match self.driver_side() {
            Side::Left => DriverSide::Left,
            Side::Right => DriverSide::Right,
        }
    }

    pub(crate) fn screen_edge(&self) -> ScreenEdge {
        let edge = self.display.with(DisplaySettings::taskbar_edge);
        ScreenEdge::of(edge, self.driver_side())
    }

    pub(crate) fn taskbar_settings(&self) -> TaskbarSettings {
        let device = self.device_hour_cycle.get();
        let clock = self.display.with(DisplaySettings::clock_format);
        TaskbarSettings {
            edge: self.display.with(DisplaySettings::taskbar_edge),
            driver_side: self.driver_side(),
            hour_cycle: clock.hour_cycle(device),
            show_clock: !self.reported_vehicle_shows_clock.get(),
        }
    }

    pub(crate) fn card_place(&self) -> CardPlace {
        if self.homes.held_app().is_none() {
            return CardPlace::WholeRoom;
        }
        let passenger = match self.driver_side() {
            Side::Left => PassengerSide::Right,
            Side::Right => PassengerSide::Left,
        };
        let screen = self.projection.with(Projection::content_size);
        CardPlace::beside_home_app(screen, passenger)
    }

    pub(crate) fn card_area(&self) -> Rect {
        let content = self.projection.with(Projection::content);
        self.card_place()
            .area(content.inset(self.screen_edge().covered(layer_dock(Layer::Home))))
    }

    pub(crate) fn card_frames(&self, cards: OwnCards<'_>, spacing: &Spacing) -> CardFrames {
        let room = HomeRoom {
            size: self.card_area().size(),
            density: self.projection.with(Projection::density),
        };
        let shell = self.shell_with(cards);
        (self.card_contents).with(|contents| frame_cards(&shell, contents, room, spacing))
    }

    pub(crate) fn held_home(&self) -> Option<ShellApp> {
        self.homes
            .held_app()
            .and_then(|app| self.homes.shell_app(&app))
    }

    pub(crate) fn shown_cards(&self, cards: OwnCards<'_>) -> Vec<(ShellApp, CardId)> {
        let home = self.held_home();
        (self.shell_with(cards).visible_cards())
            .map(|card| (card_app(card, cards, home.as_ref()), card.clone()))
            .collect()
    }

    fn shell_with(&self, cards: OwnCards<'_>) -> Shell {
        let (app_cards, templated_app_cards) = cards;
        let home = self.held_home();
        let mut shell = (self.shell).with(|hosted| {
            templated_app_cards.shell_after(&app_cards.shell_after(hosted), home.as_ref())
        });
        let blocked: Vec<CardId> = self.app_access.with(|policy| {
            shell
                .visible_cards()
                .filter(|card| match card_app(card, cards, home.as_ref()) {
                    app @ ShellApp::Included(_) => home.as_ref() == Some(&app),
                    ShellApp::Hosted(hosted) => policy.access_of(&hosted) != AppAccess::Shown,
                })
                .cloned()
                .collect()
        });
        for card in &blocked {
            let Ok(()) = shell.remove_card(card) else {
                continue;
            };
        }
        shell
    }
}

fn card_app(
    card: &CardId,
    (app_cards, templated_app_cards): OwnCards<'_>,
    home: Option<&ShellApp>,
) -> ShellApp {
    match (
        app_cards.app_of(card),
        templated_app_cards.app_of(card, home),
    ) {
        (Some(app), _) => ShellApp::Included(app),
        (None, Some(app)) => ShellApp::Hosted(HostedApp::TemplatedApp(app)),
        (None, None) => ShellApp::Hosted(HostedApp::Projected(card.provider().clone())),
    }
}

pub(crate) type OwnCards<'a> = (&'a IncludedAppCards, &'a TemplatedAppCards);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum ShownLayer {
    Home,
    Cover,
    Launcher,
    SessionLockGate,
    Taskbar,
    Keyboard,
    UnlockOverlay,
}

pub(crate) struct Composition {
    pub screens: Rc<Screens>,
    pub page_slides: RefCell<PageSlides>,
    pub disc_growth: RefCell<DiscGrowth>,
    pub themes: Derived<PartThemes>,
    pub spacing: Derived<Spacing>,
    pub inputs: Inputs,
    pub card_frames: Derived<CardFrames>,
    pub app_cards: Rc<IncludedAppCards>,
    pub taps: Rc<VehicleTaps>,
    pub keyboard: Rc<VehicleKeyboard>,
    pub keyboard_node: NodeRef,
    pub taskbar_bounds: NodeRef,
}

impl Composition {
    pub(crate) fn compose(&self, ui: &mut Ui) {
        let projection = self.inputs.projection.get();
        let session_locked = self.inputs.session_locked.get();
        let windows = self.inputs.windows.get();
        let edge = self.inputs.screen_edge();
        let dock = taskbar_dock(&windows);
        let spacing = self.spacing.get();
        let home_dock = layer_dock(Layer::Home);
        let apps_dock = layer_dock(Layer::Apps);
        let home_area = PageArea {
            size: projection.content_size(),
            covered: edge.covered(home_dock),
            content: edge.content_insets(home_dock, spacing.gap, spacing.page),
            driver_side: self.inputs.apps_driver_side(),
            units: self.inputs.units,
        };
        let cover_area = PageArea {
            covered: edge.covered(apps_dock),
            content: edge.content_insets(apps_dock, spacing.gap, spacing.page),
            ..home_area
        };
        let keyboard_extra = self.keyboard_extra(cover_area.covered.bottom);
        let in_content = whole().insets(projection.content_margins());
        let driver_side = home_area.driver_side;
        ui.stack(whole().insets(projection.shown_margins()), |ui| {
            if session_locked {
                ui.key(
                    ShownLayer::SessionLockGate,
                    whole().transition(crossfading()),
                    |ui| {
                        compose_session_lock_gate(
                            ui,
                            &self.vehicle_theme(),
                            self.screens.session_lock_icon,
                            self.inputs.language,
                            &in_content,
                            edge,
                        );
                    },
                );
            } else {
                if windows.shows_home() && !windows.launcher_shown() {
                    ui.key(ShownLayer::Home, whole().transition(crossfading()), |ui| {
                        self.compose_home(ui, &projection, &windows, home_area);
                    });
                }
                self.compose_cover(
                    ui,
                    &projection,
                    &windows,
                    (cover_area, &in_content, &keyboard_extra),
                );
                if windows.launcher_shown() {
                    let presence = whole().transition(launcher_presence(driver_side));
                    ui.key(ShownLayer::Launcher, presence, |ui| {
                        self.compose_launcher(ui, &windows, (home_area, &in_content), edge);
                    });
                }
            }
            ui.key(ShownLayer::Taskbar, in_content.clone(), |ui| {
                ui.stack(whole().node_ref(&self.taskbar_bounds), |ui| {
                    compose_along_taskbar(
                        ui,
                        edge,
                        |ui| self.compose_taskbar(ui),
                        |ui| ui.space(Modifier::new()),
                    );
                    if !session_locked {
                        self.compose_taskbar_menu(ui);
                    }
                });
            });
            if !session_locked {
                ui.key(ShownLayer::Keyboard, in_content.clone(), |ui| {
                    let around = edge.keyboard_insets();
                    ui.stack(whole().insets(around), |ui| {
                        let panel = Modifier::new()
                            .node_ref(&self.keyboard_node)
                            .tag(VehiclePart::Keyboard.tag());
                        let room = projection.content().inset(around).size();
                        self.keyboard
                            .compose(ui, &self.vehicle_theme(), edge, dock, room, panel);
                    });
                });
                if let Some(pending) = self.inputs.unlock.current() {
                    ui.key(ShownLayer::UnlockOverlay, whole(), |ui| {
                        self.inputs.unlock.compose(
                            ui,
                            &self.vehicle_theme(),
                            self.screens.unlock_icon,
                            self.inputs.language,
                            &in_content,
                            &pending,
                        );
                    });
                }
            }
        });
    }

    fn keyboard_extra(&self, covered_bottom: Dp) -> Deferred<Dp> {
        self.keyboard_node
            .height()
            .map(move |height| (height - covered_bottom).max(Dp::ZERO))
    }

    fn compose_cover(
        &self,
        ui: &mut Ui,
        projection: &Projection,
        windows: &WindowState<ShellApp>,
        (area, in_content, keyboard_extra): (PageArea, &Modifier, &Deferred<Dp>),
    ) {
        let shown_app = windows.shown_stack().map(AppStack::app);
        let from_disc = (self.disc_growth.borrow_mut()).follow(shown_app, windows.launcher_shown());
        let Some(stack) = windows.shown_stack() else {
            self.page_slides.borrow_mut().forget();
            return;
        };
        let app = stack.app();
        let pages: Vec<PageNumber> = stack.pages_from_bottom().map(PageWindow::page).collect();
        let followed = (self.page_slides.borrow_mut()).follow(ui.motion(), app, &pages);
        let sliding = match followed {
            Ok(sliding) => sliding,
            Err(error) => return ui.fail(error),
        };
        let passthrough = stack.top().passthrough();
        let morph = whole().transition(AppMorph::transition());
        let page_room = projection.shown().size();
        ui.key(ShownLayer::Cover, whole().transition(crossfading()), |ui| {
            if passthrough {
                let frost = whole().tag(VehiclePart::Frost.tag());
                let frost_material = self.themes.with(|themes| themes.vehicle.frost());
                ui.stack(frost.material(frost_material, Dp::ZERO), |_| {});
            }
            ui.shared(AppMorph(app), morph, |ui| {
                if !passthrough {
                    self.compose_surface(ui, app);
                }
                let reveal = if from_disc {
                    whole().transition(AppMorph::content_reveal())
                } else {
                    whole()
                };
                ui.stack(reveal, |ui| {
                    for page in sliding {
                        let modifier = match page.modifier(page_room) {
                            Ok(modifier) => modifier,
                            Err(error) => return ui.fail(error),
                        };
                        ui.key(page.page, modifier, |ui| {
                            let shown = (app, page.page);
                            self.compose_page(
                                ui,
                                projection,
                                shown,
                                (area, in_content, keyboard_extra),
                            );
                            if let Some(shade) = page.shade() {
                                ui.space(shade);
                            }
                        });
                    }
                });
            });
        });
    }

    fn compose_surface(&self, ui: &mut Ui, app: &ShellApp) {
        let (screens, themes, app) = (Rc::clone(&self.screens), self.themes.clone(), app.clone());
        let surface = whole().tag(VehiclePart::Surface.tag());
        ui.scoped(VehiclePart::Surface, surface, move |ui| {
            let surface = themes.with(|themes| {
                let theme = match &app {
                    ShellApp::Included(app) => (screens.apps.get(*app))
                        .map_or(&themes.vehicle, |app| app.page.look().theme(themes)),
                    ShellApp::Hosted(_) => &themes.vehicle,
                };
                theme.colors.surface
            });
            ui.space(whole().background(surface));
        });
    }

    fn compose_page(
        &self,
        ui: &mut Ui,
        projection: &Projection,
        (app, page): (&ShellApp, PageNumber),
        (area, in_content, keyboard_extra): (PageArea, &Modifier, &Deferred<Dp>),
    ) {
        match app {
            ShellApp::Hosted(HostedApp::TemplatedApp(app)) => ui.stack(in_content.clone(), |ui| {
                let cover = ShellCover {
                    edges: area.covered,
                    keyboard_height: self.keyboard_node.height(),
                };
                self.compose_templated_app(ui, app, TemplatedAppShown::Screen(cover));
            }),
            ShellApp::Hosted(app) => {
                let window = ShellWindow::Page {
                    app: app.clone(),
                    page,
                };
                self.compose_hosted(ui, projection, window);
            }
            ShellApp::Included(app) => ui.stack(in_content.clone(), |ui| {
                ui.layout(Axis::Vertical, whole(), |ui| {
                    let page = Modifier::new().weight(1.0).fill_max_width();
                    ui.stack(page, |ui| self.compose_included(ui, *app, area));
                    let keyboard = Modifier::new().height(keyboard_extra.clone());
                    ui.spacer(Dp::ZERO, Dp::ZERO, keyboard);
                });
            }),
        }
    }

    fn compose_launcher(
        &self,
        ui: &mut Ui,
        windows: &WindowState<ShellApp>,
        (area, in_content): (PageArea, &Modifier),
        edge: ScreenEdge,
    ) {
        let theme = self.vehicle_theme();
        compose_backdrop(ui, &theme);
        let open_apps: Vec<ShellApp> = windows.open_apps_last_used_first().cloned().collect();
        let home_apps = self.inputs.homes.choice.with(|apps| apps.listed().to_vec());
        let app_below = windows.shown_stack().map(AppStack::app);
        let templated_apps = self.inputs.launchable_templated_apps.get();
        let app_access = self.inputs.app_access.get();
        self.inputs.projected_apps.with(|projected_apps| {
            let launcher = Launcher {
                theme: &theme,
                icons: &self.screens.launcher_icons,
                language: self.inputs.language,
                apps: &self.screens.apps,
                activities: &self.screens.activities,
                projected_apps,
                templated_apps: &templated_apps,
                app_access: &app_access,
                open_apps_last_used_first: &open_apps,
                app_below,
                home_apps: &home_apps,
                menu: &self.inputs.launcher_menu,
                taps: &self.taps.launcher,
            };
            ui.stack(in_content.clone(), |ui| {
                launcher.compose(ui, area.size, edge, area.driver_side);
            });
        });
    }

    fn vehicle_theme(&self) -> VehicleTheme {
        self.themes.with(|themes| themes.vehicle.clone())
    }

    fn compose_home(
        &self,
        ui: &mut Ui,
        projection: &Projection,
        windows: &WindowState<ShellApp>,
        area: PageArea,
    ) {
        let home_app = windows.home().map(HomeWindow::app);
        let home =
            (home_app.cloned()).and_then(|home| hosted_window(windows, ShellWindow::Home(home)));
        match (home, home_app) {
            (Some(home), _) => self.compose_hosted(ui, projection, home),
            (None, Some(ShellApp::Hosted(HostedApp::TemplatedApp(app)))) => {
                let beside = self.beside_cards(projection, area);
                let shown = if self.inputs.templated_apps.shows_map_on_home(app) {
                    TemplatedAppShown::Map(beside.covered)
                } else {
                    TemplatedAppShown::Screen(ShellCover {
                        edges: beside.covered,
                        keyboard_height: self.keyboard_node.height(),
                    })
                };
                ui.stack(whole().insets(projection.content_margins()), |ui| {
                    self.compose_templated_app(ui, app, shown);
                });
            }
            (None, Some(ShellApp::Included(app))) => {
                let beside = self.beside_cards(projection, area);
                ui.stack(whole().insets(projection.content_margins()), |ui| {
                    self.compose_included(ui, *app, beside);
                });
            }
            (None, _) => compose_backdrop(ui, &self.vehicle_theme()),
        }
        let cards = between(projection.shown(), self.inputs.card_area());
        ui.stack(whole().insets(cards), |ui| self.compose_cards(ui));
    }

    fn beside_cards(&self, projection: &Projection, area: PageArea) -> PageArea {
        if !self.has_visible_cards() {
            return area;
        }
        let (content, cards) = (projection.content(), self.inputs.card_area());
        let gap = self.spacing.with(|spacing| spacing.gap);
        let (mut covered, mut inset) = (area.covered, area.content);
        match self.inputs.card_place().edge() {
            Some(Edge::Left) => {
                let taken = cards.x + cards.width - content.x;
                covered.left = covered.left.max(taken);
                inset.left = inset.left.max(taken + gap);
            }
            Some(Edge::Right) => {
                let taken = content.x + content.width - cards.x;
                covered.right = covered.right.max(taken);
                inset.right = inset.right.max(taken + gap);
            }
            Some(Edge::Bottom) => {
                let taken = content.y + content.height - cards.y;
                covered.bottom = covered.bottom.max(taken);
                inset.bottom = inset.bottom.max(taken + gap);
            }
            Some(Edge::Top) | None => {}
        }
        PageArea {
            covered,
            content: inset,
            ..area
        }
    }

    fn has_visible_cards(&self) -> bool {
        self.card_frames
            .with(|frames| frames.iter().next().is_some())
    }

    fn compose_hosted(&self, ui: &mut Ui, projection: &Projection, window: ShellWindow<HostedApp>) {
        let content = (self.inputs.window_contents).with(|contents| contents.get(&window).cloned());
        match (content, hosted_page_frame(projection)) {
            (Some(content), Some(frame)) => self.compose_window(ui, window, content, frame),
            (None, _) | (_, None) => compose_backdrop(ui, &self.vehicle_theme()),
        }
    }

    fn compose_window(
        &self,
        ui: &mut Ui,
        window: ShellWindow<HostedApp>,
        content: Rc<dyn FixedCardContent>,
        frame: FixedFrame,
    ) {
        let themes = self.themes.clone();
        let tagged = whole().tag(window.to_string());
        ui.scoped(window, tagged, move |ui| {
            themes.with(|themes| content.compose(ui, &themes.vehicle, &frame));
        });
    }

    fn compose_templated_app(&self, ui: &mut Ui, app: &TemplatedAppId, shown: TemplatedAppShown) {
        let (screens, themes, inputs) = (
            Rc::clone(&self.screens),
            self.themes.clone(),
            self.inputs.clone(),
        );
        let taps = self.taps.templated_app(app);
        let part = shown.part();
        let (key, app) = ((part, app.clone()), app.clone());
        ui.scoped(key, whole().tag(part.tag()), move |ui| {
            let hour_cycle = inputs.taskbar_settings().hour_cycle;
            themes.with(|themes| {
                let drawn = (&screens.templated_apps, &themes.vehicle);
                let shown_as = (hour_cycle, &taps);
                match &shown {
                    TemplatedAppShown::Screen(cover) => {
                        inputs
                            .templated_apps
                            .compose(ui, drawn, &app, shown_as, cover);
                    }
                    TemplatedAppShown::Map(cover) => {
                        inputs
                            .templated_apps
                            .compose_map(ui, drawn, &app, shown_as, *cover);
                    }
                }
            });
        });
    }

    fn compose_included(&self, ui: &mut Ui, app: AppId, area: PageArea) {
        let (screens, themes) = (Rc::clone(&self.screens), self.themes.clone());
        let app_cards = Rc::clone(&self.app_cards);
        let page = whole().tag(VehiclePart::Page.tag());
        ui.scoped(VehiclePart::Page, page, move |ui| {
            if let Some(app) = screens.apps.get(app) {
                let card = app_cards.switch_of(app);
                let page = &app.page;
                themes.with(|themes| {
                    page.compose(ui, page.look().theme(themes), &area, card.as_ref());
                });
            }
        });
    }

    fn compose_taskbar(&self, ui: &mut Ui) {
        let (screens, taps) = (Rc::clone(&self.screens), Rc::clone(&self.taps));
        let (themes, inputs) = (self.themes.clone(), self.inputs.clone());
        let keyboard = Rc::clone(&self.keyboard);
        let tagged = Modifier::new().tag(VehiclePart::Taskbar.tag());
        ui.scoped(VehiclePart::Taskbar, tagged, move |ui| {
            let state = inputs.taskbar_state(&screens.activities, &screens.apps);
            let settings = inputs.taskbar_settings();
            let edge = inputs.screen_edge();
            let glass =
                match keyboard.island_glass(ui, edge, state.mode.dock(), state.mode.is_locked()) {
                    Ok(glass) => glass,
                    Err(error) => return ui.fail(error),
                };
            let taskbar = &screens.taskbar;
            themes.with(|themes| {
                taskbar.compose(
                    ui,
                    TaskbarFrame {
                        theme: &themes.vehicle,
                        state: &state,
                        menu: &inputs.taskbar_menu,
                        taps: &taps.taskbar,
                    },
                    settings,
                    glass,
                );
            });
        });
    }

    fn compose_taskbar_menu(&self, ui: &mut Ui) {
        const TASKBAR_MENU: &str = "taskbar menu";
        let (screens, taps) = (Rc::clone(&self.screens), Rc::clone(&self.taps));
        let (themes, inputs) = (self.themes.clone(), self.inputs.clone());
        let keyboard = Rc::clone(&self.keyboard);
        let bounds = self.taskbar_bounds.clone();
        ui.scoped(TASKBAR_MENU, whole(), move |ui| {
            if inputs.taskbar_menu.opened().is_none() {
                return;
            }
            if keyboard.is_shown() {
                inputs.taskbar_menu.close();
                return;
            }
            let home_slots = inputs.home_slots(&screens.activities, false);
            let taskbar = &screens.taskbar;
            themes.with(|themes| {
                taskbar.compose_menu(
                    ui,
                    TaskbarMenuFrame {
                        theme: &themes.vehicle,
                        home_slots: &home_slots,
                        menu: &inputs.taskbar_menu,
                        taps: &taps.taskbar,
                    },
                    &bounds,
                );
            });
        });
    }

    fn compose_cards(&self, ui: &mut Ui) {
        let (themes, inputs) = (self.themes.clone(), self.inputs.clone());
        let card_frames = self.card_frames.clone();
        let cards = whole().tag(VehiclePart::Cards.tag());
        ui.scoped(VehiclePart::Cards, cards, move |ui| {
            let along_driver_side = inputs.apps_driver_side().align();
            let place = inputs.card_place();
            let themes = themes.get();
            card_frames.with(|frames| {
                compose_card_frames(ui, &themes, frames, place, along_driver_side);
            });
        });
    }
}

fn compose_along_taskbar(
    ui: &mut Ui,
    edge: ScreenEdge,
    taskbar: impl FnOnce(&mut Ui),
    rest: impl FnOnce(&mut Ui),
) {
    match edge {
        ScreenEdge::Bottom => ui.layout(Axis::Vertical, whole(), |ui| {
            rest(ui);
            taskbar(ui);
        }),
        ScreenEdge::Left => ui.layout(Axis::Horizontal, whole(), |ui| {
            taskbar(ui);
            rest(ui);
        }),
        ScreenEdge::Right => ui.layout(Axis::Horizontal, whole(), |ui| {
            rest(ui);
            taskbar(ui);
        }),
    }
}

enum TemplatedAppShown {
    Screen(ShellCover),
    Map(Insets),
}

impl TemplatedAppShown {
    const fn part(&self) -> VehiclePart {
        match self {
            Self::Screen(_) => VehiclePart::TemplatedApp,
            Self::Map(_) => VehiclePart::TemplatedAppMap,
        }
    }
}
