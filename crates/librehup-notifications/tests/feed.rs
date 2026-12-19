// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_notifications::{
    DeviceNotificationChange, MAX_FEED_ITEMS, MAX_ICON_BYTES, NotificationContent,
    NotificationContentMode, NotificationFeed, NotificationIcon, NotificationKey,
    NotificationSettings, NotificationTapOutcome, VehicleNotification,
};
use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy};
use librehup_shell_model::ProviderId;

fn sample(
    key: &str,
    package: &str,
    posted_at_millis: i64,
    content: NotificationContent,
) -> VehicleNotification {
    VehicleNotification {
        key: NotificationKey::new(key),
        package_name: package.to_owned(),
        app_name: format!("App {package}"),
        posted_at_millis,
        content,
        icon: None,
        locked: false,
    }
}

fn enabled_app_only() -> NotificationSettings {
    NotificationSettings::new(true, NotificationContentMode::AppOnly)
}

fn enabled_full() -> NotificationSettings {
    NotificationSettings::new(true, NotificationContentMode::FullContent)
}

#[test]
fn debug_formatting_redacts_notification_title_and_text() {
    let secret_title = "Alice Personal";
    let secret_text = "Bank code 918273";
    let content = NotificationContent::full(secret_title, secret_text);

    let compact = format!("{content:?}");
    let pretty = format!("{content:#?}");
    assert!(compact.contains("<redacted>"));
    assert!(!compact.contains(secret_title));
    assert!(!compact.contains(secret_text));
    assert!(!pretty.contains(secret_title));
    assert!(!pretty.contains(secret_text));

    let notification = sample("k1", "org.example.chat", 100, content);
    let formatted_item = format!("{notification:?}");
    assert!(!formatted_item.contains(secret_title));
    assert!(!formatted_item.contains(secret_text));

    let change = DeviceNotificationChange::Posted(notification);
    let formatted_change = format!("{change:?}");
    assert!(!formatted_change.contains(secret_title));
    assert!(!formatted_change.contains(secret_text));

    assert_eq!(format!("{:?}", NotificationContent::AppOnly), "AppOnly");
}

#[test]
fn notification_icon_enforces_size_bounds_and_compact_debug() {
    let side = NonZeroU32::MIN;
    assert!(NotificationIcon::new(Vec::new(), side, side).is_none());
    assert!(NotificationIcon::new(vec![0xAA; MAX_ICON_BYTES + 1], side, side).is_none());

    let valid = NotificationIcon::new(vec![0x42; 16], side, side);
    assert!(valid.is_some());
    if let Some(icon) = valid {
        assert_eq!(icon.bytes().len(), 16);
        assert_eq!(icon.width(), side);
        assert_eq!(icon.height(), side);
        let debug = format!("{icon:?}");
        assert!(debug.contains("byte_len: 16"));
        assert!(!debug.contains("66, 66"));
    }
}

#[test]
fn disabled_feed_rejects_incoming_and_wipes_ram_when_toggled_off() {
    let mut feed = NotificationFeed::default();
    assert!(!feed.settings().enabled);
    assert!(!feed.upsert(sample(
        "k1",
        "org.example.chat",
        10,
        NotificationContent::full("Title", "Body"),
    )));
    assert!(feed.is_empty());

    assert!(!feed.replace_all([sample(
        "k2",
        "org.example.chat",
        20,
        NotificationContent::AppOnly,
    )]));
    assert!(feed.is_empty());

    assert!(!feed.set_settings(enabled_full()));
    assert!(feed.upsert(sample(
        "k1",
        "org.example.chat",
        10,
        NotificationContent::full("Title", "Body"),
    )));
    assert_eq!(feed.len(), 1);

    assert!(feed.set_settings(NotificationSettings::default()));
    assert!(feed.is_empty());
    assert!(!feed.set_settings(NotificationSettings::default()));
}

#[test]
fn app_only_mode_strips_on_ingest_and_strips_cached_items_on_downgrade() {
    let mut feed = NotificationFeed::new(enabled_app_only(), AppAccessPolicy::new());
    assert!(feed.upsert(sample(
        "k1",
        "org.example.chat",
        100,
        NotificationContent::full("Secret", "Message"),
    )));
    assert_eq!(
        feed.get(&NotificationKey::new("k1")).map(|n| &n.content),
        Some(&NotificationContent::AppOnly)
    );

    assert!(!feed.set_settings(enabled_full()));
    assert!(feed.upsert(sample(
        "k2",
        "org.example.mail",
        200,
        NotificationContent::full("Subject", "Body"),
    )));
    assert_eq!(
        feed.get(&NotificationKey::new("k2")).map(|n| &n.content),
        Some(&NotificationContent::full("Subject", "Body"))
    );

    assert!(feed.set_settings(enabled_app_only()));
    assert_eq!(
        feed.get(&NotificationKey::new("k2")).map(|n| &n.content),
        Some(&NotificationContent::AppOnly)
    );
    assert!(!feed.set_settings(enabled_app_only()));
}

