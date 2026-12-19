// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, ManagedApp, ManagedAppIcon, deduplicate_managed_apps,
};
use librehup_shell_model::{ActivityName, HostedApp, ProviderId};
use librehup_templated_apps::TemplatedAppId;

#[test]
fn empty_policy_shows_every_app_by_default() {
    let policy = AppAccessPolicy::new();
    let activity = HostedApp::Activity(ActivityName::new("org.example.chat", ".Main"));
    let templated = HostedApp::TemplatedApp(TemplatedAppId::new("org.example.chat", ".Car"));
    let projected = HostedApp::Projected(ProviderId::new("org.example.nav/Service"));

    assert!(policy.is_empty());
    assert_eq!(policy.access_of(&activity), AppAccess::Shown);
    assert_eq!(policy.access_of(&templated), AppAccess::Shown);
    assert_eq!(policy.access_of(&projected), AppAccess::Shown);
    assert!(!policy.is_locked(&activity));
    assert!(!policy.is_hidden(&activity));
}

#[test]
fn package_rule_protects_both_activity_and_templated_entries_of_the_same_app() {
    let policy =
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked);
    let activity = HostedApp::Activity(ActivityName::new("org.example.chat", ".Main"));
    let templated = HostedApp::TemplatedApp(TemplatedAppId::new("org.example.chat", ".CarService"));
    let other = HostedApp::Activity(ActivityName::new("org.example.other", ".Main"));

    assert!(policy.is_locked(&activity));
    assert!(policy.is_locked(&templated));
    assert_eq!(policy.access_of(&other), AppAccess::Shown);
}

#[test]
fn provider_rule_matches_projected_app_independently_of_package_rules() {
    let provider = ProviderId::new("org.example.maps/org.example.maps.Projected");
    let policy =
        AppAccessPolicy::new().with(AppAccessKey::provider(provider.clone()), AppAccess::Hidden);
    let projected = HostedApp::Projected(provider);
    let activity = HostedApp::Activity(ActivityName::new("org.example.maps", ".Main"));

    assert!(policy.is_hidden(&projected));
    assert_eq!(policy.access_of(&activity), AppAccess::Shown);
}

#[test]
fn resetting_an_app_to_shown_removes_the_rule_and_matches_default_policy() {
    let key = AppAccessKey::package("org.example.notes");
    let locked = AppAccessPolicy::new().with(key.clone(), AppAccess::Locked);
    let restored = locked.with(key, AppAccess::Shown);

    assert_eq!(restored, AppAccessPolicy::default());
    assert!(restored.is_empty());
    assert_eq!(restored.len(), 0);
}

#[test]
fn from_rules_deduplicates_by_key_keeping_last_value_and_omits_shown() {
    let chat = AppAccessKey::package("org.example.chat");
    let maps = AppAccessKey::package("org.example.maps");
    let policy = AppAccessPolicy::from_rules([
        (chat.clone(), AppAccess::Locked),
        (chat.clone(), AppAccess::Hidden),
        (maps.clone(), AppAccess::Shown),
    ]);

    assert_eq!(policy.len(), 1);
    assert_eq!(policy.access(&chat), AppAccess::Hidden);
    assert_eq!(policy.access(&maps), AppAccess::Shown);
}

fn sample_icon(bytes: &[u8]) -> Option<ManagedAppIcon> {
    let side = NonZeroU32::new(48)?;
    ManagedAppIcon::new(bytes.to_vec(), side, side)
}

#[test]
fn app_access_next_cycles_shown_locked_hidden_shown() {
    assert_eq!(AppAccess::Shown.next(), AppAccess::Locked);
    assert_eq!(AppAccess::Locked.next(), AppAccess::Hidden);
    assert_eq!(AppAccess::Hidden.next(), AppAccess::Shown);
}

#[test]
fn managed_app_icon_rejects_empty_png_bytes() {
    let side = NonZeroU32::MIN;
    assert_eq!(ManagedAppIcon::new(Vec::<u8>::new(), side, side), None);
    let valid = ManagedAppIcon::new(vec![0x89, b'P', b'N', b'G'], side, side);
    assert!(valid.is_some());
}

