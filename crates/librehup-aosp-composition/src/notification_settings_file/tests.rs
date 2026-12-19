// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fs;
use std::sync::mpsc::{self, Receiver};

use librehup_settings_core::{NotificationContentMode, NotificationSettings};

use super::{
    LoadedNotificationSettings, NotificationSettingsFailure, NotificationSettingsFile,
    NotificationSettingsSaver, NotificationSettingsTracker, SaveAck, SaveFailureOutcome,
    VersionedNotificationSettings, VersionedNotificationSettingsFailure,
};
use crate::file_keeper::FileKeeper;
use crate::file_keeper::tests::reported;
use crate::private_file::PrivateFile;
use crate::private_file::tests::{scratch_directory, scratch_file};

struct OpenedStore {
    keeper: FileKeeper<NotificationSettingsSaver>,
    writable: bool,
    next_revision: u64,
    load_failure: Option<NotificationSettingsFailure>,
    save_failures: Receiver<VersionedNotificationSettingsFailure>,
    saved_settings: Receiver<(u64, NotificationSettings)>,
}

impl OpenedStore {
    fn current(&self) -> NotificationSettings {
        self.keeper.kept().current().settings
    }

    fn save(&mut self, settings: NotificationSettings) -> u64 {
        self.next_revision += 1;
        let revision = self.next_revision;
        self.keeper
            .kept()
            .keep(&VersionedNotificationSettings { revision, settings });
        revision
    }

    fn ended(
        self,
    ) -> (
        Vec<VersionedNotificationSettingsFailure>,
        Vec<(u64, NotificationSettings)>,
    ) {
        drop(self.keeper);
        (
            self.save_failures.iter().collect(),
            self.saved_settings.iter().collect(),
        )
    }
}

fn open_in(file: PrivateFile) -> OpenedStore {
    let LoadedNotificationSettings {
        settings,
        failure,
        saver,
    } = NotificationSettingsFile(file).load();
    let writable = saver.is_writable();
    let (saved_tx, saved_settings) = mpsc::channel();
    let saver = saver.with_on_saved(move |rev, saved| {
        assert!(saved_tx.send((rev, saved)).is_ok());
    });
    let (report, save_failures) = reported();
    let initial = VersionedNotificationSettings {
        revision: 0,
        settings,
    };
    let keeper = FileKeeper::start("notifications", initial, saver, report)
        .unwrap_or_else(|error| panic!("{error}"));
    OpenedStore {
        keeper,
        writable,
        next_revision: 0,
        load_failure: failure,
        save_failures,
        saved_settings,
    }
}

fn stored_text(file: &PrivateFile) -> Option<String> {
    file.read().unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn missing_file_loads_defaults_and_round_trips_changes() {
    let file = scratch_file("notifications-roundtrip");

    let mut store = open_in(file.clone());
    assert!(store.writable);
    assert!(store.load_failure.is_none());
    assert_eq!(store.current(), NotificationSettings::default());

    let enabled_full = NotificationSettings::new(true, NotificationContentMode::FullContent);
    let rev = store.save(enabled_full);
    let (save_failures, saved) = store.ended();
    assert!(save_failures.is_empty());
    assert_eq!(saved, vec![(rev, enabled_full)]);

    let reopened = open_in(file.clone());
    assert!(reopened.writable);
    assert!(reopened.load_failure.is_none());
    assert_eq!(reopened.current(), enabled_full);
    let (failures, _) = reopened.ended();
    assert!(failures.is_empty());

    let mut reset = open_in(file.clone());
    let _rev = reset.save(NotificationSettings::default());
    let (failures, _) = reset.ended();
    assert!(failures.is_empty());
    assert!(stored_text(&file).is_none());
}

#[test]
fn partial_file_defaults_absent_fields_and_preserves_unknown_keys() {
    let file = scratch_file("notifications-partial");
    file.replace("future-flag = \"keep-me\"\nenabled = true\n")
        .unwrap_or_else(|error| panic!("{error}"));

    let mut store = open_in(file.clone());
    assert!(store.writable);
    assert!(store.load_failure.is_none());
    assert_eq!(
        store.current(),
        NotificationSettings::new(true, NotificationContentMode::AppOnly)
    );

    let _rev = store.save(NotificationSettings::default());
    let (failures, _) = store.ended();
    assert!(failures.is_empty());

    let text = stored_text(&file).unwrap_or_else(|| panic!("expected file to remain"));
    assert!(text.contains("future-flag = \"keep-me\""));
    assert!(text.contains("enabled = false"));
    assert!(text.contains("content-mode = \"app-only\""));
}

#[test]
fn corrupt_or_invalid_file_is_unread_and_refuses_overwrite() {
    let file = scratch_file("notifications-corrupt");
    let broken = "content-mode = \"unknown-mode\"\n";
    file.replace(broken)
        .unwrap_or_else(|error| panic!("{error}"));

    let mut store = open_in(file.clone());
    assert!(!store.writable);
    assert!(
        store
            .load_failure
            .as_ref()
            .is_some_and(NotificationSettingsFailure::is_load_failure)
    );
    assert_eq!(store.current(), NotificationSettings::default());

    let rev = store.save(NotificationSettings::new(
        true,
        NotificationContentMode::FullContent,
    ));
    let (failures, saved) = store.ended();
    assert_eq!(saved, Vec::new());
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].revision, Some(rev));
    assert!(matches!(
        failures[0].failure,
        NotificationSettingsFailure::SaveRefused
    ));
    assert_eq!(stored_text(&file).as_deref(), Some(broken));
}

