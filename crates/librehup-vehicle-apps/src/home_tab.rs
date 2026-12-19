// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::State;
use librehup_screens_controls::{AppFace, same_face};
use librehup_shell_model::{CardId, HomeApp};

use crate::{CardsOnHomeChoice, HomeAppsChoice, VehicleApp};

#[derive(Clone)]
pub struct AvailableHomeApp {
    pub app: HomeApp,
    pub name: String,
    pub icon: Option<AppFace>,
}

impl PartialEq for AvailableHomeApp {
    fn eq(&self, other: &Self) -> bool {
        self.app == other.app
            && self.name == other.name
            && same_face(self.icon.as_ref(), other.icon.as_ref())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OfferedCard {
    pub id: CardId,
    pub name: &'static str,
}

#[derive(Clone)]
pub struct HomeChoices {
    pub apps: HomeAppsChoice,
    pub available: State<Vec<AvailableHomeApp>>,
    pub cards: CardsOnHomeChoice,
    pub offered_cards: Vec<OfferedCard>,
}

impl OfferedCard {
    #[must_use]
    pub fn of_apps(apps: &[VehicleApp]) -> Vec<Self> {
        (apps.iter())
            .filter_map(|app| {
                (app.card.as_ref()).map(|card| Self {
                    id: card.id.clone(),
                    name: app.name,
                })
            })
            .collect()
    }
}
