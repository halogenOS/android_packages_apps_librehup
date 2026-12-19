// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Checked, Color, Corners, Dp, INTERACTION_STYLE, Icon, Insets, Modifier, Role,
    Semantics, SemanticsMode, State, Ui,
};
use librehup_screens_controls::{
    Taps, compose_centered, compose_icon, compose_text, pill, state_layer,
};
use librehup_screens_theme::DeviceTheme;
use librehup_settings_core::AppAccessKey;

use crate::action::DeviceAction;
use crate::app_access::{AppAccessSection, compose_error_notice};
use crate::app_icons::ManagedAppIcons;
use crate::controls::{DiscButton, DiscFace, compose_disc_button, disc};
use crate::copy;
use crate::error::DeviceScreenError;
use crate::icons::Icons;
use crate::metrics::{HEADER_ICON, ROW_LINES_GAP, SCREEN_BOTTOM, SCREEN_TOP};
use crate::part::Part;
use crate::state::{AppAccessStatus, DeviceState, SecuritySettingsStatus};
use crate::words::Words;

const TOP_BAR_GAP: Dp = Dp::new(10.0);
const PHONE_ONLY_BADGE_HEIGHT: Dp = Dp::new(28.0);
const PHONE_ONLY_BADGE_HORIZONTAL: Dp = Dp::new(10.0);
const PHONE_ONLY_BADGE_VERTICAL: Dp = Dp::new(5.0);
const PHONE_ONLY_BADGE_BORDER: Dp = Dp::new(1.0);
const PAGE_GAP: Dp = Dp::new(14.0);
const SECTION_TOP: Dp = Dp::new(14.0);
const SECTION_LABEL_INSET: Dp = Dp::new(6.0);
const SECTION_LABEL_BOTTOM: Dp = Dp::new(8.0);
const GROUP_GAP: Dp = Dp::new(2.0);
const GROUP_OUTER_CORNER: Dp = Dp::new(20.0);
const GROUP_INNER_CORNER: Dp = Dp::new(4.0);
const ROW_HORIZONTAL: Dp = Dp::new(14.0);
const ROW_VERTICAL: Dp = Dp::new(13.0);
const ROW_GAP: Dp = Dp::new(13.0);
const ROW_ICON_DISC: Dp = Dp::new(36.0);
const ROW_ICON_SIZE: Dp = Dp::new(18.0);
const CHEVRON_SIZE: Dp = Dp::new(18.0);
const CONNECTOR_WIDTH: Dp = Dp::new(3.0);
const CONNECTOR_HEIGHT: Dp = Dp::new(28.0);
const HERO_BORDER_WIDTH: Dp = Dp::new(1.0);
const HERO_BORDER_ALPHA: f64 = 0.22;
const CONNECTOR_ALPHA: f64 = 0.42;
const DISABLED_OPACITY: f64 = 0.45;
const SWITCH_WIDTH: Dp = Dp::new(48.0);
const SWITCH_HEIGHT: Dp = Dp::new(28.0);
const SWITCH_OUTLINE: Dp = Dp::new(2.0);
const SWITCH_THUMB_ON: Dp = Dp::new(20.0);
const SWITCH_THUMB_OFF: Dp = Dp::new(16.0);
const SWITCH_ICON_ON: Dp = Dp::new(12.0);
const SWITCH_ICON_OFF: Dp = Dp::new(10.0);
const NOTICE_TOP: Dp = Dp::new(8.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    #[default]
    Root,
    AppAccess,
}

#[derive(Clone, Copy)]
enum GroupPosition {
    Top,
    Bottom,
}