#[test]
fn unreadable_directory_path_is_reported_as_read_load_failure() {
    let path = scratch_directory("notifications-unreadable").join("notifications");
    fs::create_dir(&path).unwrap_or_else(|error| panic!("{error}"));
    let file = PrivateFile::at(path);

    let store = open_in(file);
    assert!(!store.writable);
    assert!(matches!(
        store.load_failure,
        Some(NotificationSettingsFailure::Read(_))
    ));
    let _ = store.ended();
}

#[test]
fn tracker_ignores_stale_save_failures_and_rolls_back_latest_failure() {
    let initial = NotificationSettings::default();
    let first = NotificationSettings::new(true, NotificationContentMode::AppOnly);
    let second = NotificationSettings::new(true, NotificationContentMode::FullContent);
    let mut tracker = NotificationSettingsTracker::new(initial);

    let v1 = tracker.stage(first);
    let v2 = tracker.stage(second);
    assert_eq!(tracker.current(), second);

    assert_eq!(
        tracker.on_save_failed(Some(v1.revision)),
        SaveFailureOutcome::Stale
    );
    assert_eq!(tracker.current(), second);

    assert_eq!(
        tracker.on_save_failed(Some(v2.revision)),
        SaveFailureOutcome::RolledBack(initial)
    );
    assert_eq!(tracker.current(), initial);

    let v3 = tracker.stage(first);
    let v4 = tracker.stage(second);
    assert_eq!(tracker.on_saved(v3.revision, first), SaveAck::Superseded);
    assert_eq!(
        tracker.on_save_failed(Some(v4.revision)),
        SaveFailureOutcome::RolledBack(first)
    );
    assert_eq!(tracker.current(), first);
}

#[test]
fn tracker_never_re_enables_or_restores_full_content_when_stricter_save_fails() {
    let enabled_full = NotificationSettings::new(true, NotificationContentMode::FullContent);
    let enabled_app_only = NotificationSettings::new(true, NotificationContentMode::AppOnly);
    let disabled_full = NotificationSettings::new(false, NotificationContentMode::FullContent);

    let mut tracker = NotificationSettingsTracker::new(enabled_full);
    let downgrade = tracker.stage(enabled_app_only);
    assert_eq!(
        tracker.on_save_failed(Some(downgrade.revision)),
        SaveFailureOutcome::KeptStricter(enabled_app_only)
    );
    assert_eq!(tracker.current(), enabled_app_only);
    assert_eq!(tracker.current_version().settings, enabled_app_only);

    let mut tracker = NotificationSettingsTracker::new(enabled_full);
    let disable = tracker.stage(disabled_full);
    assert_eq!(
        tracker.on_save_failed(Some(disable.revision)),
        SaveFailureOutcome::KeptStricter(disabled_full)
    );
    assert_eq!(tracker.current(), disabled_full);

    let reenable = tracker.stage(enabled_full);
    assert_eq!(
        tracker.on_save_failed(Some(reenable.revision)),
        SaveFailureOutcome::RolledBack(disabled_full)
    );
    assert_eq!(tracker.current(), disabled_full);
}
