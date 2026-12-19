// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod items;
mod look;
mod navigation;
mod notices;
mod templates;
#[cfg(test)]
mod tests;

use librehup_templated_apps::{
    Alert, ImageKey, ScreenId, ScreenUpdate, Suggestion, Template, TemplatedAppId,
    TemplatedAppKind, Trip,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::wire::navigation::WireTrip;
use crate::wire::notices::{WireAlert, WireListedTemplatedApp, WireSuggestion};
use crate::wire::templates::WireTemplate;
use crate::{ListedTemplatedApp, WireError};

fn read<T: DeserializeOwned>(json: &str) -> Result<T, WireError> {
    serde_json::from_str(json).map_err(WireError::from)
}

#[derive(Deserialize)]
struct WireScreen {
    screen_id: String,
    stack_depth: u8,
    template: WireTemplate,
}

pub(crate) fn read_screen(json: &str) -> Result<ScreenUpdate, WireError> {
    let screen: WireScreen = read(json)?;
    Ok(ScreenUpdate {
        id: ScreenId::new(screen.screen_id),
        stack_depth: screen.stack_depth,
        template: Template::from(screen.template),
    })
}

pub(crate) fn read_trip(json: &str) -> Result<Trip, WireError> {
    read::<WireTrip>(json).map(Trip::from)
}

pub(crate) fn read_alert(json: &str) -> Result<Alert, WireError> {
    read::<WireAlert>(json).map(Alert::from)
}

pub(crate) fn read_suggestions(json: &str) -> Result<Vec<Suggestion>, WireError> {
    let suggestions: Vec<WireSuggestion> = read(json)?;
    Ok(suggestions.into_iter().map(Suggestion::from).collect())
}

pub(crate) fn read_listing(json: &str) -> Result<Vec<ListedTemplatedApp>, WireError> {
    let listed: Vec<WireListedTemplatedApp> = read(json)?;
    Ok((listed.into_iter())
        .map(|app| ListedTemplatedApp {
            id: TemplatedAppId::new(app.package, app.service),
            label: app.label,
            icon: app.icon.map(ImageKey::new),
            kinds: app.kinds.into_iter().map(TemplatedAppKind::from).collect(),
        })
        .collect())
}
