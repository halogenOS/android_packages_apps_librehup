// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum NotificationContentMode {
    #[default]
    AppOnly,
    FullContent,
}

impl NotificationContentMode {
    pub const ALL: [Self; 2] = [Self::AppOnly, Self::FullContent];

    #[must_use]
    pub const fn strictest(self, other: Self) -> Self {
        match (self, other) {
            (Self::AppOnly, _) | (_, Self::AppOnly) => Self::AppOnly,
            (Self::FullContent, Self::FullContent) => Self::FullContent,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct NotificationSettings {
    pub enabled: bool,
    pub content_mode: NotificationContentMode,
}

impl NotificationSettings {
    #[must_use]
    pub const fn new(enabled: bool, content_mode: NotificationContentMode) -> Self {
        Self {
            enabled,
            content_mode,
        }
    }

    #[must_use]
    pub const fn with_enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    #[must_use]
    pub const fn with_content_mode(self, content_mode: NotificationContentMode) -> Self {
        Self {
            content_mode,
            ..self
        }
    }

    #[must_use]
    pub const fn strictest(self, other: Self) -> Self {
        Self {
            enabled: self.enabled && other.enabled,
            content_mode: self.content_mode.strictest(other.content_mode),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum NotificationAccessStatus {
    #[default]
    Disabled,
    PermissionRequired,
    Active,
}

impl NotificationAccessStatus {
    #[must_use]
    pub const fn from_state(settings: NotificationSettings, permission_granted: bool) -> Self {
        if !settings.enabled {
            Self::Disabled
        } else if permission_granted {
            Self::Active
        } else {
            Self::PermissionRequired
        }
    }
}
