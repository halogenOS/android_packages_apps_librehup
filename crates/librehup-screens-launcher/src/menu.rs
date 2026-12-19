// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Icon, Insets, Modifier, NodeRef, Ui};
use librehup_screens_controls::{
    AnchoredMenu, MenuRun, compose_anchored_menu, compose_icon, compose_line, pill, state_layer,
};
use librehup_settings_core::AppAccess;
use librehup_shell_model::{HomeApp, HomeAppsChange, HostedApp};

use crate::action::LauncherAction;
use crate::disc::{AppFace, ShownBadge, compose_static_disc};
use crate::entries::LaunchTarget;
use crate::icons::LauncherIcons;
use crate::metrics::{
    CORNERS, DISC, MENU_ENTRY, MENU_ENTRY_INSET, MENU_GLYPH, MENU_GLYPH_TO_LABEL, MENU_STYLE,
};
use crate::projected_apps::ProjectedApps;
use crate::shell_app::ShellApp;
use crate::templated_apps::LaunchableTemplatedApps;
use crate::words::Words;
use crate::{Launcher, Part};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuEntry {
    AddToHome,
    RemoveFromHome,
    Close,
}

impl MenuEntry {
    pub(crate) const fn tag_name(self) -> &'static str {
        match self {
            Self::AddToHome => "add-to-home",
            Self::RemoveFromHome => "remove-from-home",
            Self::Close => "close",
        }
    }

    const fn label(self, words: &Words) -> &'static str {
        match self {
            Self::AddToHome => words.add_to_home,
            Self::RemoveFromHome => words.remove_from_home,
            Self::Close => words.close,
        }
    }

    const fn icon(self, icons: &LauncherIcons) -> &'static Icon {
        match self {
            Self::AddToHome => icons.add_to_home,
            Self::RemoveFromHome => icons.remove_from_home,
            Self::Close => icons.close,
        }
    }
}

pub(crate) struct MenuChoice {
    entry: MenuEntry,
    action: LauncherAction,
}

fn can_be_home(
    app: &HostedApp,
    projected_apps: &ProjectedApps,
    templated_apps: &LaunchableTemplatedApps,
) -> bool {
    match app {
        HostedApp::Activity(_) => true,
        HostedApp::Projected(provider) => projected_apps
            .of(provider)
            .is_some_and(|app| app.offers_home),
        HostedApp::TemplatedApp(id) => templated_apps.of(id).is_some_and(|app| app.can_be_home),
    }
}

impl Launcher<'_> {
    fn home_app_of(&self, app: &ShellApp) -> Option<HomeApp> {
        match app {
            ShellApp::Included(id) => self.apps.get(*id)?.home.clone().map(HomeApp::Included),
            ShellApp::Hosted(hosted) => Some(HomeApp::Hosted(hosted.clone())),
        }
    }

    fn can_add_to_home(&self, app: &HomeApp) -> bool {
        match app {
            HomeApp::Included(_) => true,
            HomeApp::Hosted(hosted) => {
                can_be_home(hosted, self.projected_apps, self.templated_apps)
                    && self.app_access.access_of(hosted) == AppAccess::Shown
            }
        }
    }

    pub(crate) fn has_menu(&self, target: &LaunchTarget) -> bool {
        self.has_menu_for_app(&target.app())
    }

    pub(crate) fn has_menu_for_app(&self, app: &ShellApp) -> bool {
        let home = self.home_app_of(app);
        home.is_some_and(|home| self.home_apps.contains(&home) || self.can_add_to_home(&home))
            || self.open_apps_last_used_first.contains(app)
    }

    pub(crate) fn menu_of(&self, target: &LaunchTarget) -> Vec<MenuChoice> {
        let app = target.app();
        let home = self.home_app_of(&app).and_then(|home| {
            if self.home_apps.contains(&home) {
                Some(MenuChoice {
                    entry: MenuEntry::RemoveFromHome,
                    action: LauncherAction::ChangeHome(HomeAppsChange::Remove(home)),
                })
            } else {
                self.can_add_to_home(&home).then_some(MenuChoice {
                    entry: MenuEntry::AddToHome,
                    action: LauncherAction::ChangeHome(HomeAppsChange::Add(home)),
                })
            }
        });
        let close = (self.open_apps_last_used_first.contains(&app)).then_some(MenuChoice {
            entry: MenuEntry::Close,
            action: LauncherAction::CloseApp(app),
        });
        home.into_iter().chain(close).collect()
    }
}

pub(crate) struct ShownMenu<'a> {
    pub choices: Vec<MenuChoice>,
    pub face: AppFace<'a>,
    pub badge: Option<ShownBadge>,
    pub disc: &'a NodeRef,
    pub card: &'a NodeRef,
    pub run: MenuRun,
}

impl Launcher<'_> {
    pub(crate) fn compose_menu(&self, ui: &mut Ui, menu: ShownMenu<'_>) {
        let ShownMenu {
            choices,
            face,
            badge,
            disc,
            card,
            run,
        } = menu;
        let closing = self.menu.clone();
        let anchored = AnchoredMenu {
            theme: self.theme,
            disc,
            bounds: card,
            disc_diameter: DISC,
            run,
            style: MENU_STYLE,
            clip_corners: CORNERS,
            veil_tag: Part::Veil.tag(),
            veil_color: self.theme.colors.belt,
            plate_tag: Part::Menu.tag(),
        };
        compose_anchored_menu(
            ui,
            anchored,
            move || closing.close(),
            |ui| compose_static_disc(ui, face, badge, &self.theme.colors),
            |ui| {
                for choice in choices {
                    self.compose_choice(ui, choice);
                }
            },
        );
    }

    fn compose_choice(&self, ui: &mut Ui, choice: MenuChoice) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let MenuChoice { entry, action } = choice;
        let target = Modifier::new()
            .tag(Part::MenuEntry(entry).tag())
            .height(MENU_ENTRY)
            .then(state_layer(colors.on_surface, pill(MENU_ENTRY)));
        let mut act = self.taps.on(action);
        let open = self.menu.clone();
        let picked = move || {
            open.close();
            act();
        };
        let line = Modifier::new()
            .fill_max_height()
            .insets(Insets {
                left: MENU_ENTRY_INSET,
                right: MENU_ENTRY_INSET,
                ..Insets::default()
            })
            .align_items(Align::Center)
            .gap(MENU_GLYPH_TO_LABEL);
        ui.button(target, picked, |ui| {
            ui.row(line, |ui| {
                let icon = entry.icon(self.icons);
                compose_icon(ui, icon, MENU_GLYPH, colors.primary, Modifier::new());
                let label = entry.label(self.words());
                compose_line(
                    ui,
                    label,
                    typography.setting.selected(),
                    colors.on_surface,
                    Modifier::new(),
                );
            });
        });
    }
}
