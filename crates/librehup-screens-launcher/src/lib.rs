// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod action;
mod activities;
mod apps;
mod disc;
mod entries;
mod hosted_identity;
mod icons;
mod launcher_menu;
mod menu;
mod metrics;
mod motion;
mod open_apps;
mod projected_apps;
mod shell_app;
mod templated_apps;
#[cfg(test)]
mod tests;
mod words;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Dp, Insets, Modifier, NodeRef, Role, ScrollState, Semantics, Size, Ui,
};
use librehup_language::Language;
use librehup_screens_controls::{
    MenuRun, PressActions, Taps, accessible_app_name, compose_holdable_button, compose_icon,
    compose_line, pill, state_layer, whole,
};
use librehup_screens_taskbar::{ScreenEdge, TaskbarDock};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::AppAccessPolicy;
use librehup_shell_model::HomeApp;
use librehup_vehicle_apps::DriverSide;
use num_traits::ToPrimitive;

pub use action::LauncherAction;
pub use activities::{ActivityPlace, LaunchableActivities, LaunchableActivity};
pub use apps::{AppId, Apps};
pub use entries::LaunchTarget;
pub use hosted_identity::HostedIdentity;
pub use icons::{LauncherIcons, LauncherIconsError};
pub use launcher_menu::LauncherMenu;
pub use menu::MenuEntry;
pub use motion::{AppMorph, launcher_presence};
pub use projected_apps::{ProjectedApp, ProjectedApps, ProjectedPlace};
pub use shell_app::ShellApp;
pub use templated_apps::{LaunchableTemplatedApp, LaunchableTemplatedApps, TemplatedAppPlace};

use disc::{AppDisc, badge_of, compose_app_disc};
use entries::Entry;
use launcher_menu::{MenuHeldByLauncher, MenuOrigin, OpenedMenu};
use menu::{MenuChoice, ShownMenu};
use metrics::{
    COLUMN, CORNERS, DISC_INSET, DISC_TO_NAME, LOCK_GLYPH, MARGIN, NAME_TO_ROW_END, ROW,
    TASKBAR_GAP,
};
use motion::{RowPlace, row_entrance};
use open_apps::OPEN_APPS_ROW;
use words::Words;

const LAUNCHER: &str = "launcher";
const HELD_MENU: &str = "held menu";
const HELD_NAME: &str = "held name";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Card,
    App(AppId),
    Activity(ActivityPlace),
    Projected(ProjectedPlace),
    TemplatedApp(TemplatedAppPlace),
    TemplatedAppBadge(TemplatedAppPlace),
    LockedActivity(ActivityPlace),
    LockedProjected(ProjectedPlace),
    LockedTemplatedApp(TemplatedAppPlace),
    Veil,
    Menu,
    MenuBadge,
    MenuEntry(MenuEntry),
    OpenApps,
    OpenApp { last_used: usize },
    OpenAppBadge { last_used: usize },
    CloseOpenApp { last_used: usize },
}

impl Part {
    #[must_use]
    pub fn tag(self) -> String {
        match self {
            Self::Card => "launcher-card".to_owned(),
            Self::App(id) => format!("launcher-app-{}", id.place()),
            Self::Activity(place) => format!("launcher-activity-{}", place.place()),
            Self::Projected(place) => format!("launcher-projected-{}", place.place()),
            Self::TemplatedApp(place) => format!("launcher-templated-app-{}", place.place()),
            Self::TemplatedAppBadge(place) => {
                format!("launcher-templated-app-badge-{}", place.place())
            }
            Self::LockedActivity(place) => format!("launcher-activity-locked-{}", place.place()),
            Self::LockedProjected(place) => format!("launcher-projected-locked-{}", place.place()),
            Self::LockedTemplatedApp(place) => {
                format!("launcher-templated-app-locked-{}", place.place())
            }
            Self::Veil => "launcher-veil".to_owned(),
            Self::Menu => "launcher-menu".to_owned(),
            Self::MenuBadge => "launcher-menu-badge".to_owned(),
            Self::MenuEntry(entry) => format!("launcher-menu-{}", entry.tag_name()),
            Self::OpenApps => "launcher-open-apps".to_owned(),
            Self::OpenApp { last_used } => format!("launcher-open-app-{last_used}"),
            Self::OpenAppBadge { last_used } => format!("launcher-open-app-badge-{last_used}"),
            Self::CloseOpenApp { last_used } => format!("launcher-close-open-app-{last_used}"),
        }
    }
}

pub struct Launcher<'a> {
    pub theme: &'a VehicleTheme,
    pub icons: &'a LauncherIcons,
    pub language: Language,
    pub apps: &'a Apps,
    pub activities: &'a LaunchableActivities,
    pub projected_apps: &'a ProjectedApps,
    pub templated_apps: &'a LaunchableTemplatedApps,
    pub app_access: &'a AppAccessPolicy,
    pub open_apps_last_used_first: &'a [ShellApp],
    pub app_below: Option<&'a ShellApp>,
    pub home_apps: &'a [HomeApp],
    pub menu: &'a LauncherMenu,
    pub taps: &'a Taps<LauncherAction>,
}

