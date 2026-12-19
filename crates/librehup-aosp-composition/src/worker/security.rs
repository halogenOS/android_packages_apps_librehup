// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aosp_host::{Reply, log_warning};
use librehup_settings_core::ConnectionSecuritySettings;

use super::{Worker, WorkerMessage};
use crate::file_keeper::FileKeeper;
use crate::security_settings_file::{
    LoadedSecuritySettings, SaveAck, SaveFailureOutcome, SecuritySettingsFile,
    SecuritySettingsSaver, SecuritySettingsTracker, VersionedSecuritySettings,
    VersionedSecuritySettingsFailure,
};
use crate::session_security::SessionLockEffect;
use crate::{CompositionError, Event, SecuritySettingsFailure};

pub(crate) enum SecurityMessage {
    SaveFailed(VersionedSecuritySettingsFailure),
    Saved {
        revision: u64,
        settings: ConnectionSecuritySettings,
    },
    Read(Reply<Result<ConnectionSecuritySettings, CompositionError>>),
    Set {
        settings: ConnectionSecuritySettings,
        reply: Reply<Result<ConnectionSecuritySettings, CompositionError>>,
    },
}

pub(super) struct SecuritySettingsStore {
    keeper: FileKeeper<SecuritySettingsSaver>,
    writable: bool,
    tracker: SecuritySettingsTracker,
}

impl Worker {
    pub(super) fn security_message(&mut self, message: SecurityMessage) {
        match message {
            SecurityMessage::SaveFailed(failed) => self.security_settings_save_failed(failed),
            SecurityMessage::Saved { revision, settings } => {
                self.security_settings_saved(revision, settings);
            }
            SecurityMessage::Read(reply) => reply.send(self.read_security_settings()),
            SecurityMessage::Set { settings, reply } => {
                reply.send(self.set_security_settings(settings));
            }
        }
    }

    pub(super) fn launch_security(&mut self) {
        let settings = match self.read_security_settings() {
            Ok(settings) => {
                self.emit(Event::SecuritySettingsChanged(settings));
                settings
            }
            Err(CompositionError::SecuritySettingsUnread) => {
                ConnectionSecuritySettings::FAIL_CLOSED
            }
            Err(error) => {
                self.emit(Event::CompositionFailed(error));
                ConnectionSecuritySettings::FAIL_CLOSED
            }
        };
        let authorization = self.security.launch_authorization(settings);
        self.emit(Event::SessionAuthorizationChanged(authorization));
    }

    pub(super) fn device_lock_changed(&mut self, locked: bool) {
        let settings = self.current_security_settings();
        let effect = self.security.device_lock_changed(locked, settings);
        self.apply_session_lock_effect(effect);
        self.usb_guard_device_lock_changed(locked);
    }

    pub(super) fn sync_live_device_lock(&mut self) {
        let locked = crate::process::query_device_locked();
        let settings = self.current_security_settings();
        let effect = self.security.device_lock_changed(locked, settings);
        self.apply_session_lock_effect(effect);
    }

    pub(super) fn security_session_started(&mut self, normal_mode: bool) -> bool {
        self.sync_live_device_lock();
        let settings = if normal_mode {
            match self.read_security_settings() {
                Ok(settings) => settings,
                Err(CompositionError::SecuritySettingsUnread) => {
                    ConnectionSecuritySettings::FAIL_CLOSED
                }
                Err(error) => {
                    self.emit(Event::CompositionFailed(error));
                    ConnectionSecuritySettings::FAIL_CLOSED
                }
            }
        } else {
            self.current_security_settings()
        };
        let (locked, authorization) = self.security.session_started(normal_mode, settings);
        if let Some(authorization) = authorization {
            self.emit(Event::SessionAuthorizationChanged(authorization));
        }
        locked
    }

    pub(super) fn security_session_finished(&mut self) {
        if let Some(authorization) = self.security.session_finished() {
            self.emit(Event::SessionAuthorizationChanged(authorization));
        }
    }

    fn apply_session_lock_effect(&mut self, effect: SessionLockEffect) {
        if effect.unlock_active_session {
            self.unlock_active_session();
        }
        if let Some(authorization) = effect.authorization {
            self.emit(Event::SessionAuthorizationChanged(authorization));
        }
    }

