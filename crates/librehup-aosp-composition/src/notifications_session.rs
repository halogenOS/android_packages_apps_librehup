// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_notifications::{
    NotificationContentMode, NotificationFeed, NotificationKey, NotificationSettings,
    NotificationTapOutcome, VehicleNotification,
};
use librehup_projection_api::SessionId;
use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy};
use librehup_shell_model::ProviderId;
use librehup_templated_apps::TemplatedAppId;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ListenerBridgeConfig {
    pub(crate) active: bool,
    pub(crate) content_mode: NotificationContentMode,
    pub(crate) hidden_packages: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum NotificationTapDispatch {
    OpenProjectedApp(ProviderId),
    OpenTemplatedApp(TemplatedAppId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NotificationTapResult {
    pub(crate) outcome: NotificationTapOutcome,
    pub(crate) dispatch: Option<NotificationTapDispatch>,
}

pub(crate) struct NotificationsSession {
    active_session: Option<SessionId>,
    feed: NotificationFeed,
}

impl NotificationsSession {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            active_session: None,
            feed: NotificationFeed::new_app_access_unavailable(NotificationSettings::new(
                false,
                NotificationContentMode::AppOnly,
            )),
        }
    }

    #[must_use]
    pub(crate) fn items(&self) -> &[VehicleNotification] {
        self.feed.items()
    }

    #[must_use]
    pub(crate) const fn has_app_access(&self) -> bool {
        self.feed.has_app_access()
    }

    #[must_use]
    pub(crate) fn bridge_config(&self) -> ListenerBridgeConfig {
        let settings = self.feed.settings();
        let active =
            self.active_session.is_some() && settings.enabled && self.feed.has_app_access();
        let hidden_packages = self
            .feed
            .app_access()
            .map(|policy| policy.hidden_packages().into_iter().collect())
            .unwrap_or_default();
        ListenerBridgeConfig {
            active,
            content_mode: settings.content_mode,
            hidden_packages,
        }
    }

    pub(crate) fn configure_for_launch(
        &mut self,
        settings: NotificationSettings,
        app_access: Option<AppAccessPolicy>,
    ) -> bool {
        let mut changed = self.apply_app_access(app_access);
        changed |= self.feed.set_settings(settings);
        changed
    }

    pub(crate) fn set_settings(&mut self, settings: NotificationSettings) -> bool {
        self.feed.set_settings(settings)
    }

    pub(crate) fn set_app_access(&mut self, policy: Option<AppAccessPolicy>) -> bool {
        self.apply_app_access(policy)
    }

    pub(crate) fn session_started(
        &mut self,
        id: SessionId,
        settings: NotificationSettings,
        app_access: Option<AppAccessPolicy>,
    ) -> bool {
        self.active_session = Some(id);
        let mut changed = self.apply_app_access(app_access);
        changed |= self.feed.set_settings(settings);
        changed |= self.feed.clear();
        changed
    }

    pub(crate) fn session_finished(&mut self, id: SessionId) -> Option<bool> {
        if self.active_session != Some(id) {
            return None;
        }
        self.active_session = None;
        Some(self.feed.clear())
    }

    pub(crate) fn apply_device_disconnected(&mut self) -> bool {
        self.feed.clear()
    }

    pub(crate) fn apply_device_snapshot(&mut self, items: Vec<VehicleNotification>) -> bool {
        if self.active_session.is_some() {
            self.feed.replace_all(items)
        } else {
            self.feed.clear()
        }
    }

    pub(crate) fn apply_device_posted(&mut self, item: VehicleNotification) -> bool {
        self.active_session.is_some() && self.feed.upsert(item)
    }

    pub(crate) fn apply_device_removed(&mut self, key: &NotificationKey) -> bool {
        self.feed.remove(key)
    }

    pub(crate) fn dismiss(&mut self, id: SessionId, key: &NotificationKey) -> Option<bool> {
        if self.active_session != Some(id) {
            return None;
        }
        Some(self.feed.dismiss(key))
    }

    pub(crate) fn dismiss_all(&mut self, id: SessionId) -> Option<Vec<NotificationKey>> {
        if self.active_session != Some(id) {
            return None;
        }
        Some(self.feed.take_all_keys())
    }

    #[must_use]
    pub(crate) fn resolve_tap(
        &self,
        id: SessionId,
        key: &NotificationKey,
        projected: &[ProviderId],
        templated: &[TemplatedAppId],
    ) -> Option<NotificationTapResult> {
        if self.active_session != Some(id) {
            return None;
        }
        let outcome = self.feed.resolve_tap(key);
        let dispatch = self
            .feed
            .app_access()
            .and_then(|policy| plan_tap_dispatch(&outcome, policy, projected, templated));
        Some(NotificationTapResult { outcome, dispatch })
    }

    pub(crate) fn clear_ram(&mut self) {
        self.feed.wipe();
    }

    fn apply_app_access(&mut self, policy: Option<AppAccessPolicy>) -> bool {
        match policy {
            Some(policy) => self.feed.set_app_access(policy),
            None => self.feed.set_app_access_unavailable(),
        }
    }
}

fn plan_tap_dispatch(
    outcome: &NotificationTapOutcome,
    policy: &AppAccessPolicy,
    projected: &[ProviderId],
    templated: &[TemplatedAppId],
) -> Option<NotificationTapDispatch> {
    match outcome {
        NotificationTapOutcome::OpenApp { package_name } => {
            if let Some(provider) = projected.iter().find(|provider| {
                AppAccessKey::provider_package(provider) == package_name
                    && policy.access_of_provider(provider) == AppAccess::Shown
            }) {
                return Some(NotificationTapDispatch::OpenProjectedApp(provider.clone()));
            }
            templated
                .iter()
                .find(|app| {
                    app.package() == package_name
                        && policy.access_of_package(app.package()) == AppAccess::Shown
                })
                .cloned()
                .map(NotificationTapDispatch::OpenTemplatedApp)
        }
        NotificationTapOutcome::RequireUnlock { package_name } => {
            if let Some(provider) = projected.iter().find(|provider| {
                AppAccessKey::provider_package(provider) == package_name
                    && policy.access_of_provider(provider) == AppAccess::Locked
            }) {
                return Some(NotificationTapDispatch::OpenProjectedApp(provider.clone()));
            }
            templated
                .iter()
                .find(|app| {
                    app.package() == package_name
                        && policy.access_of_package(app.package()) == AppAccess::Locked
                })
                .cloned()
                .map(NotificationTapDispatch::OpenTemplatedApp)
        }
        NotificationTapOutcome::Ignored => None,
    }
}
