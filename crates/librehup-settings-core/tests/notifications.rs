// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{
    NotificationAccessStatus, NotificationContentMode, NotificationSettings,
};

#[test]
fn notification_settings_default_to_disabled_and_app_only() {
    let settings = NotificationSettings::default();
    assert!(!settings.enabled);
    assert_eq!(settings.content_mode, NotificationContentMode::AppOnly);
    assert_eq!(
        NotificationContentMode::ALL,
        [
            NotificationContentMode::AppOnly,
            NotificationContentMode::FullContent,
        ]
    );
}

#[test]
fn notification_settings_builders_update_one_field_at_a_time() {
    let enabled = NotificationSettings::default().with_enabled(true);
    assert!(enabled.enabled);
    assert_eq!(enabled.content_mode, NotificationContentMode::AppOnly);

    let full = enabled.with_content_mode(NotificationContentMode::FullContent);
    assert!(full.enabled);
    assert_eq!(full.content_mode, NotificationContentMode::FullContent);

    let disabled = full.with_enabled(false);
    assert!(!disabled.enabled);
    assert_eq!(disabled.content_mode, NotificationContentMode::FullContent);
}

#[test]
fn notification_access_status_derives_from_enabled_and_permission() {
    let disabled = NotificationSettings::default();
    let enabled = disabled.with_enabled(true);

    assert_eq!(
        NotificationAccessStatus::from_state(disabled, false),
        NotificationAccessStatus::Disabled
    );
    assert_eq!(
        NotificationAccessStatus::from_state(disabled, true),
        NotificationAccessStatus::Disabled
    );
    assert_eq!(
        NotificationAccessStatus::from_state(enabled, false),
        NotificationAccessStatus::PermissionRequired
    );
    assert_eq!(
        NotificationAccessStatus::from_state(enabled, true),
        NotificationAccessStatus::Active
    );
}

#[test]
fn notification_settings_strictest_never_raises_visibility_or_re_enables() {
    let disabled_app_only = NotificationSettings::new(false, NotificationContentMode::AppOnly);
    let disabled_full = NotificationSettings::new(false, NotificationContentMode::FullContent);
    let enabled_app_only = NotificationSettings::new(true, NotificationContentMode::AppOnly);
    let enabled_full = NotificationSettings::new(true, NotificationContentMode::FullContent);

    assert_eq!(enabled_full.strictest(disabled_full), disabled_full);
    assert_eq!(disabled_full.strictest(enabled_full), disabled_full);
    assert_eq!(enabled_full.strictest(enabled_app_only), enabled_app_only);
    assert_eq!(enabled_app_only.strictest(enabled_full), enabled_app_only);
    assert_eq!(disabled_full.strictest(enabled_app_only), disabled_app_only);
}
