// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::DisplaySettings;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ThemedIconsReport {
    Launcher {
        themed: bool,
    },
    #[default]
    NoAnswer,
}

impl ThemedIconsReport {
    #[must_use]
    pub const fn icons_themed(self, settings: &DisplaySettings) -> bool {
        match self {
            Self::Launcher { themed } => themed,
            Self::NoAnswer => settings.themed_icons(),
        }
    }

    #[must_use]
    pub const fn switch_applies(self) -> bool {
        match self {
            Self::Launcher { .. } => false,
            Self::NoAnswer => true,
        }
    }
}