    fn unlock_active_session(&mut self) {
        if let Some(active) = &mut self.platform.active {
            active.vehicle.follow_session_locked(false);
        }
        self.show_now_playing();
    }

    fn security_settings_saved(&mut self, revision: u64, settings: ConnectionSecuritySettings) {
        let synced = self
            .security_settings
            .as_mut()
            .map(|store| store.tracker.on_saved(revision, settings));
        if let Some(SaveAck::Synced(settings)) = synced {
            self.emit(Event::SecuritySettingsChanged(settings));
        }
    }

    fn security_settings_save_failed(&mut self, failed: VersionedSecuritySettingsFailure) {
        let VersionedSecuritySettingsFailure { revision, failure } = failed;
        let outcome = self.security_settings.as_mut().map(|store| {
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
                let effect = self.security.settings_changed(settings);
                self.apply_session_lock_effect(effect);
                self.emit(Event::SecuritySettingsSaveFailed { failure, settings });
            }
            Some(SaveFailureOutcome::Stale) => {
                log_warning(
                    "ignoring superseded security settings save failure",
                    &failure,
                );
            }
            None => {}
        }
    }

    fn ensure_security_settings(&mut self) -> Result<&mut SecuritySettingsStore, CompositionError> {
        if self
            .security_settings
            .as_ref()
            .is_some_and(|store| !store.writable)
        {
            self.security_settings = None;
        }
        if self.security_settings.is_none() {
            let file =
                SecuritySettingsFile::locate().map_err(CompositionError::LocateSecuritySettings)?;
            let LoadedSecuritySettings {
                settings,
                failure,
                saver,
            } = file.load();
            let writable = saver.is_writable();
            let tracker = SecuritySettingsTracker::new(settings);
            if let Some(failure) = failure {
                self.emit(Event::SecuritySettingsFailed(failure));
            }
            let saved_messages = self.messages.clone();
            let saver = saver.with_on_saved(move |revision, saved| {
                saved_messages.post(WorkerMessage::Security(SecurityMessage::Saved {
                    revision,
                    settings: saved,
                }));
            });
            let report = self
                .messages
                .poster(|failed| WorkerMessage::Security(SecurityMessage::SaveFailed(failed)));
            let initial = VersionedSecuritySettings {
                revision: 0,
                settings,
            };
            let keeper = FileKeeper::start("security", initial, saver, report)
                .map_err(CompositionError::StartSecuritySettingsSaving)?;
            self.security_settings = Some(SecuritySettingsStore {
                keeper,
                writable,
                tracker,
            });
        }
        self.security_settings
            .as_mut()
            .ok_or(CompositionError::WorkerStopped)
    }

    fn current_security_settings(&self) -> ConnectionSecuritySettings {
        self.security_settings
            .as_ref()
            .map_or(ConnectionSecuritySettings::FAIL_CLOSED, |store| {
                store.tracker.current()
            })
    }

    fn read_security_settings(&mut self) -> Result<ConnectionSecuritySettings, CompositionError> {
        let store = self.ensure_security_settings()?;
        if !store.writable {
            return Err(CompositionError::SecuritySettingsUnread);
        }
        Ok(store.tracker.current())
    }

    fn set_security_settings(
        &mut self,
        settings: ConnectionSecuritySettings,
    ) -> Result<ConnectionSecuritySettings, CompositionError> {
        let writable = self.ensure_security_settings()?.writable;
        if !writable {
            self.emit(Event::SecuritySettingsFailed(
                SecuritySettingsFailure::SaveRefused,
            ));
            return Err(CompositionError::SecuritySettingsSave(
                SecuritySettingsFailure::SaveRefused,
            ));
        }
        let updated = {
            let store = self.ensure_security_settings()?;
            let staged = store.tracker.stage(settings);
            store.keeper.kept().keep(&staged);
            staged.settings
        };
        let effect = self.security.settings_changed(updated);
        self.apply_session_lock_effect(effect);
        self.emit(Event::SecuritySettingsChanged(updated));
        Ok(updated)
    }
}
