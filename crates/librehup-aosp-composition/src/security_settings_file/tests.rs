// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fs;
use std::sync::mpsc::{self, Receiver};

use librehup_settings_core::ConnectionSecuritySettings;

use super::{
    LoadedSecuritySettings, SaveAck, SaveFailureOutcome, SecuritySettingsFailure,
    SecuritySettingsFile, SecuritySettingsSaver, SecuritySettingsTracker,
    VersionedSecuritySettings, VersionedSecuritySettingsFailure,
};
use crate::file_keeper::FileKeeper;
use crate::file_keeper::tests::reported;
use crate::private_file::PrivateFile;
use crate::private_file::tests::{scratch_directory, scratch_file};

struct OpenedStore {
    keeper: FileKeeper<SecuritySettingsSaver>,
    writable: bool,
    next_revision: u64,
    load_failure: Option<SecuritySettingsFailure>,
    save_failures: Receiver<VersionedSecuritySettingsFailure>,
    saved_settings: Receiver<(u64, ConnectionSecuritySettings)>,
}

impl OpenedStore {
    fn current(&self) -> ConnectionSecuritySettings {
        self.keeper.kept().current().settings
    }

    fn save(&mut self, settings: ConnectionSecuritySettings) -> u64 {
        self.next_revision += 1;
        let revision = self.next_revision;
        self.keeper
            .kept()
            .keep(&VersionedSecuritySettings { revision, settings });
        revision
    }

    fn ended(
        self,
    ) -> (
        Vec<VersionedSecuritySettingsFailure>,
        Vec<(u64, ConnectionSecuritySettings)>,
    ) {
        drop(self.keeper);
        (
            self.save_failures.iter().collect(),
            self.saved_settings.iter().collect(),
        )
    }
}

fn open_in(file: PrivateFile) -> OpenedStore {
    let LoadedSecuritySettings {
        settings,
        failure,
        saver,
    } = SecuritySettingsFile(file).load();
    let writable = saver.is_writable();
    let (saved_tx, saved_settings) = mpsc::channel();
    let saver = saver.with_on_saved(move |rev, saved| {
        assert!(saved_tx.send((rev, saved)).is_ok());
    });
    let (report, save_failures) = reported();
    let initial = VersionedSecuritySettings {
        revision: 0,
        settings,
    };
    let keeper = FileKeeper::start("security", initial, saver, report)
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
fn missing_file_loads_defaults_round_trips_and_removes_file_when_reset() {
    let file = scratch_file("security-roundtrip");

    let mut store = open_in(file.clone());
    assert!(store.writable);
    assert!(store.load_failure.is_none());
    assert_eq!(store.current(), ConnectionSecuritySettings::default());

    let locked = ConnectionSecuritySettings::new(true, false);
    let rev = store.save(locked);
    let (save_failures, saved) = store.ended();
    assert!(save_failures.is_empty());
    assert_eq!(saved, vec![(rev, locked)]);

    let reopened = open_in(file.clone());
    assert!(reopened.writable);
    assert!(reopened.load_failure.is_none());
    assert_eq!(reopened.current(), locked);
    let (failures, reopened_saved) = reopened.ended();
    assert!(failures.is_empty());
    assert_eq!(reopened_saved, []);

    let mut reset = open_in(file.clone());
    let reset_rev = reset.save(ConnectionSecuritySettings::default());
    let (failures, reset_saved) = reset.ended();
    assert!(failures.is_empty());
    assert_eq!(
        reset_saved,
        vec![(reset_rev, ConnectionSecuritySettings::default())]
    );
    assert!(stored_text(&file).is_none());
}

#[test]
fn partial_file_defaults_absent_fields_and_preserves_unknown_keys() {
    let file = scratch_file("security-partial");
    file.replace("future-flag = \"keep-me\"\nrequire-unlock = true\n")
        .unwrap_or_else(|error| panic!("{error}"));

    let mut store = open_in(file.clone());
    assert!(store.writable);
    assert!(store.load_failure.is_none());
    assert_eq!(store.current(), ConnectionSecuritySettings::new(true, true));

    let reset_rev = store.save(ConnectionSecuritySettings::default());
    let (failures, saved) = store.ended();
    assert!(failures.is_empty());
    assert_eq!(
        saved,
        vec![(reset_rev, ConnectionSecuritySettings::default())]
    );

    let text = stored_text(&file).unwrap_or_else(|| panic!("expected file to remain"));
    assert!(text.contains("future-flag = \"keep-me\""), "{text}");
    assert!(text.contains("require-unlock = false"), "{text}");
    assert!(text.contains("relock-when-set-down = true"), "{text}");
}

#[test]
fn invalid_field_or_corrupt_toml_fails_closed_and_refuses_overwrite() {
    for (name, broken) in [
        ("security-corrupt-toml", "require-unlock = [\n"),
        ("security-invalid-require", "require-unlock = \"yes\"\n"),
        ("security-invalid-relock", "relock-when-set-down = 1\n"),
    ] {
        let file = scratch_file(name);
        file.replace(broken)
            .unwrap_or_else(|error| panic!("{error}"));

        let mut store = open_in(file.clone());
        assert!(!store.writable, "{name}");
        assert!(
            store
                .load_failure
                .as_ref()
                .is_some_and(SecuritySettingsFailure::is_load_failure),
            "{name}"
        );
        assert_eq!(
            store.current(),
            ConnectionSecuritySettings::FAIL_CLOSED,
            "{name}"
        );

        let rev = store.save(ConnectionSecuritySettings::new(false, false));
        let (failures, saved) = store.ended();
        assert_eq!(saved, Vec::new());
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].revision, Some(rev));
        assert!(matches!(
            failures[0].failure,
            SecuritySettingsFailure::SaveRefused
        ));
        assert_eq!(stored_text(&file).as_deref(), Some(broken));
    }
}

