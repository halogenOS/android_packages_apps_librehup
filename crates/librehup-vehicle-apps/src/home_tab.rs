// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_shell_model::CardId;

use crate::{CardsOnHomeChoice, HomeAppsChoice, VehicleApp};

#[derive(Clone, Debug, PartialEq)]
pub struct OfferedCard {
    pub id: CardId,
    pub name: &'static str,
}

#[derive(Clone)]
pub struct HomeChoices {
    pub apps: HomeAppsChoice,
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
