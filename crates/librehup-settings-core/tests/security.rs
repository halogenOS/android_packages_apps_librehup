// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::ConnectionSecuritySettings;

#[test]
fn defaults_leave_unlock_off_and_relock_enabled_for_when_unlock_turns_on() {
    let settings = ConnectionSecuritySettings::default();

    assert!(!settings.require_unlock);
    assert!(settings.relock_when_set_down);
    assert!(!settings.effective_relock_when_set_down());
}

#[test]
fn effective_relock_requires_both_require_unlock_and_relock_when_set_down() {
    let default = ConnectionSecuritySettings::default();
    let unlocked_off_relock_off = default.with_relock_when_set_down(false);
    let unlock_on_relock_on = default.with_require_unlock(true);
    let unlock_on_relock_off = unlock_on_relock_on.with_relock_when_set_down(false);

    assert!(!default.effective_relock_when_set_down());
    assert!(!unlocked_off_relock_off.effective_relock_when_set_down());
    assert!(unlock_on_relock_on.effective_relock_when_set_down());
    assert!(!unlock_on_relock_off.effective_relock_when_set_down());

    assert_eq!(
        ConnectionSecuritySettings::new(true, true),
        unlock_on_relock_on
    );
    assert_eq!(
        ConnectionSecuritySettings::new(true, false),
        unlock_on_relock_off
    );
}

#[test]
fn fail_closed_requires_unlock_without_arming_relock() {
    let fail_closed = ConnectionSecuritySettings::FAIL_CLOSED;
    assert_eq!(fail_closed, ConnectionSecuritySettings::new(true, false));
    assert!(!fail_closed.effective_relock_when_set_down());
}

#[test]
fn strictest_keeps_each_stricter_security_flag() {
    let open = ConnectionSecuritySettings::new(false, false);
    let unlock_only = ConnectionSecuritySettings::new(true, false);
    let relock_only = ConnectionSecuritySettings::new(false, true);
    let both = ConnectionSecuritySettings::new(true, true);

    assert_eq!(open.strictest(open), open);
    assert_eq!(open.strictest(unlock_only), unlock_only);
    assert_eq!(unlock_only.strictest(open), unlock_only);
    assert_eq!(unlock_only.strictest(relock_only), both);
    assert_eq!(relock_only.strictest(unlock_only), both);
    assert_eq!(both.strictest(open), both);
}
