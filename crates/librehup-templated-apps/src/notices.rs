// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::{Action, ActionId, AlertId, SuggestionId, TemplateIcon};

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub id: AlertId,
    pub title: String,
    pub subtitle: Option<String>,
    pub icon: Option<TemplateIcon>,
    pub actions: Vec<Action>,
    pub duration: Option<Duration>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastLength {
    Short,
    Long,
}

impl ToastLength {
    #[must_use]
    pub const fn duration(self) -> Duration {
        match self {
            Self::Short => Duration::from_millis(2000),
            Self::Long => Duration::from_millis(3500),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Toast {
    pub text: String,
    pub length: ToastLength,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub id: SuggestionId,
    pub title: String,
    pub subtitle: Option<String>,
    pub icon: Option<TemplateIcon>,
    pub action: ActionId,
}