#[test]
fn deduplicate_managed_apps_merges_duplicate_keys_preserves_icons_and_sorts_alphabetically() {
    let chat_icon = sample_icon(&[1, 2, 3, 4]);
    let zeta_first_icon = sample_icon(&[5, 6, 7, 8]);
    let zeta_second_icon = sample_icon(&[9, 10, 11, 12]);

    let apps = deduplicate_managed_apps([
        ManagedApp {
            key: AppAccessKey::package("org.example.zeta"),
            label: "Zeta".to_owned(),
            icon: zeta_first_icon.clone(),
        },
        ManagedApp {
            key: AppAccessKey::package("org.example.zeta"),
            label: "Zeta Second".to_owned(),
            icon: zeta_second_icon,
        },
        ManagedApp {
            key: AppAccessKey::package("org.example.chat"),
            label: "Chat".to_owned(),
            icon: None,
        },
        ManagedApp {
            key: AppAccessKey::package("org.example.chat"),
            label: "Chat Auto".to_owned(),
            icon: chat_icon.clone(),
        },
        ManagedApp {
            key: AppAccessKey::provider(ProviderId::new("org.example.alpha/Service")),
            label: "alpha".to_owned(),
            icon: None,
        },
        ManagedApp {
            key: AppAccessKey::package("org.example.blank"),
            label: "   ".to_owned(),
            icon: None,
        },
    ]);

    let labels: Vec<&str> = apps.iter().map(|app| app.label.as_str()).collect();
    assert_eq!(labels, ["alpha", "Chat", "org.example.blank", "Zeta"]);
    assert_eq!(apps[0].icon, None);
    assert_eq!(apps[1].icon, chat_icon);
    assert_eq!(apps[2].icon, None);
    assert_eq!(apps[3].icon, zeta_first_icon);
}

#[test]
fn effective_package_access_combines_package_and_provider_rules_strictest_first() {
    let music_provider = ProviderId::new("org.example.music/.Projected");
    let maps_provider = ProviderId::new("org.example.maps/org.example.maps.Nav");
    let chat_provider_a = ProviderId::new("org.example.chat/.CarA");
    let chat_provider_b = ProviderId::new("org.example.chat/.CarB");

    let policy = AppAccessPolicy::from_rules([
        (AppAccessKey::provider(music_provider), AppAccess::Hidden),
        (AppAccessKey::provider(maps_provider), AppAccess::Locked),
        (AppAccessKey::package("org.example.chat"), AppAccess::Locked),
        (AppAccessKey::provider(chat_provider_a), AppAccess::Hidden),
        (AppAccessKey::provider(chat_provider_b), AppAccess::Shown),
    ]);

    assert_eq!(
        policy.effective_package_access("org.example.music"),
        AppAccess::Hidden
    );
    assert_eq!(
        policy.effective_package_access("org.example.maps"),
        AppAccess::Locked
    );
    assert_eq!(
        policy.effective_package_access("org.example.chat"),
        AppAccess::Hidden
    );
    assert_eq!(
        policy.effective_package_access("org.example.other"),
        AppAccess::Shown
    );

    let hidden = policy.hidden_packages();
    assert!(hidden.contains("org.example.music"));
    assert!(hidden.contains("org.example.chat"));
    assert!(!hidden.contains("org.example.maps"));
}

