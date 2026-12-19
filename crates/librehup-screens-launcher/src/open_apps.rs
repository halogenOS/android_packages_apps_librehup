// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Dp, Insets, Modifier, NodeRef, Role, Semantics, Ui};
use librehup_screens_controls::{
    PressActions, accessible_app_name, compose_centered, compose_holdable_button, compose_icon,
    pill, state_layer, whole,
};
use librehup_vehicle_apps::DriverSide;

use crate::action::LauncherAction;
use crate::disc::{AppDisc, AppFace, badge_of, compose_app_disc};
use crate::entries::LaunchTarget;
use crate::hosted_identity::HostedIdentity;
use crate::launcher_menu::{MenuOrigin, OpenedMenu};
use crate::metrics::{
    BETWEEN_OPEN_APPS, CLOSE_GLYPH, CLOSE_OPEN_APP, DISC_INSET, OPEN_APP, OPEN_APP_TO_CLOSE, ROW,
};
use crate::shell_app::ShellApp;
use crate::{Launcher, Part};

pub(crate) const OPEN_APPS_ROW: Dp = ROW;

struct ShownApp<'a> {
    name: Cow<'a, str>,
    face: AppFace<'a>,
}

pub(crate) struct OpenAppSlot<'a> {
    last_used: usize,
    pub app: &'a ShellApp,
    shown: ShownApp<'a>,
}

impl Launcher<'_> {
    pub(crate) fn open_app_slots(&self, width: Dp) -> Vec<OpenAppSlot<'_>> {
        let shown = (self.open_apps_last_used_first.iter())
            .filter(|app| {
                !matches!(
                    app,
                    ShellApp::Hosted(hosted) if self.app_access.is_hidden(hosted)
                )
            })
            .enumerate()
            .filter_map(|(last_used, app)| {
                let shown = self.shown_app(app)?;
                Some(OpenAppSlot {
                    last_used,
                    app,
                    shown,
                })
            });
        fitting_open_apps(shown, width - DISC_INSET * 2.0)
    }

    pub(crate) fn face_of_shell_app<'a>(&'a self, app: &'a ShellApp) -> AppFace<'a> {
        self.shown_app(app)
            .map_or(AppFace::Blank, |shown| shown.face)
    }

    pub(crate) fn compose_open_apps(
        &self,
        ui: &mut Ui,
        slots: Vec<OpenAppSlot<'_>>,
        driver_side: DriverSide,
        opened_menu: Option<&OpenedMenu>,
        menu_disc: &NodeRef,
    ) {
        let row = Modifier::new()
            .tag(Part::OpenApps.tag())
            .height(OPEN_APPS_ROW)
            .insets(Insets {
                left: DISC_INSET,
                right: DISC_INSET,
                ..Insets::default()
            })
            .align_items(Align::Center)
            .gap(BETWEEN_OPEN_APPS)
            .semantics(Semantics {
                role: Some(Role::List),
                name: Some(self.words().open_apps.to_owned()),
                ..Semantics::default()
            });
        ui.row(row, |ui| {
            for slot in driver_side.left_to_right(slots) {
                ui.key(slot.app, Modifier::new(), |ui| {
                    self.compose_open_app(ui, slot, opened_menu, menu_disc);
                });
            }
        });
    }

    fn compose_open_app(
        &self,
        ui: &mut Ui,
        slot: OpenAppSlot<'_>,
        opened_menu: Option<&OpenedMenu>,
        menu_disc: &NodeRef,
    ) {
        let OpenAppSlot {
            last_used,
            app,
            shown,
        } = slot;
        let colors = &self.theme.colors;
        let name = shown.name.into_owned();
        let badge = badge_of(app);
        let accessible = accessible_app_name(&name, badge);
        let close_name = self.words().close_app.with(&accessible);
        let switch = Modifier::new()
            .tag(Part::OpenApp { last_used }.tag())
            .size(OPEN_APP, OPEN_APP)
            .then(state_layer(colors.on_surface, pill(OPEN_APP)))
            .accessible_name(accessible);
        let close = Modifier::new()
            .tag(Part::CloseOpenApp { last_used }.tag())
            .size(CLOSE_OPEN_APP, CLOSE_OPEN_APP)
            .then(state_layer(colors.on_surface, pill(CLOSE_OPEN_APP)))
            .accessible_name(close_name);
        let row = Modifier::new()
            .height(OPEN_APPS_ROW)
            .align_items(Align::Center)
            .gap(OPEN_APP_TO_CLOSE);
        let held_target = self.has_menu_for_app(app).then(|| LaunchTarget::of(app));
        let is_menu_target = opened_menu.is_some_and(|menu| {
            menu.origin == MenuOrigin::OpenAppsRow && menu.target.matches_app(app)
        });
        let menu = self.menu.clone();
        ui.row(row, |ui| {
            let actions = PressActions {
                tap: self.taps.on(LauncherAction::ShowOpenApp(app.clone())),
                hold: move || {
                    if let Some(target) = &held_target {
                        menu.open_from_open_apps(target.clone());
                    }
                },
            };
            let badge = self.icons.badge(badge, Part::OpenAppBadge { last_used });
            compose_holdable_button(ui, switch, actions, |ui, feedback| {
                compose_centered(ui, whole(), |ui| {
                    compose_app_disc(
                        ui,
                        AppDisc {
                            face: shown.face,
                            badge,
                            morph: self.morph_of(app).cloned(),
                            anchor: is_menu_target.then_some(menu_disc),
                        },
                        colors,
                        feedback,
                    );
                });
            });
            let closing = self.taps.on(LauncherAction::CloseApp(app.clone()));
            ui.button(close, closing, |ui| {
                compose_centered(ui, whole(), |ui| {
                    let glyph = self.icons.close;
                    compose_icon(
                        ui,
                        glyph,
                        CLOSE_GLYPH,
                        colors.on_surface_variant,
                        Modifier::new(),
                    );
                });
            });
        });
    }

    fn shown_app<'a>(&'a self, app: &'a ShellApp) -> Option<ShownApp<'a>> {
        match app {
            ShellApp::Included(id) => self.apps.get(*id).map(|app| ShownApp {
                name: Cow::Borrowed(app.name),
                face: AppFace::Glyph(app.icon),
            }),
            ShellApp::Hosted(app) => {
                let identity = HostedIdentity::of(
                    app,
                    self.activities,
                    self.projected_apps,
                    self.templated_apps,
                );
                Some(ShownApp {
                    name: identity.name,
                    face: identity.icon.map_or(AppFace::Blank, AppFace::Picture),
                })
            }
        }
    }
}

fn fitting_open_apps<'a>(
    open: impl Iterator<Item = OpenAppSlot<'a>>,
    room: Dp,
) -> Vec<OpenAppSlot<'a>> {
    let width = OPEN_APP + OPEN_APP_TO_CLOSE + CLOSE_OPEN_APP;
    open.scan(Dp::ZERO - BETWEEN_OPEN_APPS, |row, slot| {
        *row = *row + BETWEEN_OPEN_APPS + width;
        Some((*row, slot))
    })
    .take_while(|(row, _)| *row <= room)
    .map(|(_, slot)| slot)
    .collect()
}
