// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Ui;

use crate::action::SettingsAction;
use crate::choice::SwitchSetting;
use crate::part::Part;
use crate::rows::RowList;
use crate::{HomeState, Page, ShownCard};

impl Page<'_> {
    pub(crate) fn compose_home(&self, ui: &mut Ui, home: &HomeState) {
        let mut rows = RowList::new(self);
        let switch = SwitchSetting::HomeAppShown;
        rows.row(ui, |page, ui| {
            page.compose_switch_row(
                ui,
                page.words.switch(switch),
                home.app_shown,
                Part::Switch(switch).tag(),
                SettingsAction::SetHomeAppShown,
            );
        });
        if !home.cards.is_empty() {
            rows.heading(ui, self.words.cards_on_home);
            for shown in &home.cards {
                rows.row(ui, |page, ui| page.compose_card_switch(ui, shown));
            }
        }
    }

    fn compose_card_switch(&self, ui: &mut Ui, shown: &ShownCard) {
        let card = shown.card.id.clone();
        self.compose_switch_row(
            ui,
            shown.card.name,
            shown.on_home,
            Part::Card(card.clone()).tag(),
            move |on| SettingsAction::SetCard {
                card: card.clone(),
                on,
            },
        );
    }
}
