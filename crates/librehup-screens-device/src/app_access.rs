// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;

use lavashell_components::{LazyItems, LazyLayout, LazyList, UiExt};
use lavashell_core::prelude::{
    Align, Capitalization, Color, Dp, FONT_ROLES, Image, ImageFit, Insets, Modifier, NonNegativeDp,
    Size, State, TextAction, TextFieldOptions, TextHints, TextPurpose, Ui, constant,
};
use librehup_screens_controls::{
    Taps, compose_centered, compose_icon, compose_line, compose_text, pill, whole,
};
use librehup_screens_theme::DeviceTheme;
use librehup_settings_core::{AppAccess, AppAccessKey, ManagedApp};

use crate::action::DeviceAction;
use crate::app_icons::ManagedAppIcons;
use crate::app_search::filter_managed_apps;
use crate::controls::{DiscButton, DiscFace, compose_disc_button};
use crate::copy;
use crate::icons::Icons;
use crate::part::Part;
use crate::state::{AppAccessStatus, DeviceState, ManagedAppsState};
use crate::words::Words;

const APP_ROW_CORNERS: Dp = Dp::new(16.0);
const APP_ROW_HORIZONTAL: Dp = Dp::new(10.0);
const APP_ROW_VERTICAL: Dp = Dp::new(4.0);
const APP_ROW_GAP: Dp = Dp::new(10.0);
const APP_ICON_SIZE: Dp = Dp::new(34.0);
const APP_ICON_CORNERS: Dp = Dp::new(10.0);
const APP_FALLBACK_ICON: Dp = Dp::new(18.0);
const APP_ACCESS_ICON: Dp = Dp::new(20.0);
const APPS_LIST_GAP: NonNegativeDp = constant!(NonNegativeDp::try_new(Dp::new(6.0)));
const SEARCH_HORIZONTAL: Dp = Dp::new(12.0);
const SEARCH_GAP: Dp = Dp::new(8.0);
const SEARCH_ICON: Dp = Dp::new(18.0);
const SEARCH_CLEAR_ICON: Dp = Dp::new(16.0);
const TOOLTIP_GAP: Dp = Dp::new(4.0);
const TOOLTIP_CORNERS: Dp = Dp::new(10.0);
const TOOLTIP_HORIZONTAL: Dp = Dp::new(10.0);
const TOOLTIP_VERTICAL: Dp = Dp::new(3.0);
const NOTICE_CORNERS: Dp = Dp::new(14.0);
const NOTICE_PADDING: Dp = Dp::new(12.0);
const NOTICE_ICON: Dp = Dp::new(18.0);
const NOTICE_GAP: Dp = Dp::new(10.0);

pub(crate) struct AppAccessSection<'a> {
    pub theme: &'a DeviceTheme,
    pub icons: &'a Icons,
    pub managed_app_icons: &'a RefCell<ManagedAppIcons>,
    pub taps: &'a Taps<DeviceAction>,
    pub words: &'static Words,
    pub search: State<String>,
    pub tooltip: State<Option<AppAccessKey>>,
}

pub(crate) fn compose_error_notice(
    ui: &mut Ui,
    theme: &DeviceTheme,
    message: &str,
    part: Option<Part>,
) {
    let (colors, typography) = (theme.colors, theme.typography);
    let mut banner = Modifier::new()
        .fill_max_width()
        .clip(NOTICE_CORNERS)
        .background(colors.error_container)
        .padding(NOTICE_PADDING);
    if let Some(part) = part {
        banner = banner.tag(part.tag());
    }
    ui.column(banner, |ui| {
        compose_text(
            ui,
            message,
            typography.body_medium,
            colors.on_error_container,
            Modifier::new().fill_max_width(),
        );
    });
}

