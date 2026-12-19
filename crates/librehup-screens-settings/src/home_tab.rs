// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Ui;
use librehup_screens_controls::AppFace;
use librehup_shell_model::{HomeApp, HomeAppsChange};
use librehup_vehicle_apps::AvailableHomeApp;

use crate::action::SettingsAction;
use crate::choice::SwitchSetting;
use crate::part::Part;
use crate::rows::{Item, Leading, RowList, Trailing};
use crate::{HomeState, Page, ShownCard};

impl Page<'_> {
    pub(crate) fn compose_home(&self, ui: &mut Ui, home: &HomeState) {
        let mut rows = RowList::new(self);
        let switch = SwitchSetting::HomeAppShown;
        rows.row(ui, |page, ui| {
            page.compose_switch_row(
                ui,
                page.words.switch(switch),
                !home.apps.is_hidden(),
                Part::Switch(switch).tag(),
                |shown| {
                    SettingsAction::Home(if shown {
                        HomeAppsChange::Show
                    } else {
                        HomeAppsChange::Hide
                    })
                },
            );
        });
        rows.heading(ui, self.words.home_apps);
        let available = |app: &HomeApp| home.available.iter().find(|shown| shown.app == *app);
        let held = home.apps.shown(|app| available(app).is_some());
        let listed = home.apps.listed().iter().filter_map(available);
        let removed = home.apps.removed().iter().filter_map(available);
        let offered = home.available.iter().filter(|shown| {
            !home.apps.listed().contains(&shown.app) && !home.apps.removed().contains(&shown.app)
        });
        let mut any = false;
        for app in listed {
            any = true;
            let chosen = held == Some(&app.app);
            rows.row(ui, |page, ui| page.compose_listed_home_app(ui, app, chosen));
        }
        for app in removed.chain(offered) {
            any = true;
            rows.row(ui, |page, ui| page.compose_addable_home_app(ui, app));
        }
        if !any {
            rows.row(ui, |page, ui| {
                page.compose_item_row(
                    ui,
                    Item {
                        mark: None,
                        leading: None,
                        label: page.words.no_home_apps,
                        status: None,
                        tag: Part::NoHomeApps.tag(),
                        tap: None,
                        selected: false,
                        trailing: None,
                    },
                );
            });
        }
        if !home.cards.is_empty() {
            rows.heading(ui, self.words.cards_on_home);
            for shown in &home.cards {
                rows.row(ui, |page, ui| page.compose_card_switch(ui, shown));
            }
        }
    }

    fn compose_listed_home_app(&self, ui: &mut Ui, shown: &AvailableHomeApp, chosen: bool) {
        let app = &shown.app;
        let trailing = Trailing::Glyph {
            icon: self.icons.remove,
            name: self.words.remove_home_app.with(&shown.name),
            tag: Part::RemoveHomeApp(app.clone()).tag(),
            action: SettingsAction::Home(HomeAppsChange::Remove(app.clone())),
        };
        self.compose_item_row(
            ui,
            Item {
                mark: Some(chosen),
                leading: Some(app_face(shown)),
                label: &shown.name,
                status: None,
                tag: Part::HomeApp(app.clone()).tag(),
                tap: (!chosen).then(|| SettingsAction::Home(HomeAppsChange::Select(app.clone()))),
                selected: chosen,
                trailing: Some(trailing),
            },
        );
    }

    fn compose_addable_home_app(&self, ui: &mut Ui, shown: &AvailableHomeApp) {
        let app = &shown.app;
        let trailing = Trailing::Glyph {
            icon: self.icons.add,
            name: self.words.add_home_app.with(&shown.name),
            tag: Part::AddHomeApp(app.clone()).tag(),
            action: SettingsAction::Home(HomeAppsChange::Add(app.clone())),
        };
        self.compose_item_row(
            ui,
            Item {
                mark: None,
                leading: Some(app_face(shown)),
                label: &shown.name,
                status: None,
                tag: Part::HomeApp(app.clone()).tag(),
                tap: None,
                selected: false,
                trailing: Some(trailing),
            },
        );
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

fn app_face(shown: &AvailableHomeApp) -> Leading<'_> {
    match &shown.icon {
        Some(AppFace::Picture(picture)) => Leading::Picture(picture),
        Some(AppFace::Glyph(glyph)) => Leading::Glyph(glyph),
        None => Leading::Blank,
    }
}
