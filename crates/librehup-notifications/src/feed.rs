// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;

use librehup_settings_core::{
    AppAccess, AppAccessPolicy, NotificationContentMode, NotificationSettings,
};

use crate::model::{
    NotificationContent, NotificationKey, NotificationTapOutcome, VehicleNotification,
};

pub const MAX_FEED_ITEMS: usize = 24;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NotificationFeed {
    settings: NotificationSettings,
    app_access: Option<AppAccessPolicy>,
    items: Vec<VehicleNotification>,
}

impl Default for NotificationFeed {
    fn default() -> Self {
        Self::new(NotificationSettings::default(), AppAccessPolicy::default())
    }
}

impl Drop for NotificationFeed {
    fn drop(&mut self) {
        self.wipe();
    }
}

impl NotificationFeed {
    #[must_use]
    pub const fn new(settings: NotificationSettings, app_access: AppAccessPolicy) -> Self {
        Self {
            settings,
            app_access: Some(app_access),
            items: Vec::new(),
        }
    }

    #[must_use]
    pub const fn new_app_access_unavailable(settings: NotificationSettings) -> Self {
        Self {
            settings,
            app_access: None,
            items: Vec::new(),
        }
    }

    #[must_use]
    pub const fn settings(&self) -> NotificationSettings {
        self.settings
    }

    #[must_use]
    pub const fn app_access(&self) -> Option<&AppAccessPolicy> {
        self.app_access.as_ref()
    }

    #[must_use]
    pub const fn has_app_access(&self) -> bool {
        self.app_access.is_some()
    }

    #[must_use]
    pub fn items(&self) -> &[VehicleNotification] {
        &self.items
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[must_use]
    pub fn get(&self, key: &NotificationKey) -> Option<&VehicleNotification> {
        self.items.iter().find(|item| &item.key == key)
    }

    pub fn set_settings(&mut self, settings: NotificationSettings) -> bool {
        self.settings = settings;
        if !settings.enabled {
            return self.clear();
        }
        if settings.content_mode == NotificationContentMode::AppOnly {
            let mut stripped = false;
            for item in &mut self.items {
                if item.content.strip_to_app_only() {
                    stripped = true;
                }
            }
            return stripped;
        }
        false
    }

    pub fn set_app_access_unavailable(&mut self) -> bool {
        self.app_access = None;
        self.clear()
    }

    pub fn set_app_access(&mut self, policy: AppAccessPolicy) -> bool {
        let before = self.items.len();
        self.items.retain(|item| {
            policy.effective_package_access(&item.package_name) != AppAccess::Hidden
        });
        let mut changed = self.items.len() != before;
        for item in &mut self.items {
            let locked = policy.effective_package_access(&item.package_name) == AppAccess::Locked;
            if item.locked != locked {
                item.locked = locked;
                changed = true;
            }
        }
        self.app_access = Some(policy);
        changed
    }

    pub fn upsert(&mut self, notification: VehicleNotification) -> bool {
        let Some(sanitized) = self.sanitize(notification) else {
            return false;
        };
        if let Some(index) = self
            .items
            .iter()
            .position(|existing| existing.key == sanitized.key)
        {
            let target = self
                .items
                .iter()
                .enumerate()
                .filter(|&(current, _)| current != index)
                .take_while(|(_, existing)| existing.posted_at_millis > sanitized.posted_at_millis)
                .count();
            if target == index && self.items[index] == sanitized {
                return false;
            }
            drop(self.items.remove(index));
            self.items.insert(target, sanitized);
            self.items.truncate(MAX_FEED_ITEMS);
            return true;
        }
        let position = self
            .items
            .partition_point(|existing| existing.posted_at_millis > sanitized.posted_at_millis);
        if position >= MAX_FEED_ITEMS {
            return false;
        }
        self.items.insert(position, sanitized);
        self.items.truncate(MAX_FEED_ITEMS);
        true
    }

    pub fn replace_all(
        &mut self,
        notifications: impl IntoIterator<Item = VehicleNotification>,
    ) -> bool {
        if !self.settings.enabled || self.app_access.is_none() {
            return self.clear();
        }
        let mut deduplicated: BTreeMap<NotificationKey, (usize, VehicleNotification)> =
            BTreeMap::new();
        for (order, notification) in notifications.into_iter().enumerate() {
            let Some(sanitized) = self.sanitize(notification) else {
                continue;
            };
            drop(deduplicated.insert(sanitized.key.clone(), (order, sanitized)));
        }
        let mut ordered: Vec<(usize, VehicleNotification)> = deduplicated.into_values().collect();
        ordered.sort_by(|(order_a, item_a), (order_b, item_b)| {
            item_b
                .posted_at_millis
                .cmp(&item_a.posted_at_millis)
                .then_with(|| order_b.cmp(order_a))
        });
        let next: Vec<VehicleNotification> = ordered
            .into_iter()
            .take(MAX_FEED_ITEMS)
            .map(|(_, item)| item)
            .collect();
        if next == self.items {
            return false;
        }
        self.items = next;
        true
    }

    pub fn remove(&mut self, key: &NotificationKey) -> bool {
        let before = self.items.len();
        self.items.retain(|item| &item.key != key);
        self.items.len() != before
    }

    pub fn dismiss(&mut self, key: &NotificationKey) -> bool {
        self.remove(key)
    }

    pub fn dismiss_all(&mut self) -> bool {
        self.clear()
    }

    pub fn take_all_keys(&mut self) -> Vec<NotificationKey> {
        self.items.drain(..).map(|item| item.key).collect()
    }

    pub fn clear(&mut self) -> bool {
        if self.items.is_empty() {
            return false;
        }
        self.wipe();
        true
    }

    pub fn wipe(&mut self) {
        self.items.clear();
    }

    #[must_use]
    pub fn resolve_tap(&self, key: &NotificationKey) -> NotificationTapOutcome {
        if !self.settings.enabled {
            return NotificationTapOutcome::Ignored;
        }
        let Some(policy) = &self.app_access else {
            return NotificationTapOutcome::Ignored;
        };
        let Some(item) = self.get(key) else {
            return NotificationTapOutcome::Ignored;
        };
        match policy.effective_package_access(&item.package_name) {
            AppAccess::Hidden => NotificationTapOutcome::Ignored,
            AppAccess::Locked => NotificationTapOutcome::RequireUnlock {
                package_name: item.package_name.clone(),
            },
            AppAccess::Shown if item.locked => NotificationTapOutcome::RequireUnlock {
                package_name: item.package_name.clone(),
            },
            AppAccess::Shown => NotificationTapOutcome::OpenApp {
                package_name: item.package_name.clone(),
            },
        }
    }

    fn sanitize(&self, mut notification: VehicleNotification) -> Option<VehicleNotification> {
        if !self.settings.enabled {
            return None;
        }
        let policy = self.app_access.as_ref()?;
        let access = policy.effective_package_access(&notification.package_name);
        if access == AppAccess::Hidden {
            return None;
        }
        if self.settings.content_mode == NotificationContentMode::AppOnly {
            notification.content = NotificationContent::AppOnly;
        }
        notification.locked = access == AppAccess::Locked;
        Some(notification)
    }
}