impl Launcher<'_> {
    pub fn compose(&self, ui: &mut Ui, size: Size, edge: ScreenEdge, driver_side: DriverSide) {
        let insets = edge.content_insets(TaskbarDock::Floating, TASKBAR_GAP, MARGIN);
        let open_apps = self.open_app_slots(size.width - insets.horizontal());
        let in_open_apps: Vec<&ShellApp> = open_apps.iter().map(|slot| slot.app).collect();
        let open_apps_height = if open_apps.is_empty() {
            Dp::ZERO
        } else {
            OPEN_APPS_ROW
        };
        let rows = rows_in(size.height - insets.vertical() - open_apps_height);
        let entries = Entry::listed(
            self.apps,
            self.activities,
            self.projected_apps,
            self.templated_apps,
            self.app_access,
        );
        let last_column_on_card = columns_in(size.width - insets.horizontal()).saturating_sub(1);
        let columns: Vec<_> = driver_side.left_to_right(
            (entries.chunks(rows).enumerate())
                .map(|(from_driver, entries)| {
                    (
                        (from_driver <= last_column_on_card).then_some(from_driver),
                        entries,
                    )
                })
                .collect(),
        );
        let columns_width: Dp = columns.iter().map(|_| COLUMN).sum();
        let scroll = ui
            .state(("columns", driver_side, columns.len()), || {
                scrolled_to_the_driver(driver_side, columns_width)
            })
            .peek();
        let list = Modifier::new().weight(1.0).semantics(Semantics {
            role: Some(Role::ScrollView),
            ..Semantics::default()
        });
        let (card, menu_disc) = (NodeRef::new(), NodeRef::new());
        let shown_card = whole()
            .tag(Part::Card.tag())
            .node_ref(&card)
            .material(self.theme.frost(), CORNERS)
            .clip(CORNERS)
            .align_items(driver_side.align());
        ui.key(LAUNCHER, whole().insets(insets), |ui| {
            let active_menu = self.active_menu(ui, &entries, &in_open_apps);
            let opened_menu = active_menu.as_ref().map(|active| &active.opened);
            ui.column(shown_card, |ui| {
                ui.scroll(scroll.clone(), list, |ui| {
                    for (index, (enters_as, entries)) in columns.into_iter().enumerate() {
                        let column = EntryColumn {
                            index,
                            entries,
                            enters_as,
                            rows,
                            driver_side,
                            scroll: &scroll,
                            opened_menu,
                            menu_disc: &menu_disc,
                            in_open_apps: &in_open_apps,
                        };
                        self.compose_column(ui, column);
                    }
                });
                if !open_apps.is_empty() {
                    self.compose_open_apps(ui, open_apps, driver_side, opened_menu, &menu_disc);
                }
            });
            if let Some(active) = active_menu {
                self.compose_opened_menu(ui, active, &menu_disc, &card);
            }
        });
    }

    fn active_menu(
        &self,
        ui: &mut Ui,
        entries: &[Entry<'_>],
        in_open_apps: &[&ShellApp],
    ) -> Option<ActiveMenu> {
        let opened = ui
            .state(HELD_MENU, || MenuHeldByLauncher::new(self.menu.clone()))
            .with(MenuHeldByLauncher::opened);
        let active = opened.and_then(|opened| {
            let present = match opened.origin {
                MenuOrigin::Board => entries
                    .iter()
                    .any(|entry| entry.matches_target(&opened.target)),
                MenuOrigin::OpenAppsRow => in_open_apps
                    .iter()
                    .any(|app| opened.target.matches_app(app)),
            };
            if !present {
                return None;
            }
            let choices = self.menu_of(&opened.target);
            (!choices.is_empty()).then_some(ActiveMenu { opened, choices })
        });
        if active.is_none() {
            self.menu.close();
        }
        active
    }

    fn compose_opened_menu(
        &self,
        ui: &mut Ui,
        active: ActiveMenu,
        menu_disc: &NodeRef,
        card: &NodeRef,
    ) {
        let app = active.opened.target.app();
        let run = match active.opened.origin {
            MenuOrigin::Board => MenuRun::FromDiscStart,
            MenuOrigin::OpenAppsRow => MenuRun::TowardMiddle,
        };
        let menu = ShownMenu {
            choices: active.choices,
            face: self.face_of_shell_app(&app),
            badge: self.icons.badge(badge_of(&app), Part::MenuBadge),
            disc: menu_disc,
            card,
            run,
        };
        self.compose_menu(ui, menu);
    }

    fn words(&self) -> &'static Words {
        Words::of(self.language)
    }

    fn compose_column(&self, ui: &mut Ui, column: EntryColumn<'_, '_>) {
        ui.column(Modifier::new().width(COLUMN).fill_max_height(), |ui| {
            for (row, &entry) in column.entries.iter().enumerate() {
                self.compose_entry(ui, entry, row, column);
            }
            for _ in column.entries.len()..column.rows {
                ui.space(Modifier::new());
            }
        });
    }

    fn compose_entry(
        &self,
        ui: &mut Ui,
        entry: Entry<'_>,
        row: usize,
        column: EntryColumn<'_, '_>,
    ) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let in_open_apps = column
            .in_open_apps
            .iter()
            .any(|open| entry.matches_app(open));
        let morph = (!in_open_apps && self.app_below.is_none_or(|below| !entry.matches_app(below)))
            .then(|| entry.app());
        let badge = entry.badge();
        let label = entry.owned_name();
        let mut target = Modifier::new()
            .tag(entry.part().tag())
            .fill_max_width()
            .weight(1.0)
            .then(state_layer(colors.on_surface, pill(ROW)));
        if badge.is_some() {
            target = target.accessible_name(accessible_app_name(label.as_ref(), badge));
        }
        if let Some(column_on_card) = column.enters_as {
            let place = RowPlace {
                column: column_on_card,
                row,
            };
            target = target.transition(row_entrance(place, column.driver_side));
        }
        let is_board_menu_target = column.opened_menu.is_some_and(|menu| {
            menu.origin == MenuOrigin::Board && entry.matches_target(&menu.target)
        });
        let line = whole()
            .insets(Insets {
                left: DISC_INSET,
                right: NAME_TO_ROW_END,
                ..Insets::default()
            })
            .align_items(Align::Center)
            .gap(DISC_TO_NAME);
        let launch_target = entry.target();
        let held_target = self.has_menu(&launch_target).then(|| launch_target.clone());
        let menu = self.menu.clone();
        let scroll = column.scroll.clone();
        let column_start: Dp = std::iter::repeat_n(COLUMN, column.index).sum();
        let column_end = column_start + COLUMN;
        let actions = PressActions {
            tap: self.taps.on(LauncherAction::Launch(launch_target)),
            hold: move || {
                if let Some(target) = &held_target {
                    scroll.reveal(column_start, column_end);
                    menu.open_for(target.clone());
                }
            },
        };
        compose_holdable_button(ui, target, actions, |ui, feedback| {
            ui.row(line, |ui| {
                compose_app_disc(
                    ui,
                    AppDisc {
                        face: entry.face(),
                        badge: entry
                            .badge_part()
                            .and_then(|part| self.icons.badge(badge, part)),
                        morph,
                        anchor: is_board_menu_target.then_some(column.menu_disc),
                    },
                    &colors,
                    feedback.clone(),
                );
                ui.scoped(HELD_NAME, Modifier::new().weight(1.0), move |ui| {
                    let highlighted = feedback.is_pressing() || is_board_menu_target;
                    let (font, color) = if highlighted {
                        (typography.app_name.selected(), colors.primary)
                    } else {
                        (typography.app_name, colors.on_surface)
                    };
                    compose_line(
                        ui,
                        label.as_ref(),
                        font,
                        color,
                        Modifier::new().fill_max_width(),
                    );
                });
                if entry.is_locked(self.app_access)
                    && let Some(locked_part) = entry.locked_part()
                {
                    compose_icon(
                        ui,
                        self.icons.locked,
                        LOCK_GLYPH,
                        colors.on_surface_variant,
                        Modifier::new().tag(locked_part.tag()),
                    );
                }
            });
        });
    }
}

struct ActiveMenu {
    opened: OpenedMenu,
    choices: Vec<MenuChoice>,
}

#[derive(Clone, Copy)]
struct EntryColumn<'a, 'b> {
    index: usize,
    entries: &'b [Entry<'a>],
    enters_as: Option<usize>,
    rows: usize,
    driver_side: DriverSide,
    scroll: &'b ScrollState,
    opened_menu: Option<&'b OpenedMenu>,
    menu_disc: &'b NodeRef,
    in_open_apps: &'b [&'a ShellApp],
}

fn scrolled_to_the_driver(driver_side: DriverSide, columns_width: Dp) -> ScrollState {
    let scroll = ScrollState::new(Axis::Horizontal);
    match driver_side {
        DriverSide::Left => {}
        DriverSide::Right => scroll.jump_to(columns_width),
    }
    scroll
}

fn columns_in(width: Dp) -> usize {
    (width.get() / COLUMN.get()).ceil().to_usize().unwrap_or(0)
}

fn rows_in(height: Dp) -> usize {
    (height.get() / ROW.get())
        .floor()
        .to_usize()
        .map_or(1, |rows| rows.max(1))
}
