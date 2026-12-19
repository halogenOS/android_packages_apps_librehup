// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{
    AppearanceMode, ClockFormat, DisplayChoice, DisplaySetting, DriverSide, KeyboardLayout,
    KeyboardPosition, TaskbarEdge,
};
use librehup_shell_model::{CardId, HomeApp};

use crate::choice::{ChoiceOption, ChoiceSetting, SwitchSetting};
use crate::tab::SettingsTab;

pub(crate) const LAYOUT_SEARCH: &str = "layout-search";

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Tabs,
    Tab(SettingsTab),
    Rows,
    ScrollThumb,
    Row(ChoiceSetting),
    Choice(ChoiceSetting),
    Option(ChoiceOption),
    Switch(SwitchSetting),
    HomeApp(HomeApp),
    AddHomeApp(HomeApp),
    RemoveHomeApp(HomeApp),
    NoHomeApps,
    Card(CardId),
    Layout(KeyboardLayout),
    RemoveLayout(KeyboardLayout),
    AddLayout,
    AddableLayout(KeyboardLayout),
    LayoutSearch,
    LayoutSearchClear,
    NoMatchingLayouts,
    Back,
    Notifications,
    NotifyDevice,
    VehicleCertificate,
    CheckVehicleCertificate,
    SetUpOnDevice,
}

impl Part {
    #[must_use]
    pub fn tag(&self) -> String {
        match self {
            Self::Tabs => "tabs".to_owned(),
            Self::Tab(tab) => format!("tab-{}", tab_name(*tab)),
            Self::Rows => "rows".to_owned(),
            Self::ScrollThumb => "scroll-thumb".to_owned(),
            Self::Row(setting) => format!("row-{}", setting_name(*setting)),
            Self::Choice(setting) => format!("choice-{}", setting_name(*setting)),
            Self::Option(option) => format!("option-{}", option_name(*option)),
            Self::Switch(setting) => format!("switch-{}", switch_name(*setting)),
            Self::HomeApp(app) => format!("home-app-{app}"),
            Self::AddHomeApp(app) => format!("add-home-app-{app}"),
            Self::RemoveHomeApp(app) => format!("remove-home-app-{app}"),
            Self::NoHomeApps => "no-home-apps".to_owned(),
            Self::Card(card) => format!("card-{card}"),
            Self::Layout(layout) => format!("layout-{}", layout.as_str()),
            Self::RemoveLayout(layout) => format!("remove-layout-{}", layout.as_str()),
            Self::AddLayout => "add-layout".to_owned(),
            Self::AddableLayout(layout) => format!("addable-layout-{}", layout.as_str()),
            Self::LayoutSearch => LAYOUT_SEARCH.to_owned(),
            Self::LayoutSearchClear => "layout-search-clear".to_owned(),
            Self::NoMatchingLayouts => "no-matching-layouts".to_owned(),
            Self::Back => "back".to_owned(),
            Self::Notifications => "notifications".to_owned(),
            Self::NotifyDevice => "notify-device".to_owned(),
            Self::VehicleCertificate => "vehicle-certificate".to_owned(),
            Self::CheckVehicleCertificate => "check-vehicle-certificate".to_owned(),
            Self::SetUpOnDevice => "set-up-on-device".to_owned(),
        }
    }
}

const fn tab_name(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::Display => "display",
        SettingsTab::Home => "home",
        SettingsTab::Keyboard => "keyboard",
        SettingsTab::Integrations => "integrations",
    }
}

const fn setting_name(setting: ChoiceSetting) -> &'static str {
    match setting {
        ChoiceSetting::Display(DisplaySetting::TaskbarEdge) => "taskbar-edge",
        ChoiceSetting::Display(DisplaySetting::DriverSide) => "driver-side",
        ChoiceSetting::Display(DisplaySetting::ClockFormat) => "clock-format",
        ChoiceSetting::Display(DisplaySetting::AppearanceMode) => "appearance-mode",
        ChoiceSetting::KeyboardPosition => "keyboard-position",
    }
}

const fn option_name(option: ChoiceOption) -> &'static str {
    match option {
        ChoiceOption::Display(DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom)) => {
            "taskbar-edge-bottom"
        }
        ChoiceOption::Display(DisplayChoice::TaskbarEdge(TaskbarEdge::Side)) => "taskbar-edge-side",
        ChoiceOption::Display(DisplayChoice::DriverSide(DriverSide::Automatic)) => {
            "driver-side-automatic"
        }
        ChoiceOption::Display(DisplayChoice::DriverSide(DriverSide::Left)) => "driver-side-left",
        ChoiceOption::Display(DisplayChoice::DriverSide(DriverSide::Right)) => "driver-side-right",
        ChoiceOption::Display(DisplayChoice::ClockFormat(ClockFormat::Automatic)) => {
            "clock-format-automatic"
        }
        ChoiceOption::Display(DisplayChoice::ClockFormat(ClockFormat::TwelveHour)) => {
            "clock-format-twelve-hour"
        }
        ChoiceOption::Display(DisplayChoice::ClockFormat(ClockFormat::TwentyFourHour)) => {
            "clock-format-twenty-four-hour"
        }
        ChoiceOption::Display(DisplayChoice::AppearanceMode(AppearanceMode::Automatic)) => {
            "appearance-mode-automatic"
        }
        ChoiceOption::Display(DisplayChoice::AppearanceMode(AppearanceMode::Light)) => {
            "appearance-mode-light"
        }
        ChoiceOption::Display(DisplayChoice::AppearanceMode(AppearanceMode::Dark)) => {
            "appearance-mode-dark"
        }
        ChoiceOption::KeyboardPosition(KeyboardPosition::DriverSide) => {
            "keyboard-position-driver-side"
        }
        ChoiceOption::KeyboardPosition(KeyboardPosition::FullWidth) => {
            "keyboard-position-full-width"
        }
    }
}

const fn switch_name(setting: SwitchSetting) -> &'static str {
    match setting {
        SwitchSetting::ThemedIcons => "themed-icons",
        SwitchSetting::HomeAppShown => "home-app-shown",
        SwitchSetting::AutomaticCapitals => "automatic-capitals",
        SwitchSetting::KeyPreview => "key-preview",
    }
}