impl AppAccessSection<'_> {
    pub(crate) fn compose(&self, ui: &mut Ui, state: &DeviceState) {
        match state.app_access_status {
            AppAccessStatus::Ready => {}
            AppAccessStatus::LoadFailed => {
                compose_error_notice(ui, self.theme, self.words.launcher_apps_load_failed, None);
                return;
            }
            AppAccessStatus::SaveFailed => {
                compose_error_notice(ui, self.theme, self.words.launcher_apps_save_failed, None);
            }
        }
        if state.app_access.lock_all() {
            self.compose_lock_all_banner(ui);
        }
        self.compose_managed_apps_list(ui, state);
    }

    fn compose_lock_all_banner(&self, ui: &mut Ui) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let banner = Modifier::new()
            .tag(Part::SettingsLockAllBanner.tag())
            .fill_max_width()
            .clip(NOTICE_CORNERS)
            .background(colors.primary_container)
            .padding(NOTICE_PADDING)
            .align_items(Align::Center)
            .gap(NOTICE_GAP);
        ui.row(banner, |ui| {
            compose_icon(
                ui,
                self.icons.info,
                NOTICE_ICON,
                colors.on_primary_container,
                Modifier::new(),
            );
            compose_text(
                ui,
                self.words.settings_lock_all_banner,
                typography.body_medium,
                colors.on_primary_container,
                Modifier::new().weight(1.0),
            );
        });
    }

    fn compose_managed_apps_list(&self, ui: &mut Ui, state: &DeviceState) {
        let (colors, typography, words) = (self.theme.colors, self.theme.typography, self.words);
        let apps = match &state.managed_apps {
            ManagedAppsState::Loading => {
                compose_text(
                    ui,
                    words.launcher_apps_loading,
                    typography.body_medium,
                    colors.on_surface_variant,
                    Modifier::new().fill_max_width(),
                );
                return;
            }
            ManagedAppsState::Failed => {
                compose_error_notice(ui, self.theme, words.launcher_apps_list_failed, None);
                return;
            }
            ManagedAppsState::Loaded(apps) if apps.is_empty() => {
                compose_text(
                    ui,
                    words.launcher_apps_empty,
                    typography.body_medium,
                    colors.on_surface_variant,
                    Modifier::new().fill_max_width(),
                );
                return;
            }
            ManagedAppsState::Loaded(apps) => apps,
        };

        self.managed_app_icons.borrow_mut().sync(apps);
        let scroll = ui
            .state("launcher-apps-list", LazyList::<AppAccessKey>::new)
            .get();
        let query = self.search.get();
        self.compose_search_bar(ui, &query, &scroll);

        let filtered = filter_managed_apps(apps, &query);
        if filtered.is_empty() {
            compose_text(
                ui,
                words.launcher_apps_search_empty,
                typography.body_medium,
                colors.on_surface_variant,
                Modifier::new().fill_max_width(),
            );
            return;
        }

        let active_tooltip = self.tooltip.get();
        let list = Modifier::new().fill_max_width().weight(1.0);
        let layout = LazyLayout::measured().gap(APPS_LIST_GAP);
        let items = LazyItems::rows(filtered.len(), |place| filtered[place].key.clone());
        ui.lazy_list(&scroll, layout, items, list, |ui, item| {
            if let Some(app) = filtered.get(item.index) {
                let current = state.app_access.rule(&app.key);
                let show_tooltip = active_tooltip.as_ref() == Some(&app.key);
                let icon = self.managed_app_icons.borrow().get(&app.key);
                self.compose_managed_app_row(ui, app, icon.as_ref(), current, show_tooltip);
            }
        });
    }

    fn compose_search_bar(&self, ui: &mut Ui, query: &str, scroll: &LazyList<AppAccessKey>) {
        let (colors, typography, words) = (self.theme.colors, self.theme.typography, self.words);
        let touch = self.theme.spacing.touch;
        let bar = Modifier::new()
            .fill_max_width()
            .min_size(Dp::ZERO, touch)
            .clip(pill(touch))
            .background(colors.surface_container_highest)
            .insets(Insets {
                top: Dp::ZERO,
                right: if query.is_empty() {
                    SEARCH_HORIZONTAL
                } else {
                    Dp::ZERO
                },
                bottom: Dp::ZERO,
                left: SEARCH_HORIZONTAL,
            })
            .align_items(Align::Center)
            .gap(SEARCH_GAP);
        ui.row(bar, |ui| {
            compose_icon(
                ui,
                self.icons.search,
                SEARCH_ICON,
                colors.on_surface_variant,
                Modifier::new(),
            );
            let fonts = ui.local(&FONT_ROLES);
            let style = typography.body_medium.style(colors.on_surface, &fonts);
            let options = TextFieldOptions {
                placeholder: words.launcher_apps_search_placeholder.to_owned(),
                hints: TextHints {
                    action: Some(TextAction::Search),
                    purpose: TextPurpose::Text,
                    capitalization: Capitalization::None,
                },
            };
            let field = Modifier::new()
                .tag(Part::LauncherAppsSearch.tag())
                .weight(1.0)
                .height(touch)
                .accessible_name(words.launcher_apps_search_placeholder)
                .text_style(style);
            let search = self.search.clone();
            let tooltip = self.tooltip.clone();
            let list_scroll = scroll.scroll.clone();
            ui.text_field(query, options, field, move |typed| {
                search.set(typed);
                tooltip.set_if_changed(None);
                list_scroll.jump_to(Dp::ZERO);
            });
            if !query.is_empty() {
                let clear_search = self.search.clone();
                let clear_tooltip = self.tooltip.clone();
                let clear_scroll = scroll.scroll.clone();
                compose_disc_button(
                    ui,
                    DiscButton {
                        glyph: self.icons.clear,
                        tag: Part::LauncherAppsSearchClear.tag(),
                        name: words.launcher_apps_search_clear,
                        icon: SEARCH_CLEAR_ICON,
                        disc: touch,
                        face: DiscFace::Plain,
                        ink: colors.on_surface_variant,
                    },
                    move || {
                        clear_search.set(String::new());
                        clear_tooltip.set_if_changed(None);
                        clear_scroll.jump_to(Dp::ZERO);
                    },
                );
            }
        });
    }

    fn compose_managed_app_row(
        &self,
        ui: &mut Ui,
        app: &ManagedApp,
        icon: Option<&Image>,
        current: AppAccess,
        show_tooltip: bool,
    ) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let row_surface = Modifier::new()
            .tag(Part::AppAccessRow(app.key.clone()).tag())
            .fill_max_width()
            .clip(APP_ROW_CORNERS)
            .background(colors.surface_container_low)
            .padding_xy(APP_ROW_HORIZONTAL, APP_ROW_VERTICAL)
            .gap(TOOLTIP_GAP);
        ui.column(row_surface, |ui| {
            let line = Modifier::new()
                .fill_max_width()
                .align_items(Align::Center)
                .gap(APP_ROW_GAP);
            ui.row(line, |ui| {
                self.compose_app_icon(ui, icon);
                compose_line(
                    ui,
                    &app.label,
                    typography.body_large,
                    colors.on_surface,
                    Modifier::new().weight(1.0),
                );
                self.compose_access_cycle_button(ui, app, current);
            });
            if show_tooltip {
                let (container, ink) = self.access_colors(current);
                ui.row(Modifier::new().fill_max_width(), |ui| {
                    ui.space(Modifier::new());
                    let badge = Modifier::new()
                        .tag(Part::AppAccessTooltip(app.key.clone()).tag())
                        .clip(TOOLTIP_CORNERS)
                        .background(container)
                        .padding_xy(TOOLTIP_HORIZONTAL, TOOLTIP_VERTICAL);
                    ui.row(badge, |ui| {
                        compose_text(
                            ui,
                            copy::app_access_tooltip(self.words, current),
                            typography.label_medium,
                            ink,
                            Modifier::new(),
                        );
                    });
                });
            }
        });
    }

    fn compose_app_icon(&self, ui: &mut Ui, icon: Option<&Image>) {
        let colors = self.theme.colors;
        let slot = Modifier::new()
            .size(APP_ICON_SIZE, APP_ICON_SIZE)
            .clip(APP_ICON_CORNERS)
            .background(colors.surface_container_highest);
        match icon {
            Some(picture) => {
                ui.stack(slot, |ui| {
                    ui.image(
                        picture.clone(),
                        Size::new(APP_ICON_SIZE, APP_ICON_SIZE),
                        ImageFit::cover(),
                        whole(),
                    );
                });
            }
            None => compose_centered(ui, slot, |ui| {
                compose_icon(
                    ui,
                    self.icons.app_fallback,
                    APP_FALLBACK_ICON,
                    colors.on_surface_variant,
                    Modifier::new(),
                );
            }),
        }
    }

    fn compose_access_cycle_button(&self, ui: &mut Ui, app: &ManagedApp, current: AppAccess) {
        let (container, ink) = self.access_colors(current);
        let next = current.next();
        let action = DeviceAction::SetAppAccess {
            key: app.key.clone(),
            access: next,
        };
        let mut send = self.taps.on(action);
        let tooltip = self.tooltip.clone();
        let tip_key = app.key.clone();
        let name = copy::app_access_cycle_name(self.words, &app.label, current);
        compose_disc_button(
            ui,
            DiscButton {
                glyph: self.icons.app_access(current),
                tag: Part::AppAccessCycle(app.key.clone()).tag(),
                name: &name,
                icon: APP_ACCESS_ICON,
                disc: self.theme.spacing.touch,
                face: DiscFace::Filled(container),
                ink,
            },
            move || {
                tooltip.set(Some(tip_key.clone()));
                send();
            },
        );
    }

    const fn access_colors(&self, access: AppAccess) -> (Color, Color) {
        let colors = self.theme.colors;
        match access {
            AppAccess::Shown => (colors.surface_container_highest, colors.on_surface_variant),
            AppAccess::Locked => (colors.primary_container, colors.on_primary_container),
            AppAccess::Hidden => (colors.error_container, colors.on_error_container),
        }
    }
}
