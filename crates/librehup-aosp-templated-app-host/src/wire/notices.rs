// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_templated_apps::{
    ActionId, Alert, AlertId, Suggestion, SuggestionId, TemplatedAppKind,
};
use serde::Deserialize;

use crate::wire::look::{WireAction, WireIcon, actions, icon};

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireAlert {
    id: i32,
    title: String,
    subtitle: Option<String>,
    icon: Option<WireIcon>,
    actions: Vec<WireAction>,
    duration_millis: Option<u64>,
}

impl From<WireAlert> for Alert {
    fn from(alert: WireAlert) -> Self {
        Self {
            id: AlertId::new(alert.id),
            title: alert.title,
            subtitle: alert.subtitle,
            icon: icon(alert.icon),
            actions: actions(alert.actions),
            duration: alert.duration_millis.map(Duration::from_millis),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireSuggestion {
    id: String,
    title: String,
    subtitle: Option<String>,
    icon: Option<WireIcon>,
    action: u64,
}

impl From<WireSuggestion> for Suggestion {
    fn from(suggestion: WireSuggestion) -> Self {
        Self {
            id: SuggestionId::new(suggestion.id),
            title: suggestion.title,
            subtitle: suggestion.subtitle,
            icon: icon(suggestion.icon),
            action: ActionId::new(suggestion.action),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireTemplatedAppKind {
    Navigation,
    Parking,
    Charging,
    Poi,
    Weather,
    Iot,
    Messaging,
    Media,
    Calling,
    Other,
}

impl From<WireTemplatedAppKind> for TemplatedAppKind {
    fn from(kind: WireTemplatedAppKind) -> Self {
        match kind {
            WireTemplatedAppKind::Navigation => Self::Navigation,
            WireTemplatedAppKind::Parking => Self::Parking,
            WireTemplatedAppKind::Charging => Self::Charging,
            WireTemplatedAppKind::Poi => Self::Poi,
            WireTemplatedAppKind::Weather => Self::Weather,
            WireTemplatedAppKind::Iot => Self::Iot,
            WireTemplatedAppKind::Messaging => Self::Messaging,
            WireTemplatedAppKind::Media => Self::Media,
            WireTemplatedAppKind::Calling => Self::Calling,
            WireTemplatedAppKind::Other => Self::Other,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireListedTemplatedApp {
    pub(super) package: String,
    pub(super) service: String,
    pub(super) label: String,
    pub(super) icon: Option<u64>,
    pub(super) kinds: Vec<WireTemplatedAppKind>,
}
