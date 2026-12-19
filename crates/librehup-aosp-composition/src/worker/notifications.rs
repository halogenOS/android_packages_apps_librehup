// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aosp_host::{Reply, log_warning};
use librehup_notifications::{
    DeviceNotificationChange, NotificationAccessStatus, NotificationKey, NotificationSettings,
    NotificationTapOutcome, VehicleNotification,
};
use librehup_projection_api::SessionId;
use librehup_settings_core::AppAccessPolicy;
use librehup_shell_model::ProviderId;
use librehup_templated_apps::TemplatedAppId;

use super::{Worker, WorkerMessage};
use crate::file_keeper::FileKeeper;
use crate::notification_settings_file::{
    LoadedNotificationSettings, NotificationSettingsFile, NotificationSettingsSaver,
    NotificationSettingsTracker, SaveAck, SaveFailureOutcome, VersionedNotificationSettings,
    VersionedNotificationSettingsFailure,
};
use crate::notifications_session::{ListenerBridgeConfig, NotificationTapDispatch};
use crate::templated_app_hosting::TemplatedAppHosting;
use crate::{CompositionError, Event, NotificationSettingsFailure, NotificationsFailure};

pub(crate) enum NotificationsMessage {
    SaveFailed(VersionedNotificationSettingsFailure),
    Saved {
        revision: u64,
        settings: NotificationSettings,
    },
    ReadSettings(Reply<Result<NotificationSettings, CompositionError>>),
    SetSettings {
        settings: NotificationSettings,
        reply: Reply<Result<NotificationSettings, CompositionError>>,
    },
    ReadAccess(Reply<Result<NotificationAccessStatus, CompositionError>>),
    OpenAccessSettings(Reply<Result<(), CompositionError>>),
    ReadActive(Reply<Result<Vec<VehicleNotification>, CompositionError>>),
    Dismiss {
        id: SessionId,
        key: NotificationKey,
        reply: Reply<Result<(), CompositionError>>,
    },
    DismissAll {
        id: SessionId,
        reply: Reply<Result<(), CompositionError>>,
    },
    Tap {
        id: SessionId,
        key: NotificationKey,
        reply: Reply<Result<NotificationTapOutcome, CompositionError>>,
    },
}

pub(super) struct NotificationSettingsStore {
    keeper: FileKeeper<NotificationSettingsSaver>,
    writable: bool,
    tracker: NotificationSettingsTracker,
}

impl Worker {
    pub(super) fn notifications_message(&mut self, message: NotificationsMessage) {
        match message {
            NotificationsMessage::SaveFailed(failed) => {
                self.notification_settings_save_failed(failed);
            }
            NotificationsMessage::Saved { revision, settings } => {
                self.notification_settings_saved(revision, settings);
            }
            NotificationsMessage::ReadSettings(reply) => {
                reply.send(self.read_notification_settings());
            }
            NotificationsMessage::SetSettings { settings, reply } => {
                reply.send(self.set_notification_settings(settings));
            }
            NotificationsMessage::ReadAccess(reply) => {
                reply.send(self.read_notification_access());
            }
            NotificationsMessage::OpenAccessSettings(reply) => {
                reply.send(
                    librehup_aosp_notifications::open_access_settings().map_err(|error| {
                        CompositionError::Notifications(NotificationsFailure::OpenAccessSettings(
                            error,
                        ))
                    }),
                );
            }
            NotificationsMessage::ReadActive(reply) => {
                reply.send(Ok(self.notifications.items().to_vec()));
            }
            NotificationsMessage::Dismiss { id, key, reply } => {
                reply.send(self.dismiss_notification(id, &key));
            }
            NotificationsMessage::DismissAll { id, reply } => {
                reply.send(self.dismiss_all_notifications(id));
            }
            NotificationsMessage::Tap { id, key, reply } => {
                reply.send(self.tap_notification(id, &key));
            }
        }
    }

