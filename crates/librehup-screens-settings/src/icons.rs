// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Icon;
use lavashell_lucide::EncodedIcon;

use crate::error::SettingsScreenError;
use crate::tab::SettingsTab;

pub(crate) struct SettingsIcons {
    display: &'static Icon,
    home: &'static Icon,
    keyboard: &'static Icon,
    integrations: &'static Icon,
    pub add: &'static Icon,
    pub remove: &'static Icon,
    pub chosen: &'static Icon,
    pub not_chosen: &'static Icon,
    pub back: &'static Icon,
    pub search: &'static Icon,
}

impl SettingsIcons {
    pub(crate) fn new() -> Result<Self, SettingsScreenError> {
        let decode = |icon: &'static EncodedIcon| icon.icon().map_err(SettingsScreenError::Icon);
        Ok(Self {
            display: decode(&lavashell_lucide::MONITOR)?,
            home: decode(&lavashell_lucide::HOUSE)?,
            keyboard: decode(&lavashell_lucide::KEYBOARD)?,
            integrations: decode(&lavashell_lucide::BLOCKS)?,
            add: decode(&lavashell_lucide::PLUS)?,
            remove: decode(&lavashell_lucide::X)?,
            chosen: decode(&lavashell_lucide::CIRCLE_CHECK)?,
            not_chosen: decode(&lavashell_lucide::CIRCLE)?,
            back: decode(&lavashell_lucide::ARROW_LEFT)?,
            search: decode(&lavashell_lucide::SEARCH)?,
        })
    }

    pub(crate) const fn tab(&self, tab: SettingsTab) -> &'static Icon {
        match tab {
            SettingsTab::Display => self.display,
            SettingsTab::Home => self.home,
            SettingsTab::Keyboard => self.keyboard,
            SettingsTab::Integrations => self.integrations,
        }
    }
}