impl GroupPosition {
    const fn corners(self) -> Corners {
        match self {
            Self::Top => Corners::new(
                GROUP_OUTER_CORNER,
                GROUP_OUTER_CORNER,
                GROUP_INNER_CORNER,
                GROUP_INNER_CORNER,
            ),
            Self::Bottom => Corners::new(
                GROUP_INNER_CORNER,
                GROUP_INNER_CORNER,
                GROUP_OUTER_CORNER,
                GROUP_OUTER_CORNER,
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SwitchRowKind {
    Standard,
    Hero,
    Dependent,
}

struct SwitchRow<'a> {
    part: Part,
    position: GroupPosition,
    kind: SwitchRowKind,
    icon: &'static Icon,
    title: &'a str,
    subtitle: &'a str,
    checked: bool,
    enabled: bool,
}

impl SwitchRow<'_> {
    const fn is_hero_active(&self) -> bool {
        matches!(self.kind, SwitchRowKind::Hero) && self.checked
    }

    const fn is_dependent(&self) -> bool {
        matches!(self.kind, SwitchRowKind::Dependent)
    }
}

#[derive(Clone)]
struct SettingsNavigation {
    page: State<SettingsPage>,
    search: State<String>,
    tooltip: State<Option<AppAccessKey>>,
    on_handles_back: Option<Rc<Taps<bool>>>,
}

impl SettingsNavigation {
    fn open_app_access(&self) {
        self.page.set(SettingsPage::AppAccess);
        if let Some(observer) = &self.on_handles_back {
            observer.send(true);
        }
    }

    fn return_to_root(&self) {
        self.page.set(SettingsPage::Root);
        self.search.set_if_changed(String::new());
        self.tooltip.set_if_changed(None);
        if let Some(observer) = &self.on_handles_back {
            observer.send(false);
        }
    }
}

pub struct SettingsScreen {
    icons: Icons,
    managed_app_icons: RefCell<ManagedAppIcons>,
    navigation: SettingsNavigation,
}

impl SettingsScreen {
    /// # Errors
    /// Returns an error when the icons of the screen cannot be decoded.
    pub fn new() -> Result<Self, DeviceScreenError> {
        let icons = Icons::decode().map_err(DeviceScreenError::DecodeIcons)?;
        Ok(Self {
            icons,
            managed_app_icons: RefCell::new(ManagedAppIcons::default()),
            navigation: SettingsNavigation {
                page: State::new(SettingsPage::Root),
                search: State::new(String::new()),
                tooltip: State::new(None),
                on_handles_back: None,
            },
        })
    }

    #[must_use]
    pub fn with_on_handles_back(mut self, on_handles_back: Taps<bool>) -> Self {
        self.navigation.on_handles_back = Some(Rc::new(on_handles_back));
        self
    }

    #[must_use]
    pub(crate) fn page(&self) -> SettingsPage {
        self.navigation.page.get()
    }

    #[must_use]
    pub fn handles_back(&self) -> bool {
        self.page() != SettingsPage::Root
    }

    pub fn handle_back(&self) -> bool {
        if self.page() == SettingsPage::Root {
            return false;
        }
        self.navigation.return_to_root();
        true
    }

    pub fn compose(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        state: &DeviceState,
        taps: &Taps<DeviceAction>,
        close: &Taps<()>,
    ) {
        let words = Words::of(state.language);
        let current_page = self.page();
        let page_inset = theme.spacing.page;
        let bottom_inset = match current_page {
            SettingsPage::Root => state.system_bars.bottom,
            SettingsPage::AppAccess => state.system_bars.bottom.max(state.ime_bottom),
        };
        let screen = Modifier::new()
            .fill_max_width()
            .fill_max_height()
            .background(theme.colors.surface)
            .insets(Insets {
                top: state.system_bars.top + SCREEN_TOP,
                right: state.system_bars.right + page_inset,
                bottom: bottom_inset + SCREEN_BOTTOM,
                left: state.system_bars.left + page_inset,
            })
            .gap(PAGE_GAP);

        ui.provide(&INTERACTION_STYLE, theme.interaction_style(), |ui| {
            ui.column(screen, |ui| {
                self.compose_top_bar(ui, theme, words, current_page, close);
                match current_page {
                    SettingsPage::Root => {
                        self.compose_root(ui, theme, words, state, taps);
                    }
                    SettingsPage::AppAccess => {
                        self.compose_app_access(ui, theme, words, state, taps);
                    }
                }
            });
        });
    }

    fn compose_top_bar(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        words: &'static Words,
        current_page: SettingsPage,
        close: &Taps<()>,
    ) {
        let (colors, typography) = (theme.colors, theme.typography);
        let title = match current_page {
            SettingsPage::Root => words.settings_title,
            SettingsPage::AppAccess => words.settings_app_access_title,
        };
        let header = Modifier::new().fill_max_width().gap(TOP_BAR_GAP);
        ui.column(header, |ui| {
            ui.row(
                Modifier::new().fill_max_width().align_items(Align::Center),
                |ui| {
                    let navigation = self.navigation.clone();
                    let mut close_host = close.on(());
                    compose_disc_button(
                        ui,
                        DiscButton {
                            glyph: self.icons.back,
                            tag: Part::SettingsBack.tag(),
                            name: words.action_go_back,
                            icon: HEADER_ICON,
                            disc: theme.spacing.touch,
                            face: DiscFace::Filled(colors.surface_container_high),
                            ink: colors.on_surface,
                        },
                        move || match current_page {
                            SettingsPage::Root => close_host(),
                            SettingsPage::AppAccess => navigation.return_to_root(),
                        },
                    );
                    ui.space(Modifier::new());
                    compose_phone_only_badge(ui, theme, words.settings_phone_only_badge);
                },
            );
            compose_text(
                ui,
                title,
                typography.display_small,
                colors.on_surface,
                Modifier::new().fill_max_width(),
            );
        });
    }

    fn compose_root(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        words: &'static Words,
        state: &DeviceState,
        taps: &Taps<DeviceAction>,
    ) {
        let body = Modifier::new().fill_max_width().weight(1.0);
        ui.scroll(Axis::Vertical, body, |ui| {
            ui.column(Modifier::new().fill_max_width(), |ui| {
                self.compose_connection_section(ui, theme, words, state, taps);
                self.compose_apps_section(ui, theme, words, state, taps);
            });
        });
    }

    fn compose_connection_section(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        words: &'static Words,
        state: &DeviceState,
        taps: &Taps<DeviceAction>,
    ) {
        compose_section_label(ui, theme, words.settings_section_connection, Dp::ZERO);
        let security = state.security_settings;
        let writable = state.security_settings_status != SecuritySettingsStatus::LoadFailed;
        let relock_enabled = writable && security.require_unlock;
        let require_unlock_subtitle = if security.require_unlock {
            words.settings_require_unlock_on_subtitle
        } else {
            words.settings_require_unlock_off_subtitle
        };
        let relock_subtitle = if security.require_unlock {
            words.settings_relock_subtitle
        } else {
            words.settings_relock_disabled_subtitle
        };

        let group = Modifier::new().fill_max_width().gap(GROUP_GAP);
        ui.column(group, |ui| {
            self.compose_switch_row(
                ui,
                theme,
                &SwitchRow {
                    part: Part::SettingsRequireUnlock,
                    position: GroupPosition::Top,
                    kind: SwitchRowKind::Hero,
                    icon: self.icons.require_unlock,
                    title: words.settings_require_unlock_title,
                    subtitle: require_unlock_subtitle,
                    checked: security.require_unlock,
                    enabled: writable,
                },
                taps.wrapping(DeviceAction::SetRequireUnlock),
            );
            self.compose_switch_row(
                ui,
                theme,
                &SwitchRow {
                    part: Part::SettingsRelockWhenSetDown,
                    position: GroupPosition::Bottom,
                    kind: SwitchRowKind::Dependent,
                    icon: self.icons.smartphone,
                    title: words.settings_relock_title,
                    subtitle: relock_subtitle,
                    checked: security.effective_relock_when_set_down(),
                    enabled: relock_enabled,
                },
                taps.wrapping(DeviceAction::SetRelockWhenSetDown),
            );
        });

        let notice = match state.security_settings_status {
            SecuritySettingsStatus::Ready => None,
            SecuritySettingsStatus::LoadFailed => Some(words.settings_security_load_failed),
            SecuritySettingsStatus::SaveFailed => Some(words.settings_security_save_failed),
        };
        if let Some(message) = notice {
            ui.spacer(Dp::ZERO, NOTICE_TOP, Modifier::new());
            compose_error_notice(ui, theme, message, Some(Part::SettingsSecurityNotice));
        }
    }

    fn compose_apps_section(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        words: &'static Words,
        state: &DeviceState,
        taps: &Taps<DeviceAction>,
    ) {
        compose_section_label(ui, theme, words.settings_section_apps, SECTION_TOP);
        let writable = state.app_access_status != AppAccessStatus::LoadFailed;
        let summary = copy::app_access_summary(words, &state.app_access);

        let group = Modifier::new().fill_max_width().gap(GROUP_GAP);
        ui.column(group, |ui| {
            self.compose_switch_row(
                ui,
                theme,
                &SwitchRow {
                    part: Part::SettingsLockAllApps,
                    position: GroupPosition::Top,
                    kind: SwitchRowKind::Standard,
                    icon: self.icons.lock_all_apps,
                    title: words.settings_lock_all_title,
                    subtitle: words.settings_lock_all_subtitle,
                    checked: state.app_access.lock_all(),
                    enabled: writable,
                },
                taps.wrapping(DeviceAction::SetLockAllApps),
            );
            self.compose_app_access_entry(ui, theme, words, &summary, taps);
        });

        let notice = match state.app_access_status {
            AppAccessStatus::Ready => None,
            AppAccessStatus::LoadFailed => Some(words.launcher_apps_load_failed),
            AppAccessStatus::SaveFailed => Some(words.launcher_apps_save_failed),
        };
        if let Some(message) = notice {
            ui.spacer(Dp::ZERO, NOTICE_TOP, Modifier::new());
            compose_error_notice(ui, theme, message, None);
        }
    }

    fn compose_switch_row(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        row: &SwitchRow<'_>,
        on_change: Taps<bool>,
    ) {
        let colors = theme.colors;
        let corners = row.position.corners();
        let hero_active = row.is_hero_active();
        let background = if hero_active {
            colors.surface_container_high
        } else if !row.enabled {
            colors.surface_container_lowest
        } else {
            colors.surface_container_low
        };
        let mut container = Modifier::new()
            .tag(row.part.tag())
            .fill_max_width()
            .clip(corners)
            .background(background);
        if hero_active {
            container = container.border(
                colors.primary.with_alpha(HERO_BORDER_ALPHA),
                HERO_BORDER_WIDTH,
                corners,
            );
        }
        if !row.enabled {
            container = container.opacity(DISABLED_OPACITY);
            let mut semantics = Semantics {
                role: Some(Role::Switch),
                mode: SemanticsMode::MergeDescendants,
                ..Semantics::default()
            };
            semantics.state.disabled = true;
            semantics.state.checked = Some(if row.checked {
                Checked::True
            } else {
                Checked::False
            });
            ui.row(container.semantics(semantics), |ui| {
                self.compose_switch_row_content(ui, theme, row, row.checked);
            });
            return;
        }
        let interactive = container.then(state_layer(colors.on_surface, GROUP_INNER_CORNER));
        ui.toggle(
            row.checked,
            interactive,
            move |next| on_change.send(next),
            |ui, checked| {
                self.compose_switch_row_content(ui, theme, row, checked);
            },
        );
    }

    fn compose_switch_row_content(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        row: &SwitchRow<'_>,
        checked: bool,
    ) {
        let (colors, typography) = (theme.colors, theme.typography);
        let content = Modifier::new()
            .fill_max_width()
            .padding_xy(ROW_HORIZONTAL, ROW_VERTICAL)
            .align_items(Align::Center)
            .gap(ROW_GAP);
        ui.row(content, |ui| {
            if row.is_dependent() {
                let bar_color = if row.enabled {
                    colors.primary.with_alpha(CONNECTOR_ALPHA)
                } else {
                    colors.outline_variant
                };
                let bar = Modifier::new()
                    .clip(pill(CONNECTOR_WIDTH))
                    .background(bar_color);
                ui.spacer(CONNECTOR_WIDTH, CONNECTOR_HEIGHT, bar);
            }
            let (badge_fill, badge_ink) = if row.is_hero_active() {
                (colors.primary_container, colors.on_primary_container)
            } else if !row.enabled {
                (colors.surface_container_highest, colors.on_surface_variant)
            } else {
                (colors.surface_container_highest, colors.primary)
            };
            compose_leading_badge(ui, row.icon, badge_fill, badge_ink);
            ui.column(Modifier::new().weight(1.0).gap(ROW_LINES_GAP), |ui| {
                compose_text(
                    ui,
                    row.title,
                    typography.body_large,
                    colors.on_surface,
                    Modifier::new().fill_max_width(),
                );
                compose_text(
                    ui,
                    row.subtitle,
                    typography.body_medium,
                    colors.on_surface_variant,
                    Modifier::new().fill_max_width(),
                );
            });
            self.compose_switch(ui, theme, checked);
        });
    }

    fn compose_app_access_entry(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        words: &'static Words,
        summary: &str,
        taps: &Taps<DeviceAction>,
    ) {
        let (colors, typography) = (theme.colors, theme.typography);
        let corners = GroupPosition::Bottom.corners();
        let button = Modifier::new()
            .tag(Part::SettingsAppAccess.tag())
            .fill_max_width()
            .clip(corners)
            .background(colors.surface_container_low)
            .then(state_layer(colors.on_surface, GROUP_INNER_CORNER));
        let navigation = self.navigation.clone();
        let mut refresh = taps.on(DeviceAction::RefreshManagedApps);
        ui.button(
            button,
            move || {
                navigation.open_app_access();
                refresh();
            },
            |ui| {
                let content = Modifier::new()
                    .fill_max_width()
                    .padding_xy(ROW_HORIZONTAL, ROW_VERTICAL)
                    .align_items(Align::Center)
                    .gap(ROW_GAP);
                ui.row(content, |ui| {
                    compose_leading_badge(
                        ui,
                        self.icons.launcher_apps,
                        colors.surface_container_highest,
                        colors.primary,
                    );
                    ui.column(Modifier::new().weight(1.0).gap(ROW_LINES_GAP), |ui| {
                        compose_text(
                            ui,
                            words.settings_app_access_title,
                            typography.body_large,
                            colors.on_surface,
                            Modifier::new().fill_max_width(),
                        );
                        compose_text(
                            ui,
                            summary,
                            typography.body_medium,
                            colors.on_surface_variant,
                            Modifier::new().fill_max_width(),
                        );
                    });
                    compose_icon(
                        ui,
                        self.icons.chevron,
                        CHEVRON_SIZE,
                        colors.on_surface_variant,
                        Modifier::new(),
                    );
                });
            },
        );
    }

    fn compose_switch(&self, ui: &mut Ui, theme: &DeviceTheme, checked: bool) {
        let colors = theme.colors;
        let (track, thumb, thumb_size, icon, icon_size, icon_ink) = if checked {
            (
                Modifier::new()
                    .size(SWITCH_WIDTH, SWITCH_HEIGHT)
                    .clip(pill(SWITCH_HEIGHT))
                    .background(colors.primary)
                    .padding_xy((SWITCH_HEIGHT - SWITCH_THUMB_ON) / 2.0, Dp::ZERO)
                    .align_items(Align::Center),
                colors.on_primary,
                SWITCH_THUMB_ON,
                self.icons.done,
                SWITCH_ICON_ON,
                colors.primary,
            )
        } else {
            (
                Modifier::new()
                    .size(SWITCH_WIDTH, SWITCH_HEIGHT)
                    .clip(pill(SWITCH_HEIGHT))
                    .background(colors.surface_container_highest)
                    .border(colors.outline, SWITCH_OUTLINE, pill(SWITCH_HEIGHT))
                    .padding_xy((SWITCH_HEIGHT - SWITCH_THUMB_OFF) / 2.0, Dp::ZERO)
                    .align_items(Align::Center),
                colors.outline,
                SWITCH_THUMB_OFF,
                self.icons.failed,
                SWITCH_ICON_OFF,
                colors.surface_container_highest,
            )
        };
        ui.row(track, |ui| {
            if checked {
                ui.space(Modifier::new());
            }
            let knob = Modifier::new()
                .size(thumb_size, thumb_size)
                .clip(pill(thumb_size))
                .background(thumb);
            compose_centered(ui, knob, |ui| {
                compose_icon(ui, icon, icon_size, icon_ink, Modifier::new());
            });
        });
    }

    fn compose_app_access(
        &self,
        ui: &mut Ui,
        theme: &DeviceTheme,
        words: &'static Words,
        state: &DeviceState,
        taps: &Taps<DeviceAction>,
    ) {
        compose_text(
            ui,
            words.launcher_apps_body,
            theme.typography.body_medium,
            theme.colors.on_surface_variant,
            Modifier::new().fill_max_width(),
        );
        let section = AppAccessSection {
            theme,
            icons: &self.icons,
            managed_app_icons: &self.managed_app_icons,
            taps,
            words,
            search: self.navigation.search.clone(),
            tooltip: self.navigation.tooltip.clone(),
        };
        section.compose(ui, state);
    }
}

fn compose_phone_only_badge(ui: &mut Ui, theme: &DeviceTheme, label: &str) {
    let (colors, typography) = (theme.colors, theme.typography);
    let radius = pill(PHONE_ONLY_BADGE_HEIGHT);
    let badge = Modifier::new()
        .tag(Part::SettingsPhoneOnlyBadge.tag())
        .clip(radius)
        .background(colors.surface_container_low)
        .border(colors.outline_variant, PHONE_ONLY_BADGE_BORDER, radius)
        .padding_xy(PHONE_ONLY_BADGE_HORIZONTAL, PHONE_ONLY_BADGE_VERTICAL);
    ui.row(badge, |ui| {
        compose_text(
            ui,
            label,
            typography.label_medium,
            colors.on_surface_variant,
            Modifier::new(),
        );
    });
}

fn compose_section_label(ui: &mut Ui, theme: &DeviceTheme, label: &str, top: Dp) {
    let (colors, typography) = (theme.colors, theme.typography);
    let inset = Modifier::new().fill_max_width().insets(Insets {
        top,
        right: SECTION_LABEL_INSET,
        bottom: SECTION_LABEL_BOTTOM,
        left: SECTION_LABEL_INSET,
    });
    compose_text(
        ui,
        label,
        typography.label_medium.selected(),
        colors.primary,
        inset,
    );
}

fn compose_leading_badge(ui: &mut Ui, icon: &'static Icon, fill: Color, ink: Color) {
    compose_icon(
        ui,
        icon,
        ROW_ICON_SIZE,
        ink,
        disc(ROW_ICON_SIZE, ROW_ICON_DISC, fill),
    );
}
