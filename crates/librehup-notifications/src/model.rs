// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{Debug, Display, Formatter};
use std::num::NonZeroU32;

use zeroize::Zeroize;

pub const MAX_ICON_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct NotificationKey(String);

impl NotificationKey {
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for NotificationKey {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Eq, PartialEq)]
pub enum NotificationContent {
    AppOnly,
    Full { title: String, text: String },
}

impl NotificationContent {
    #[must_use]
    pub fn full(title: impl Into<String>, text: impl Into<String>) -> Self {
        Self::Full {
            title: title.into(),
            text: text.into(),
        }
    }

    pub fn strip_to_app_only(&mut self) -> bool {
        if matches!(self, Self::AppOnly) {
            return false;
        }
        self.zeroize_text();
        *self = Self::AppOnly;
        true
    }

    fn zeroize_text(&mut self) {
        if let Self::Full { title, text } = self {
            title.zeroize();
            text.zeroize();
        }
    }
}

impl Drop for NotificationContent {
    fn drop(&mut self) {
        self.zeroize_text();
    }
}

impl Debug for NotificationContent {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AppOnly => formatter.write_str("AppOnly"),
            Self::Full { .. } => formatter
                .debug_struct("Full")
                .field("title", &"<redacted>")
                .field("text", &"<redacted>")
                .finish(),
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct NotificationIcon {
    bytes: Vec<u8>,
    width: NonZeroU32,
    height: NonZeroU32,
}

impl NotificationIcon {
    #[must_use]
    pub fn new(bytes: Vec<u8>, width: NonZeroU32, height: NonZeroU32) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_ICON_BYTES {
            return None;
        }
        Some(Self {
            bytes,
            width,
            height,
        })
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub const fn width(&self) -> NonZeroU32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> NonZeroU32 {
        self.height
    }
}

impl Debug for NotificationIcon {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NotificationIcon")
            .field("byte_len", &self.bytes.len())
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VehicleNotification {
    pub key: NotificationKey,
    pub package_name: String,
    pub app_name: String,
    pub posted_at_millis: i64,
    pub content: NotificationContent,
    pub icon: Option<NotificationIcon>,
    pub locked: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NotificationTapOutcome {
    OpenApp { package_name: String },
    RequireUnlock { package_name: String },
    Ignored,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeviceNotificationChange {
    AccessChanged,
    Connected,
    Disconnected,
    Snapshot(Vec<VehicleNotification>),
    Posted(VehicleNotification),
    Removed(NotificationKey),
}