    pub(super) fn launch_notifications(&mut self, app_access: Option<AppAccessPolicy>) {
        let settings = match self.read_notification_settings() {
            Ok(settings) => {
                self.emit(Event::NotificationSettingsChanged(settings));
                settings
            }
            Err(CompositionError::NotificationSettingsUnread) => NotificationSettings::default(),
            Err(error) => {
                self.emit(Event::CompositionFailed(error));
                NotificationSettings::default()
            }
        };
        if self
            .notifications
            .configure_for_launch(settings, app_access)
        {
            self.emit_notifications();
        }
        self.configure_notifications_bridge();
        self.emit_notification_access(settings);
    }

    pub(super) fn resumed_notifications(&mut self) {
        let settings = self.current_notification_settings();
        if let Some(granted) = self.query_notification_access_granted() {
            let status = NotificationAccessStatus::from_state(settings, granted);
            self.emit(Event::NotificationAccessChanged(status));
            if granted && self.notifications.bridge_config().active {
                self.configure_notifications_bridge();
            }
        }
    }

    pub(super) fn notifications_session_started(
        &mut self,
        id: SessionId,
        app_access: Option<AppAccessPolicy>,
    ) {
        let settings = match self.read_notification_settings() {
            Ok(settings) => settings,
            Err(CompositionError::NotificationSettingsUnread) => NotificationSettings::default(),
            Err(error) => {
                self.emit(Event::CompositionFailed(error));
                NotificationSettings::default()
            }
        };
        if self.notifications.session_started(id, settings, app_access) {
            self.emit_notifications();
        }
        self.configure_notifications_bridge();
        if self.notifications.bridge_config().active
            && let Err(error) = librehup_aosp_notifications::sync_active()
        {
            self.emit(Event::NotificationsFailed(
                NotificationsFailure::SyncActive(error),
            ));
        }
    }

    pub(super) fn notifications_session_finished(&mut self, id: SessionId) {
        let Some(cleared) = self.notifications.session_finished(id) else {
            return;
        };
        if cleared {
            self.emit_notifications();
        }
        self.configure_notifications_bridge();
    }

    pub(super) fn sync_notifications_app_access(&mut self, policy: Option<AppAccessPolicy>) {
        if self.notifications.set_app_access(policy) {
            self.emit_notifications();
        }
        self.configure_notifications_bridge();
    }

    pub(super) fn device_notification_changed(&mut self, change: DeviceNotificationChange) {
        match change {
            DeviceNotificationChange::AccessChanged => {
                let settings = self.current_notification_settings();
                if let Some(granted) = self.query_notification_access_granted() {
                    let status = NotificationAccessStatus::from_state(settings, granted);
                    self.emit(Event::NotificationAccessChanged(status));
                    if granted && self.notifications.bridge_config().active {
                        self.configure_notifications_bridge();
                    }
                }
            }
            DeviceNotificationChange::Connected => {
                let settings = self.current_notification_settings();
                self.emit_notification_access(settings);
            }
            DeviceNotificationChange::Disconnected => {
                if self.notifications.apply_device_disconnected() {
                    self.emit_notifications();
                }
                let settings = self.current_notification_settings();
                self.emit_notification_access(settings);
            }
            DeviceNotificationChange::Snapshot(items) => {
                if self.notifications.apply_device_snapshot(items) {
                    self.emit_notifications();
                }
            }
            DeviceNotificationChange::Posted(item) => {
                if self.notifications.apply_device_posted(item) {
                    self.emit_notifications();
                }
            }
            DeviceNotificationChange::Removed(key) => {
                if self.notifications.apply_device_removed(&key) {
                    self.emit_notifications();
                }
            }
        }
    }

    fn notification_settings_saved(&mut self, revision: u64, settings: NotificationSettings) {
        let synced = self
            .notification_settings
            .as_mut()
            .map(|store| store.tracker.on_saved(revision, settings));
        if let Some(SaveAck::Synced(settings)) = synced {
            self.emit(Event::NotificationSettingsChanged(settings));
        }
    }

