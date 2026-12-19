// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod action;
mod app;
mod card;
mod choice;
mod choice_layout;
mod choice_rows;
mod display_tab;
mod error;
mod home_tab;
mod icons;
mod integrations_tab;
mod keyboard_tab;
mod labels;
mod layouts;
mod metrics;
mod part;
mod rows;
mod tab;
mod tabs;
#[cfg(test)]
mod tests;
mod words;

pub use app::{SettingsSources, settings_app};
pub use choice::{ChoiceOption, ChoiceSetting, SwitchSetting};
pub use error::SettingsScreenError;
use lavashell_components::UiExt;
use lavashell_core::prelude::{Insets, Modifier, Role, Semantics, Ui};
pub use layouts::shipped_keyboard_layouts;
use librehup_language::Language;
use librehup_screens_controls::Taps;
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{IntegrationsStatus, Settings, ThemedIconsReport};
use librehup_shell_model::{HomeApp, HomeApps};
use librehup_vehicle_apps::{AvailableHomeApp, OfferedCard};
use part::LAYOUT_SEARCH;
#[cfg(feature = "test-parts")]
pub use part::Part;
pub use tab::SettingsTab;

use action::SettingsAction;
use icons::SettingsIcons;
use tab::ShownPage;
use words::Words;

#[derive(Clone, PartialEq)]
pub(crate) struct SettingsState {
    pub settings: Settings,
    pub themed_icons: ThemedIconsReport,
    pub home: HomeState,
    pub integrations: IntegrationsStatus,
    pub shown: ShownPage,
    pub kept_free: Insets,
}

#[derive(Clone, PartialEq)]
pub(crate) struct HomeState {
    pub apps: HomeApps<HomeApp>,
    pub available: Vec<AvailableHomeApp>,
    pub cards: Vec<ShownCard>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShownCard {
    pub card: OfferedCard,
    pub on_home: bool,
}

pub(crate) struct SettingsScreen {
    icons: SettingsIcons,
    words: &'static Words,
}

struct Page<'a> {
    theme: &'a VehicleTheme,
    taps: &'a Taps<SettingsAction>,
    words: &'static Words,
    icons: &'a SettingsIcons,
}

impl SettingsScreen {
    /// # Errors
    /// Returns an error when an icon of the page cannot be decoded.
    pub fn new(language: Language) -> Result<Self, SettingsScreenError> {
        Ok(Self {
            icons: SettingsIcons::new()?,
            words: Words::of(language),
        })
    }

    pub fn compose(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        state: &SettingsState,
        taps: &Taps<SettingsAction>,
    ) {
        let page = Page {
            theme,
            taps,
            words: self.words,
            icons: &self.icons,
        };
        let (margin, kept_free) = (theme.spacing.page, state.kept_free);
        let screen = Modifier::new()
            .fill_max_width()
            .fill_max_height()
            .background(theme.colors.surface)
            .insets(Insets {
                top: kept_free.top + margin,
                right: kept_free.right + margin,
                bottom: margin,
                left: kept_free.left + margin,
            })
            .gap(margin);
        ui.column(screen, |ui| {
            page.compose_tabs(ui, state.shown.tab());
            page.compose_card(ui, state.shown, kept_free.bottom, |ui| {
                page.compose_shown(ui, state);
            });
        });
    }
}

impl Page<'_> {
    fn compose_shown(&self, ui: &mut Ui, state: &SettingsState) {
        let layout_search = ui.state(LAYOUT_SEARCH, String::new);
        if state.shown != ShownPage::AddLayout {
            layout_search.set_if_changed(String::new());
        }
        match state.shown {
            ShownPage::Tab(SettingsTab::Display) => {
                self.compose_display(ui, &state.settings, state.themed_icons);
            }
            ShownPage::Tab(SettingsTab::Home) => self.compose_home(ui, &state.home),
            ShownPage::Tab(SettingsTab::Keyboard) => self.compose_keyboard(ui, &state.settings),
            ShownPage::AddLayout => {
                self.compose_addable_layouts(ui, &state.settings, &layout_search);
            }
            ShownPage::Tab(SettingsTab::Integrations) => {
                self.compose_integrations(ui, state.integrations);
            }
        }
    }
}

fn role(role: Role) -> Semantics {
    Semantics {
        role: Some(role),
        ..Semantics::default()
    }
}
