// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_notifications::{
    NotificationContent, NotificationContentMode, NotificationKey, NotificationSettings,
    NotificationTapOutcome, VehicleNotification,
};
use librehup_projection_api::SessionId;
use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy};
use librehup_shell_model::ProviderId;
use librehup_templated_apps::TemplatedAppId;

use super::{ListenerBridgeConfig, NotificationTapDispatch, NotificationsSession};

fn enabled_full() -> NotificationSettings {
    NotificationSettings::new(true, NotificationContentMode::FullContent)
}

fn sample(key: &str, package: &str, posted_at_millis: i64) -> VehicleNotification {
    VehicleNotification {
        key: NotificationKey::new(key),
        package_name: package.to_owned(),
        app_name: format!("App {package}"),
        posted_at_millis,
        content: NotificationContent::full("Title", "Message"),
        icon: None,
        locked: false,
    }
}

#[test]
fn bridge_stays_unbound_until_enabled_vehicle_connected_and_policy_loaded() {
    let mut session = NotificationsSession::new();
    let hidden_provider = ProviderId::new("org.example.secret/.Projected");
    let policy = AppAccessPolicy::new()
        .with(
            AppAccessKey::package("org.example.hidden"),
            AppAccess::Hidden,
        )
        .with(AppAccessKey::provider(hidden_provider), AppAccess::Hidden);

    assert!(!session.configure_for_launch(enabled_full(), Some(policy.clone())));
    assert_eq!(
        session.bridge_config(),
        ListenerBridgeConfig {
            active: false,
            content_mode: NotificationContentMode::FullContent,
            hidden_packages: vec![
                "org.example.hidden".to_owned(),
                "org.example.secret".to_owned(),
            ],
        }
    );

    assert!(!session.session_started(SessionId::new(1), enabled_full(), Some(policy)));
    assert!(session.bridge_config().active);

    assert_eq!(session.session_finished(SessionId::new(1)), Some(false));
    assert!(!session.bridge_config().active);
}

#[test]
fn unreadable_app_access_policy_fails_closed_even_when_vehicle_connected() {
    let mut session = NotificationsSession::new();
    let id = SessionId::new(1);

    assert!(!session.session_started(id, enabled_full(), None));
    assert!(!session.has_app_access());
    assert!(!session.bridge_config().active);
    assert!(!session.apply_device_posted(sample("k1", "org.example.chat", 100)));
    assert_eq!(session.items(), []);

    assert!(!session.set_app_access(Some(AppAccessPolicy::new())));
    assert!(session.has_app_access());
    assert!(session.bridge_config().active);
    assert!(session.apply_device_posted(sample("k1", "org.example.chat", 100)));
    assert_eq!(session.items().len(), 1);

    assert!(session.set_app_access(None));
    assert_eq!(session.items(), []);
    assert!(!session.bridge_config().active);
}

#[test]
fn stale_session_finished_does_not_wipe_active_session_feed() {
    let mut session = NotificationsSession::new();
    let old_id = SessionId::new(1);
    let current_id = SessionId::new(2);

    assert!(!session.session_started(old_id, enabled_full(), Some(AppAccessPolicy::new())));
    assert!(session.apply_device_posted(sample("old", "org.example.chat", 10)));

    assert!(session.session_started(current_id, enabled_full(), Some(AppAccessPolicy::new())));
    assert!(session.apply_device_posted(sample("live", "org.example.chat", 20)));
    assert_eq!(session.items().len(), 1);

    assert_eq!(session.session_finished(old_id), None);
    assert_eq!(session.items().len(), 1);
    assert_eq!(session.items()[0].key, NotificationKey::new("live"));
    assert!(session.bridge_config().active);

    assert_eq!(session.session_finished(current_id), Some(true));
    assert_eq!(session.items(), []);
    assert!(!session.bridge_config().active);
}

#[test]
fn dismiss_and_dismiss_all_scope_to_forwarded_feed_keys_only() {
    let mut session = NotificationsSession::new();
    let id = SessionId::new(7);
    assert!(!session.session_started(id, enabled_full(), Some(AppAccessPolicy::new())));
    assert!(session.apply_device_posted(sample("k1", "org.example.a", 100)));
    assert!(session.apply_device_posted(sample("k2", "org.example.b", 200)));

    assert_eq!(
        session.dismiss(SessionId::new(99), &NotificationKey::new("k1")),
        None
    );
    assert_eq!(
        session.dismiss(id, &NotificationKey::new("unseen-otp")),
        Some(false)
    );
    assert_eq!(session.items().len(), 2);

    assert_eq!(session.dismiss(id, &NotificationKey::new("k1")), Some(true));
    assert_eq!(
        session.dismiss(id, &NotificationKey::new("k1")),
        Some(false)
    );

    assert_eq!(
        session.dismiss_all(id),
        Some(vec![NotificationKey::new("k2")])
    );
    assert_eq!(session.items(), []);
    assert_eq!(session.dismiss_all(id), Some(Vec::new()));
}