#[test]
fn app_access_policy_drops_and_purges_hidden_and_updates_locked_live() {
    let policy = AppAccessPolicy::new()
        .with(
            AppAccessKey::package("org.example.hidden"),
            AppAccess::Hidden,
        )
        .with(
            AppAccessKey::package("org.example.locked"),
            AppAccess::Locked,
        );
    let mut feed = NotificationFeed::new(enabled_full(), policy.clone());

    assert!(!feed.upsert(sample(
        "h1",
        "org.example.hidden",
        100,
        NotificationContent::full("Hidden", "Secret"),
    )));
    assert!(feed.upsert(sample(
        "l1",
        "org.example.locked",
        200,
        NotificationContent::full("Locked", "Body"),
    )));
    assert!(feed.upsert(sample(
        "s1",
        "org.example.shown",
        300,
        NotificationContent::full("Shown", "Body"),
    )));

    assert_eq!(feed.len(), 2);
    assert_eq!(
        feed.get(&NotificationKey::new("l1")).map(|n| n.locked),
        Some(true)
    );
    assert_eq!(
        feed.get(&NotificationKey::new("s1")).map(|n| n.locked),
        Some(false)
    );

    let updated_policy = policy
        .with(
            AppAccessKey::package("org.example.shown"),
            AppAccess::Hidden,
        )
        .with(
            AppAccessKey::package("org.example.locked"),
            AppAccess::Shown,
        );
    assert!(feed.set_app_access(updated_policy));

    assert_eq!(feed.len(), 1);
    assert!(feed.get(&NotificationKey::new("s1")).is_none());
    assert_eq!(
        feed.get(&NotificationKey::new("l1")).map(|n| n.locked),
        Some(false)
    );

    let relocked = AppAccessPolicy::new().with(
        AppAccessKey::package("org.example.locked"),
        AppAccess::Locked,
    );
    assert!(feed.set_app_access(relocked));
    assert_eq!(
        feed.get(&NotificationKey::new("l1")).map(|n| n.locked),
        Some(true)
    );
}

#[test]
fn tap_resolution_respects_locked_hidden_and_disabled_states() {
    let policy = AppAccessPolicy::new().with(
        AppAccessKey::package("org.example.locked"),
        AppAccess::Locked,
    );
    let mut feed = NotificationFeed::new(enabled_full(), policy);

    assert!(feed.upsert(sample(
        "shown",
        "org.example.shown",
        10,
        NotificationContent::AppOnly,
    )));
    assert!(feed.upsert(sample(
        "locked",
        "org.example.locked",
        20,
        NotificationContent::AppOnly,
    )));

    assert_eq!(
        feed.resolve_tap(&NotificationKey::new("shown")),
        NotificationTapOutcome::OpenApp {
            package_name: "org.example.shown".to_owned(),
        }
    );
    assert_eq!(
        feed.resolve_tap(&NotificationKey::new("locked")),
        NotificationTapOutcome::RequireUnlock {
            package_name: "org.example.locked".to_owned(),
        }
    );
    assert_eq!(
        feed.resolve_tap(&NotificationKey::new("missing")),
        NotificationTapOutcome::Ignored
    );

    assert!(feed.set_settings(NotificationSettings::default()));
    assert_eq!(
        feed.resolve_tap(&NotificationKey::new("shown")),
        NotificationTapOutcome::Ignored
    );
}

