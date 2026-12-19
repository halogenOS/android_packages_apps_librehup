// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    Alert, ImageKey, MapViewport, ScreenId, Suggestion, Template, TemplatedAppId, Toast, Trip,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TemplatedAppKind {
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TemplatedAppApiLevel(u8);

impl TemplatedAppApiLevel {
    #[must_use]
    pub const fn new(level: u8) -> Self {
        Self(level)
    }

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionState {
    Binding,
    Hosted { api_level: TemplatedAppApiLevel },
    Refused,
}

impl SessionState {
    #[must_use]
    pub const fn is_launcher_visible(self) -> bool {
        matches!(self, Self::Hosted { .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub id: ScreenId,
    pub step: u8,
    pub stack_depth: u8,
    pub template: Template,
}

impl Screen {
    #[must_use]
    pub const fn goes_back_within_app(&self) -> bool {
        self.stack_depth > 1
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemplatedApp {
    pub id: TemplatedAppId,
    pub label: String,
    pub icon: Option<ImageKey>,
    pub kinds: Vec<TemplatedAppKind>,
    pub session: SessionState,
    pub screen: Option<Screen>,
    pub trip: Option<Trip>,
    pub alert: Option<Alert>,
    pub toast: Option<Toast>,
    pub suggestions: Vec<Suggestion>,
    pub map: Option<MapViewport>,
}

impl TemplatedApp {
    #[must_use]
    pub fn binding(
        id: TemplatedAppId,
        label: impl Into<String>,
        kinds: Vec<TemplatedAppKind>,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            icon: None,
            kinds,
            session: SessionState::Binding,
            screen: None,
            trip: None,
            alert: None,
            toast: None,
            suggestions: Vec::new(),
            map: None,
        }
    }

    #[must_use]
    pub fn is(&self, kind: TemplatedAppKind) -> bool {
        self.kinds.contains(&kind)
    }

    #[must_use]
    pub const fn is_launcher_visible(&self) -> bool {
        self.session.is_launcher_visible()
    }

    #[must_use]
    pub fn can_be_home(&self) -> bool {
        self.is_launcher_visible() && self.is(TemplatedAppKind::Navigation)
    }

    #[must_use]
    pub const fn is_navigating(&self) -> bool {
        self.trip.is_some()
    }
}
