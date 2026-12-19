// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::ConnectionSecuritySettings;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionAuthorization {
    Inactive,
    Locked,
    Unlocked { relock_armed: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SessionLockEffect {
    pub(crate) unlock_active_session: bool,
    pub(crate) authorization: Option<SessionAuthorization>,
}

#[derive(Debug)]
pub(crate) struct SessionSecurityState {
    device_locked: bool,
    session_active: bool,
    session_locked: bool,
    last_authorization: Option<SessionAuthorization>,
}

impl Default for SessionSecurityState {
    fn default() -> Self {
        Self::new(true)
    }
}

impl SessionSecurityState {
    #[must_use]
    pub(crate) const fn new(device_locked: bool) -> Self {
        Self {
            device_locked,
            session_active: false,
            session_locked: false,
            last_authorization: None,
        }
    }

    #[must_use]
    pub(crate) const fn device_locked(&self) -> bool {
        self.device_locked
    }

    #[must_use]
    pub(crate) const fn is_session_locked(&self) -> bool {
        self.session_locked
    }

    #[must_use]
    pub(crate) const fn authorization(
        &self,
        settings: ConnectionSecuritySettings,
    ) -> SessionAuthorization {
        if !self.session_active {
            SessionAuthorization::Inactive
        } else if self.session_locked {
            SessionAuthorization::Locked
        } else {
            SessionAuthorization::Unlocked {
                relock_armed: settings.effective_relock_when_set_down(),
            }
        }
    }

    pub(crate) fn launch_authorization(
        &mut self,
        settings: ConnectionSecuritySettings,
    ) -> SessionAuthorization {
        let next = self.authorization(settings);
        self.last_authorization = Some(next);
        next
    }

    pub(crate) fn device_lock_changed(
        &mut self,
        locked: bool,
        settings: ConnectionSecuritySettings,
    ) -> SessionLockEffect {
        self.device_locked = locked;
        let unlock_active_session = !locked && self.session_locked;
        if unlock_active_session {
            self.session_locked = false;
        }
        SessionLockEffect {
            unlock_active_session,
            authorization: self.take_authorization_update(settings),
        }
    }

    pub(crate) fn session_started(
        &mut self,
        normal_mode: bool,
        settings: ConnectionSecuritySettings,
    ) -> (bool, Option<SessionAuthorization>) {
        self.session_active = normal_mode;
        self.session_locked = normal_mode && settings.require_unlock && self.device_locked;
        (
            self.session_locked,
            self.take_authorization_update(settings),
        )
    }

    pub(crate) fn session_finished(&mut self) -> Option<SessionAuthorization> {
        self.session_active = false;
        self.session_locked = false;
        self.record_authorization(SessionAuthorization::Inactive)
    }

    pub(crate) fn settings_changed(
        &mut self,
        settings: ConnectionSecuritySettings,
    ) -> SessionLockEffect {
        let unlock_active_session = !settings.require_unlock && self.session_locked;
        if unlock_active_session {
            self.session_locked = false;
        }
        SessionLockEffect {
            unlock_active_session,
            authorization: self.take_authorization_update(settings),
        }
    }

    fn take_authorization_update(
        &mut self,
        settings: ConnectionSecuritySettings,
    ) -> Option<SessionAuthorization> {
        self.record_authorization(self.authorization(settings))
    }

    fn record_authorization(&mut self, next: SessionAuthorization) -> Option<SessionAuthorization> {
        if self.last_authorization == Some(next) {
            None
        } else {
            self.last_authorization = Some(next);
            Some(next)
        }
    }
}

#[cfg(test)]
mod tests {
    use librehup_settings_core::ConnectionSecuritySettings;

    use super::{SessionAuthorization, SessionLockEffect, SessionSecurityState};

    #[test]
    fn default_starts_fail_closed_with_device_locked() {
        let mut state = SessionSecurityState::default();
        let require_unlock = ConnectionSecuritySettings::new(true, true);

        assert!(state.device_locked());
        assert!(!state.is_session_locked());
        assert_eq!(
            state.authorization(require_unlock),
            SessionAuthorization::Inactive
        );

        let (locked, auth) = state.session_started(true, require_unlock);
        assert!(locked);
        assert!(state.is_session_locked());
        assert_eq!(auth, Some(SessionAuthorization::Locked));
        assert_eq!(
            state.authorization(require_unlock),
            SessionAuthorization::Locked
        );
    }

    #[test]
    fn starting_unlocked_or_with_require_unlock_disabled_does_not_lock_session() {
        let require_unlock_relock = ConnectionSecuritySettings::new(true, true);
        let require_unlock_no_relock = ConnectionSecuritySettings::new(true, false);
        let open = ConnectionSecuritySettings::new(false, true);

        let mut unlocked_device = SessionSecurityState::new(false);
        assert_eq!(
            unlocked_device.session_started(true, require_unlock_relock),
            (
                false,
                Some(SessionAuthorization::Unlocked { relock_armed: true })
            )
        );
        assert!(!unlocked_device.is_session_locked());

        let mut unlocked_no_relock = SessionSecurityState::new(false);
        assert_eq!(
            unlocked_no_relock.session_started(true, require_unlock_no_relock),
            (
                false,
                Some(SessionAuthorization::Unlocked {
                    relock_armed: false
                })
            )
        );

        let mut locked_device_open_policy = SessionSecurityState::new(true);
        assert_eq!(
            locked_device_open_policy.session_started(true, open),
            (
                false,
                Some(SessionAuthorization::Unlocked {
                    relock_armed: false
                })
            )
        );
    }

    #[test]
    fn unlocking_once_keeps_session_unlocked_across_subsequent_phone_relocks() {
        let settings = ConnectionSecuritySettings::new(true, true);
        let mut state = SessionSecurityState::default();

        assert_eq!(
            state.session_started(true, settings),
            (true, Some(SessionAuthorization::Locked))
        );

        assert_eq!(
            state.device_lock_changed(false, settings),
            SessionLockEffect {
                unlock_active_session: true,
                authorization: Some(SessionAuthorization::Unlocked { relock_armed: true }),
            }
        );
        assert!(!state.device_locked());
        assert!(!state.is_session_locked());

        assert_eq!(
            state.device_lock_changed(true, settings),
            SessionLockEffect {
                unlock_active_session: false,
                authorization: None,
            }
        );
        assert!(state.device_locked());
        assert!(!state.is_session_locked());
        assert_eq!(
            state.authorization(settings),
            SessionAuthorization::Unlocked { relock_armed: true }
        );

        assert_eq!(
            state.session_finished(),
            Some(SessionAuthorization::Inactive)
        );
        assert_eq!(state.session_finished(), None);

        assert_eq!(
            state.session_started(true, settings),
            (true, Some(SessionAuthorization::Locked))
        );
        assert!(state.is_session_locked());
    }

    #[test]
    fn turning_require_unlock_off_unlocks_active_gated_session_and_disarms_relock() {
        let gated = ConnectionSecuritySettings::new(true, true);
        let open = ConnectionSecuritySettings::new(false, true);
        let mut state = SessionSecurityState::new(true);

        assert_eq!(
            state.session_started(true, gated),
            (true, Some(SessionAuthorization::Locked))
        );

        assert_eq!(
            state.settings_changed(open),
            SessionLockEffect {
                unlock_active_session: true,
                authorization: Some(SessionAuthorization::Unlocked {
                    relock_armed: false
                }),
            }
        );
        assert!(!state.is_session_locked());
        assert_eq!(
            state.authorization(open),
            SessionAuthorization::Unlocked {
                relock_armed: false
            }
        );

        assert_eq!(
            state.settings_changed(gated),
            SessionLockEffect {
                unlock_active_session: false,
                authorization: Some(SessionAuthorization::Unlocked { relock_armed: true }),
            }
        );
        assert!(!state.is_session_locked());
    }

    #[test]
    fn safe_mode_session_remains_inactive_and_launch_forces_authorization_report() {
        let settings = ConnectionSecuritySettings::new(true, true);
        let mut state = SessionSecurityState::new(true);

        assert_eq!(
            state.launch_authorization(settings),
            SessionAuthorization::Inactive
        );
        assert_eq!(state.session_started(false, settings), (false, None));
        assert!(!state.is_session_locked());

        assert_eq!(
            state.session_started(true, settings),
            (true, Some(SessionAuthorization::Locked))
        );
        assert_eq!(
            state.launch_authorization(settings),
            SessionAuthorization::Locked
        );
        assert_eq!(
            state.session_started(false, settings),
            (false, Some(SessionAuthorization::Inactive))
        );
    }
}
