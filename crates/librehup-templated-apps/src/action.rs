// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{ActionId, TemplateColor, TemplateIcon};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionKind {
    Custom,
    AppIcon,
    Back,
    Pan,
    ComposeMessage,
    MediaPlayback,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ActionFlags {
    pub primary: bool,
    pub persistent: bool,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub id: ActionId,
    pub kind: ActionKind,
    pub title: Option<String>,
    pub icon: Option<TemplateIcon>,
    pub background: Option<TemplateColor>,
    pub enabled: bool,
    pub flags: ActionFlags,
}

impl Action {
    #[must_use]
    pub fn of_kind(id: ActionId, kind: ActionKind) -> Self {
        Self {
            id,
            kind,
            title: None,
            icon: None,
            background: None,
            enabled: true,
            flags: ActionFlags::default(),
        }
    }

    #[must_use]
    pub fn titled(id: ActionId, title: impl Into<String>) -> Self {
        Self {
            title: Some(title.into()),
            ..Self::of_kind(id, ActionKind::Custom)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionStrip {
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    pub title: Option<String>,
    pub start: Option<Action>,
    pub end: Vec<Action>,
}

impl Header {
    #[must_use]
    pub fn titled(title: impl Into<String>) -> Self {
        Self {
            title: Some(title.into()),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }
}
