// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{
    AppearanceMode, ClockFormat, DisplayChoice, DisplaySetting, DriverSide, KeyboardPosition,
    MediaAccess, TaskbarEdge, VehicleCertificateState,
};

use crate::choice::{ChoiceOption, ChoiceSetting, SwitchSetting};
use crate::tab::SettingsTab;
use crate::words::Words;

impl Words {
    pub(crate) const fn tab(&self, tab: SettingsTab) -> &'static str {
        match tab {
            SettingsTab::Display => self.display_tab,
            SettingsTab::Home => self.home_tab,
            SettingsTab::Keyboard => self.keyboard_tab,
            SettingsTab::Integrations => self.integrations_tab,
        }
    }

    pub(crate) const fn choice(&self, setting: ChoiceSetting) -> &'static str {
        match setting {
            ChoiceSetting::Display(DisplaySetting::TaskbarEdge) => self.taskbar_edge,
            ChoiceSetting::Display(DisplaySetting::DriverSide) => self.driver_side,
            ChoiceSetting::Display(DisplaySetting::ClockFormat) => self.clock,
            ChoiceSetting::Display(DisplaySetting::AppearanceMode) => self.appearance,
            ChoiceSetting::KeyboardPosition => self.keyboard_position,
        }
    }

    pub(crate) const fn option(&self, option: ChoiceOption) -> &'static str {
        match option {
            ChoiceOption::Display(DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom)) => {
                self.taskbar_bottom
            }
            ChoiceOption::Display(DisplayChoice::TaskbarEdge(TaskbarEdge::Side)) => {
                self.taskbar_side
            }
            ChoiceOption::Display(DisplayChoice::DriverSide(DriverSide::Automatic)) => {
                self.driver_automatic
            }
            ChoiceOption::Display(DisplayChoice::DriverSide(DriverSide::Left)) => self.driver_left,
            ChoiceOption::Display(DisplayChoice::DriverSide(DriverSide::Right)) => {
                self.driver_right
            }
            ChoiceOption::Display(DisplayChoice::ClockFormat(ClockFormat::Automatic)) => {
                self.clock_automatic
            }
            ChoiceOption::Display(DisplayChoice::ClockFormat(ClockFormat::TwelveHour)) => {
                self.clock_twelve_hour
            }
            ChoiceOption::Display(DisplayChoice::ClockFormat(ClockFormat::TwentyFourHour)) => {
                self.clock_twenty_four_hour
            }
            ChoiceOption::Display(DisplayChoice::AppearanceMode(AppearanceMode::Automatic)) => {
                self.appearance_automatic
            }
            ChoiceOption::Display(DisplayChoice::AppearanceMode(AppearanceMode::Light)) => {
                self.appearance_light
            }
            ChoiceOption::Display(DisplayChoice::AppearanceMode(AppearanceMode::Dark)) => {
                self.appearance_dark
            }
            ChoiceOption::KeyboardPosition(KeyboardPosition::DriverSide) => {
                self.keyboard_driver_side
            }
            ChoiceOption::KeyboardPosition(KeyboardPosition::FullWidth) => self.keyboard_full_width,
        }
    }

    pub(crate) const fn switch(&self, setting: SwitchSetting) -> &'static str {
        match setting {
            SwitchSetting::ThemedIcons => self.themed_icons,
            SwitchSetting::HomeAppShown => self.home_app_shown,
            SwitchSetting::AutomaticCapitals => self.automatic_capitals,
            SwitchSetting::KeyPreview => self.key_preview,
        }
    }

    pub(crate) const fn media_access(&self, access: MediaAccess) -> &'static str {
        match access {
            MediaAccess::Granted => self.notifications_on,
            MediaAccess::NotGranted => self.notifications_off,
        }
    }

    pub(crate) const fn vehicle_certificate_state(
        &self,
        state: VehicleCertificateState,
    ) -> &'static str {
        match state {
            VehicleCertificateState::Needed => self.vehicle_certificate_needed,
            VehicleCertificateState::Declined => self.vehicle_certificate_declined,
            VehicleCertificateState::Updating => self.vehicle_certificate_updating,
            VehicleCertificateState::Ready { .. } => self.vehicle_certificate_ready,
            VehicleCertificateState::RejectedByVehicle { .. } => self.vehicle_certificate_rejected,
            VehicleCertificateState::Failed { .. } => self.vehicle_certificate_failed,
        }
    }
}