    fn notification_settings_save_failed(&mut self, failed: VersionedNotificationSettingsFailure) {
        let VersionedNotificationSettingsFailure { revision, failure } = failed;
        let outcome = self.notification_settings.as_mut().map(|store| {
            let outcome = store.tracker.on_save_failed(revision);
            if matches!(
                outcome,
                SaveFailureOutcome::RolledBack(_) | SaveFailureOutcome::KeptStricter(_)
            ) {
                store.keeper.kept().revert(&store.tracker.current_version());
            }
            outcome
        });
        match outcome {
            Some(
                SaveFailureOutcome::RolledBack(settings)
                | SaveFailureOutcome::KeptStricter(settings),
            ) => {
                if self.notifications.set_settings(settings) {
                    self.emit_notifications();
                }
                self.configure_notifications_bridge();
                self.emit(Event::NotificationSettingsSaveFailed { failure, settings });
                self.emit_notification_access(settings);
            }
            Some(SaveFailureOutcome::Stale) => {
                log_warning(
                    "ignoring superseded notification settings save failure",
                    &failure,
                );
            }
            None => {}
        }
    }

    fn ensure_notification_settings(
        &mut self,
    ) -> Result<&mut NotificationSettingsStore, CompositionError> {
        if self
            .notification_settings
            .as_ref()
            .is_some_and(|store| !store.writable)
        {
            self.notification_settings = None;
        }
        if self.notification_settings.is_none() {
            let file = NotificationSettingsFile::locate()
                .map_err(CompositionError::LocateNotificationSettings)?;
            let LoadedNotificationSettings {
                settings,
                failure,
                saver,
            } = file.load();
            let writable = saver.is_writable();
            let tracker = NotificationSettingsTracker::new(settings);
            if let Some(failure) = failure {
                self.emit(Event::NotificationSettingsFailed(failure));
            }
            let saved_messages = self.messages.clone();
            let saver = saver.with_on_saved(move |revision, saved| {
                saved_messages.post(WorkerMessage::Notifications(NotificationsMessage::Saved {
                    revision,
                    settings: saved,
                }));
            });
            let report = self.messages.poster(|failed| {
                WorkerMessage::Notifications(NotificationsMessage::SaveFailed(failed))
            });
            let initial = VersionedNotificationSettings {
                revision: 0,
                settings,
            };
            let keeper = FileKeeper::start("notifications", initial, saver, report)
                .map_err(CompositionError::StartNotificationSettingsSaving)?;
            self.notification_settings = Some(NotificationSettingsStore {
                keeper,
                writable,
                tracker,
            });
        }
        self.notification_settings
            .as_mut()
            .ok_or(CompositionError::WorkerStopped)
    }

    fn current_notification_settings(&self) -> NotificationSettings {
        self.notification_settings
            .as_ref()
            .map(|store| store.tracker.current())
            .unwrap_or_default()
    }

    fn read_notification_settings(&mut self) -> Result<NotificationSettings, CompositionError> {
        let store = self.ensure_notification_settings()?;
        if !store.writable {
            return Err(CompositionError::NotificationSettingsUnread);
        }
        Ok(store.tracker.current())
    }

    fn set_notification_settings(
        &mut self,
        settings: NotificationSettings,
    ) -> Result<NotificationSettings, CompositionError> {
        let writable = self.ensure_notification_settings()?.writable;
        if !writable {
            self.emit(Event::NotificationSettingsFailed(
                NotificationSettingsFailure::SaveRefused,
            ));
            return Err(CompositionError::NotificationSettingsSave(
                NotificationSettingsFailure::SaveRefused,
            ));
        }
        let updated = {
            let store = self.ensure_notification_settings()?;
            let staged = store.tracker.stage(settings);
            store.keeper.kept().keep(&staged);
            staged.settings
        };
        if self.notifications.set_settings(updated) {
            self.emit_notifications();
        }
        self.configure_notifications_bridge();
        self.emit(Event::NotificationSettingsChanged(updated));
        self.emit_notification_access(updated);
        Ok(updated)
    }

