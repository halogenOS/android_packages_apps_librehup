// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SettingsTab {
    Display,
    Home,
    Keyboard,
    Integrations,
}

impl SettingsTab {
    const ALL: [Self; 4] = [
        Self::Display,
        Self::Home,
        Self::Keyboard,
        Self::Integrations,
    ];

    #[must_use]
    pub const fn ranked() -> [Self; 4] {
        Self::ALL
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum ShownPage {
    Tab(SettingsTab),
    AddLayout,
}

impl ShownPage {
    pub(crate) const fn tab(self) -> SettingsTab {
        match self {
            Self::Tab(tab) => tab,
            Self::AddLayout => SettingsTab::Keyboard,
        }
    }

    pub(crate) const fn behind(self) -> Option<Self> {
        match self {
            Self::Tab(_) => None,
            Self::AddLayout => Some(Self::Tab(SettingsTab::Keyboard)),
        }
    }
}