#[test]
fn tap_routing_dispatches_open_or_unlock_prompt_and_ignores_hidden_apps() {
    let music_provider = ProviderId::new("org.example.music/.Projected");
    let locked_provider = ProviderId::new("org.example.nav/.Projected");
    let mismatched_provider = ProviderId::new("org.example.mail/.Projected");
    let chat_templated = TemplatedAppId::new("org.example.chat", ".CarService");
    let shown_templated = TemplatedAppId::new("org.example.notes", ".CarService");

    let policy = AppAccessPolicy::new()
        .with(
            AppAccessKey::provider(locked_provider.clone()),
            AppAccess::Locked,
        )
        .with(AppAccessKey::package("org.example.chat"), AppAccess::Locked)
        .with(AppAccessKey::package("org.example.mail"), AppAccess::Locked)
        .with(
            AppAccessKey::package("org.example.hidden"),
            AppAccess::Hidden,
        );

    let mut session = NotificationsSession::new();
    let id = SessionId::new(3);
    assert!(!session.session_started(id, enabled_full(), Some(policy)));
    assert!(session.apply_device_posted(sample("music", "org.example.music", 10)));
    assert!(session.apply_device_posted(sample("nav", "org.example.nav", 20)));
    assert!(session.apply_device_posted(sample("chat", "org.example.chat", 30)));
    assert!(session.apply_device_posted(sample("notes", "org.example.notes", 40)));
    assert!(session.apply_device_posted(sample("mail", "org.example.mail", 50)));
    assert!(!session.apply_device_posted(sample("hidden", "org.example.hidden", 60)));

    let projected = [
        music_provider.clone(),
        locked_provider.clone(),
        mismatched_provider,
    ];
    let templated = [chat_templated.clone(), shown_templated.clone()];

    let music_tap = session.resolve_tap(id, &NotificationKey::new("music"), &projected, &templated);
    assert_eq!(
        music_tap.as_ref().map(|res| (&res.outcome, &res.dispatch)),
        Some((
            &NotificationTapOutcome::OpenApp {
                package_name: "org.example.music".to_owned(),
            },
            &Some(NotificationTapDispatch::OpenProjectedApp(music_provider)),
        ))
    );

    let notes_tap = session.resolve_tap(id, &NotificationKey::new("notes"), &projected, &templated);
    assert_eq!(
        notes_tap.as_ref().map(|res| (&res.outcome, &res.dispatch)),
        Some((
            &NotificationTapOutcome::OpenApp {
                package_name: "org.example.notes".to_owned(),
            },
            &Some(NotificationTapDispatch::OpenTemplatedApp(shown_templated)),
        ))
    );

    let nav_tap = session.resolve_tap(id, &NotificationKey::new("nav"), &projected, &templated);
    assert_eq!(
        nav_tap.as_ref().map(|res| (&res.outcome, &res.dispatch)),
        Some((
            &NotificationTapOutcome::RequireUnlock {
                package_name: "org.example.nav".to_owned(),
            },
            &Some(NotificationTapDispatch::OpenProjectedApp(locked_provider)),
        ))
    );

    let chat_tap = session.resolve_tap(id, &NotificationKey::new("chat"), &projected, &templated);
    assert_eq!(
        chat_tap.as_ref().map(|res| (&res.outcome, &res.dispatch)),
        Some((
            &NotificationTapOutcome::RequireUnlock {
                package_name: "org.example.chat".to_owned(),
            },
            &Some(NotificationTapDispatch::OpenTemplatedApp(chat_templated)),
        ))
    );

    let mail_tap = session.resolve_tap(id, &NotificationKey::new("mail"), &projected, &templated);
    assert_eq!(
        mail_tap.as_ref().map(|res| (&res.outcome, &res.dispatch)),
        Some((
            &NotificationTapOutcome::RequireUnlock {
                package_name: "org.example.mail".to_owned(),
            },
            &None,
        ))
    );

    let hidden_tap =
        session.resolve_tap(id, &NotificationKey::new("hidden"), &projected, &templated);
    assert_eq!(
        hidden_tap.as_ref().map(|res| (&res.outcome, &res.dispatch)),
        Some((&NotificationTapOutcome::Ignored, &None))
    );
}

#[test]
fn settings_downgrade_snapshot_removal_disconnect_and_ram_wipe_behave_consistently() {
    let mut session = NotificationsSession::new();
    let id = SessionId::new(11);
    assert!(!session.session_started(id, enabled_full(), Some(AppAccessPolicy::new())));

    assert!(session.apply_device_snapshot(vec![
        sample("a", "org.example.a", 10),
        sample("b", "org.example.b", 20),
    ]));
    assert_eq!(session.items().len(), 2);

    assert!(session.set_settings(NotificationSettings::new(
        true,
        NotificationContentMode::AppOnly,
    )));
    assert!(
        session
            .items()
            .iter()
            .all(|item| item.content == NotificationContent::AppOnly)
    );

    assert!(session.apply_device_removed(&NotificationKey::new("a")));
    assert_eq!(session.items().len(), 1);

    assert!(session.apply_device_disconnected());
    assert_eq!(session.items(), []);

    assert!(session.apply_device_posted(sample("c", "org.example.c", 30)));
    assert_eq!(session.items().len(), 1);
    session.clear_ram();
    assert_eq!(session.items(), []);
}
