// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod feed;
mod model;

pub use feed::{MAX_FEED_ITEMS, NotificationFeed};
pub use librehup_settings_core::{
    NotificationAccessStatus, NotificationContentMode, NotificationSettings,
};
pub use model::{
    DeviceNotificationChange, MAX_ICON_BYTES, NotificationContent, NotificationIcon,
    NotificationKey, NotificationTapOutcome, VehicleNotification,
};
