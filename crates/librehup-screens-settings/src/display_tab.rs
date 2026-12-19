// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Ui;
use librehup_settings_core::{
    DisplayChange, DisplaySetting, Settings, SettingsChange, ThemedIconsReport,
};

use crate::Page;
use crate::action::SettingsAction;
use crate::choice::{ChoiceSetting, SwitchSetting};
use crate::part::Part;
use crate::rows::RowList;

impl Page<'_> {
    pub(crate) fn compose_display(
        &self,
        ui: &mut Ui,
        settings: &Settings,
        themed_icons: ThemedIconsReport,
    ) {
        let mut rows = RowList::new(self);
        for setting in DisplaySetting::ranked() {
            rows.row(ui, |page, ui| {
                page.compose_choice_row(ui, ChoiceSetting::Display(setting), settings);
            });
        }
        if themed_icons.switch_applies() {
            let switch = SwitchSetting::ThemedIcons;
            rows.row(ui, |page, ui| {
                page.compose_switch_row(
                    ui,
                    page.words.switch(switch),
                    settings.display().themed_icons(),
                    Part::Switch(switch).tag(),
                    |on| {
                        SettingsAction::Change(SettingsChange::Display(DisplayChange::ThemedIcons(
                            on,
                        )))
                    },
                );
            });
        }
    }
}