#[test]
fn ordering_deduplication_bounding_dismiss_and_clear() {
    let mut feed = NotificationFeed::new(enabled_full(), AppAccessPolicy::new());
    for index in 0..30_i64 {
        assert!(feed.upsert(sample(
            &format!("k{index}"),
            "org.example.chat",
            index * 10,
            NotificationContent::full(format!("T{index}"), "Body"),
        )));
    }
    assert_eq!(feed.len(), MAX_FEED_ITEMS);
    assert_eq!(feed.items()[0].key, NotificationKey::new("k29"));
    assert_eq!(
        feed.items()[MAX_FEED_ITEMS - 1].key,
        NotificationKey::new("k6")
    );

    assert!(!feed.upsert(sample(
        "ancient",
        "org.example.chat",
        1,
        NotificationContent::AppOnly,
    )));

    assert!(feed.upsert(sample(
        "k6",
        "org.example.chat",
        9_999,
        NotificationContent::full("Updated", "Now newest"),
    )));
    assert_eq!(feed.items()[0].key, NotificationKey::new("k6"));
    assert_eq!(feed.len(), MAX_FEED_ITEMS);

    assert!(feed.dismiss(&NotificationKey::new("k6")));
    assert!(!feed.dismiss(&NotificationKey::new("k6")));
    assert!(feed.remove(&NotificationKey::new("k29")));

    assert!(feed.dismiss_all());
    assert!(feed.is_empty());
    assert!(!feed.dismiss_all());

    assert!(feed.replace_all([
        sample("a", "org.example.one", 10, NotificationContent::AppOnly),
        sample("b", "org.example.two", 30, NotificationContent::AppOnly),
        sample("a", "org.example.one", 50, NotificationContent::AppOnly),
    ]));
    assert_eq!(feed.len(), 2);
    assert_eq!(feed.items()[0].key, NotificationKey::new("a"));
    assert_eq!(feed.items()[1].key, NotificationKey::new("b"));

    assert!(feed.clear());
    assert!(feed.is_empty());
    assert!(!feed.clear());
}

#[test]
fn provider_access_rules_hide_and_lock_notifications_by_owning_package() {
    let hidden_provider = ProviderId::new("org.example.music/.Projected");
    let locked_provider = ProviderId::new("org.example.nav/org.example.nav.Service");
    let policy = AppAccessPolicy::new()
        .with(AppAccessKey::provider(hidden_provider), AppAccess::Hidden)
        .with(
            AppAccessKey::provider(locked_provider.clone()),
            AppAccess::Locked,
        );
    let mut feed = NotificationFeed::new(enabled_full(), policy);

    assert!(!feed.upsert(sample(
        "m1",
        "org.example.music",
        100,
        NotificationContent::full("Track", "Playing"),
    )));
    assert!(feed.upsert(sample(
        "n1",
        "org.example.nav",
        200,
        NotificationContent::full("Turn left", "In 200 m"),
    )));
    assert_eq!(feed.len(), 1);
    assert_eq!(
        feed.get(&NotificationKey::new("n1")).map(|n| n.locked),
        Some(true)
    );
    assert_eq!(
        feed.resolve_tap(&NotificationKey::new("n1")),
        NotificationTapOutcome::RequireUnlock {
            package_name: "org.example.nav".to_owned(),
        }
    );

    let updated =
        AppAccessPolicy::new().with(AppAccessKey::provider(locked_provider), AppAccess::Hidden);
    assert!(feed.set_app_access(updated));
    assert!(feed.is_empty());
}

#[test]
fn unavailable_app_access_policy_fails_closed_until_valid_policy_loads() {
    let mut feed = NotificationFeed::new_app_access_unavailable(enabled_full());
    assert!(!feed.has_app_access());
    assert!(!feed.upsert(sample(
        "k1",
        "org.example.chat",
        100,
        NotificationContent::full("Alice", "Secret"),
    )));
    assert!(feed.is_empty());

    assert!(!feed.set_app_access(AppAccessPolicy::new()));
    assert!(feed.has_app_access());
    assert!(feed.upsert(sample(
        "k1",
        "org.example.chat",
        100,
        NotificationContent::full("Alice", "Secret"),
    )));
    assert_eq!(feed.len(), 1);

    assert!(feed.set_app_access_unavailable());
    assert!(feed.is_empty());
    assert_eq!(
        feed.resolve_tap(&NotificationKey::new("k1")),
        NotificationTapOutcome::Ignored
    );
    assert!(!feed.replace_all([sample(
        "k2",
        "org.example.chat",
        200,
        NotificationContent::AppOnly,
    )]));
    assert!(feed.is_empty());
}

#[test]
fn take_all_keys_drains_only_present_keys_and_inplace_upsert_skips_noops() {
    let mut feed = NotificationFeed::new(enabled_full(), AppAccessPolicy::new());
    let first = sample(
        "k1",
        "org.example.a",
        100,
        NotificationContent::full("A", "1"),
    );
    let second = sample(
        "k2",
        "org.example.b",
        200,
        NotificationContent::full("B", "2"),
    );

    assert!(feed.upsert(first.clone()));
    assert!(!feed.upsert(first));
    assert!(feed.upsert(second));

    let keys = feed.take_all_keys();
    assert_eq!(
        keys,
        vec![NotificationKey::new("k2"), NotificationKey::new("k1")]
    );
    assert!(feed.is_empty());
    assert_eq!(feed.take_all_keys(), Vec::new());
}