    fn read_notification_access(&mut self) -> Result<NotificationAccessStatus, CompositionError> {
        let settings = match self.read_notification_settings() {
            Ok(settings) => settings,
            Err(CompositionError::NotificationSettingsUnread) => NotificationSettings::default(),
            Err(error) => return Err(error),
        };
        let granted = librehup_aosp_notifications::is_access_granted().map_err(|error| {
            CompositionError::Notifications(NotificationsFailure::ReadAccess(error))
        })?;
        Ok(NotificationAccessStatus::from_state(settings, granted))
    }

    fn dismiss_notification(
        &mut self,
        id: SessionId,
        key: &NotificationKey,
    ) -> Result<(), CompositionError> {
        let Some(existed) = self.notifications.dismiss(id, key) else {
            return Err(CompositionError::SessionNotActive(id));
        };
        if !existed {
            return Ok(());
        }
        self.emit_notifications();
        librehup_aosp_notifications::dismiss(key)
            .map_err(|error| CompositionError::Notifications(NotificationsFailure::Dismiss(error)))
    }

    fn dismiss_all_notifications(&mut self, id: SessionId) -> Result<(), CompositionError> {
        let Some(keys) = self.notifications.dismiss_all(id) else {
            return Err(CompositionError::SessionNotActive(id));
        };
        if keys.is_empty() {
            return Ok(());
        }
        self.emit_notifications();
        librehup_aosp_notifications::dismiss_keys(&keys).map_err(|error| {
            CompositionError::Notifications(NotificationsFailure::DismissAll(error))
        })
    }

    fn tap_notification(
        &mut self,
        id: SessionId,
        key: &NotificationKey,
    ) -> Result<NotificationTapOutcome, CompositionError> {
        if self.security.is_session_locked() {
            if self.platform.active_session(id).is_none() {
                return Err(CompositionError::SessionNotActive(id));
            }
            return Ok(NotificationTapOutcome::Ignored);
        }
        let projected: Vec<ProviderId> = self
            .hosted_apps
            .full_screen_apps()
            .map(|(service, _)| ProviderId::from(service))
            .collect();
        let templated: Vec<TemplatedAppId> = self
            .templated_apps
            .as_ref()
            .filter(|hosting| hosting.id() == id)
            .map(TemplatedAppHosting::launcher_app_ids)
            .unwrap_or_default();
        let Some(resolved) = self
            .notifications
            .resolve_tap(id, key, &projected, &templated)
        else {
            return Err(CompositionError::SessionNotActive(id));
        };
        if let Some(dispatch) = resolved.dispatch
            && let Some(active) = self.platform.active_session(id)
        {
            match dispatch {
                NotificationTapDispatch::OpenProjectedApp(provider) => {
                    active.vehicle.request_open_projected_app(provider);
                }
                NotificationTapDispatch::OpenTemplatedApp(app) => {
                    active.vehicle.request_open_templated_app(app);
                }
            }
        }
        Ok(resolved.outcome)
    }

    fn configure_notifications_bridge(&mut self) {
        let ListenerBridgeConfig {
            active,
            content_mode,
            hidden_packages,
        } = self.notifications.bridge_config();
        if let Err(error) =
            librehup_aosp_notifications::configure(active, content_mode, &hidden_packages)
        {
            self.emit(Event::NotificationsFailed(NotificationsFailure::Configure(
                error,
            )));
        }
    }

    fn query_notification_access_granted(&mut self) -> Option<bool> {
        match librehup_aosp_notifications::is_access_granted() {
            Ok(granted) => Some(granted),
            Err(error) => {
                self.emit(Event::NotificationsFailed(
                    NotificationsFailure::ReadAccess(error),
                ));
                None
            }
        }
    }

    fn emit_notification_access(&mut self, settings: NotificationSettings) {
        if let Some(granted) = self.query_notification_access_granted() {
            let status = NotificationAccessStatus::from_state(settings, granted);
            self.emit(Event::NotificationAccessChanged(status));
        }
    }

    fn emit_notifications(&mut self) {
        let items = self.notifications.items().to_vec();
        self.emit(Event::NotificationsChanged(items));
    }
}