#[test]
fn lock_all_locks_all_non_hidden_apps_while_preserving_hidden_and_raw_rules() {
    let chat_key = AppAccessKey::package("org.example.chat");
    let notes_key = AppAccessKey::package("org.example.notes");
    let maps_provider = ProviderId::new("org.example.maps/.Projected");
    let maps_key = AppAccessKey::provider(maps_provider.clone());
    let plain_key = AppAccessKey::package("org.example.plain");

    let base = AppAccessPolicy::from_rules([
        (chat_key.clone(), AppAccess::Locked),
        (notes_key.clone(), AppAccess::Hidden),
    ]);
    assert!(!base.lock_all());
    assert_eq!(base.rule_counts(), (1, 1));

    let locked_all = base.with_lock_all(true);
    assert!(locked_all.lock_all());
    assert!(!locked_all.is_empty());
    assert!(!locked_all.is_default());
    assert_eq!(locked_all.rule_counts(), (1, 1));

    assert_eq!(locked_all.access(&chat_key), AppAccess::Locked);
    assert_eq!(locked_all.access(&notes_key), AppAccess::Hidden);
    assert_eq!(locked_all.access(&maps_key), AppAccess::Locked);
    assert_eq!(locked_all.access(&plain_key), AppAccess::Locked);
    assert_eq!(
        locked_all.access_of_package("org.example.plain"),
        AppAccess::Locked
    );
    assert_eq!(
        locked_all.access_of_provider(&maps_provider),
        AppAccess::Locked
    );
    assert_eq!(
        locked_all.effective_package_access("org.example.notes"),
        AppAccess::Hidden
    );
    assert_eq!(
        locked_all.effective_package_access("org.example.plain"),
        AppAccess::Locked
    );

    let plain_activity = HostedApp::Activity(ActivityName::new("org.example.plain", ".Main"));
    let notes_activity = HostedApp::Activity(ActivityName::new("org.example.notes", ".Main"));
    assert!(locked_all.is_locked(&plain_activity));
    assert!(!locked_all.is_hidden(&plain_activity));
    assert!(locked_all.is_hidden(&notes_activity));
    assert!(!locked_all.is_locked(&notes_activity));

    assert_eq!(locked_all.rule(&chat_key), AppAccess::Locked);
    assert_eq!(locked_all.rule(&notes_key), AppAccess::Hidden);
    assert_eq!(locked_all.rule(&plain_key), AppAccess::Shown);
    let raw_rules: Vec<(AppAccessKey, AppAccess)> = locked_all
        .iter()
        .map(|(key, access)| (key.clone(), access))
        .collect();
    assert_eq!(
        raw_rules,
        vec![
            (chat_key.clone(), AppAccess::Locked),
            (notes_key.clone(), AppAccess::Hidden),
        ]
    );

    let unlocked_all = locked_all.with_lock_all(false);
    assert_eq!(unlocked_all, base);
    assert_eq!(unlocked_all.access(&plain_key), AppAccess::Shown);
    assert_eq!(unlocked_all.access(&chat_key), AppAccess::Locked);
    assert_eq!(unlocked_all.access(&notes_key), AppAccess::Hidden);

    let only_lock_all = AppAccessPolicy::from_parts(true, []);
    assert!(only_lock_all.is_empty());
    assert!(!only_lock_all.is_default());
    assert_eq!(only_lock_all.len(), 0);
    assert_eq!(only_lock_all.rule_counts(), (0, 0));
    assert!(only_lock_all.with_lock_all(false).is_empty());
    assert!(only_lock_all.with_lock_all(false).is_default());
}

#[test]
fn strictest_policy_unions_lock_all_and_keeps_strictest_rule_per_key() {
    let chat = AppAccessKey::package("org.example.chat");
    let maps = AppAccessKey::package("org.example.maps");
    let notes = AppAccessKey::package("org.example.notes");

    let left = AppAccessPolicy::from_parts(
        false,
        [
            (chat.clone(), AppAccess::Locked),
            (maps.clone(), AppAccess::Hidden),
        ],
    );
    let right = AppAccessPolicy::from_parts(
        true,
        [
            (chat.clone(), AppAccess::Hidden),
            (notes.clone(), AppAccess::Locked),
        ],
    );

    let combined = left.strictest(&right);
    assert_eq!(combined, right.strictest(&left));
    assert!(combined.lock_all());
    assert_eq!(combined.rule(&chat), AppAccess::Hidden);
    assert_eq!(combined.rule(&maps), AppAccess::Hidden);
    assert_eq!(combined.rule(&notes), AppAccess::Locked);
}