#[test]
fn unreadable_directory_path_fails_closed_as_read_load_failure() {
    let path = scratch_directory("security-unreadable").join("security");
    fs::create_dir(&path).unwrap_or_else(|error| panic!("{error}"));
    let file = PrivateFile::at(path);

    let store = open_in(file);
    assert!(!store.writable);
    assert_eq!(store.current(), ConnectionSecuritySettings::FAIL_CLOSED);
    assert!(matches!(
        store.load_failure,
        Some(SecuritySettingsFailure::Read(_))
    ));
    let (failures, saved) = store.ended();
    assert!(failures.is_empty());
    assert_eq!(saved, []);
}

#[test]
fn tracker_ignores_stale_failures_rolls_back_weakenings_and_keeps_stricter_on_save_failure() {
    let open_relock = ConnectionSecuritySettings::new(false, true);
    let open = ConnectionSecuritySettings::new(false, false);
    let locked_relock = ConnectionSecuritySettings::new(true, true);
    let locked_only = ConnectionSecuritySettings::new(true, false);

    let mut tracker = SecuritySettingsTracker::new(locked_relock);
    let v1 = tracker.stage(locked_only);
    let v2 = tracker.stage(open_relock);
    assert_eq!(tracker.current(), open_relock);
    assert_eq!(
        tracker.on_save_failed(Some(v1.revision)),
        SaveFailureOutcome::Stale
    );
    assert_eq!(tracker.current(), open_relock);

    assert_eq!(
        tracker.on_save_failed(Some(v2.revision)),
        SaveFailureOutcome::RolledBack(locked_relock)
    );
    assert_eq!(tracker.current(), locked_relock);
    assert_eq!(tracker.current_version().settings, locked_relock);

    let v3 = tracker.stage(locked_only);
    let v4 = tracker.stage(open);
    assert_eq!(
        tracker.on_saved(v3.revision, locked_only),
        SaveAck::Superseded
    );
    assert_eq!(
        tracker.on_save_failed(Some(v4.revision)),
        SaveFailureOutcome::RolledBack(locked_only)
    );
    assert_eq!(tracker.current(), locked_only);

    let v5 = tracker.stage(open);
    assert_eq!(v5.revision, 5);
    assert_eq!(
        tracker.on_save_failed(None),
        SaveFailureOutcome::RolledBack(locked_only)
    );
    assert_eq!(tracker.current(), locked_only);

    let mut tighten = SecuritySettingsTracker::new(open);
    let tighten_unlock = tighten.stage(locked_only);
    assert_eq!(
        tighten.on_save_failed(Some(tighten_unlock.revision)),
        SaveFailureOutcome::KeptStricter(locked_only)
    );
    assert_eq!(tighten.current(), locked_only);
    assert_eq!(tighten.current_version().settings, locked_only);

    let weaken_after_tighten = tighten.stage(open);
    assert_eq!(
        tighten.on_save_failed(Some(weaken_after_tighten.revision)),
        SaveFailureOutcome::RolledBack(locked_only)
    );
    assert_eq!(tighten.current(), locked_only);

    let mixed = tighten.stage(open_relock);
    assert_eq!(
        tighten.on_save_failed(Some(mixed.revision)),
        SaveFailureOutcome::KeptStricter(locked_relock)
    );
    assert_eq!(tighten.current(), locked_relock);
}
