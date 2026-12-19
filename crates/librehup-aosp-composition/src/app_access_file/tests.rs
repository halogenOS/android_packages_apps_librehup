// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fs;
use std::sync::mpsc::{self, Receiver};

use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy};
use librehup_shell_model::ProviderId;

use super::{
    AppAccessFailure, AppAccessFile, AppAccessSaver, AppAccessTracker, LoadedAppAccess, SaveAck,
    SaveFailureOutcome, VersionedAppAccess, VersionedAppAccessFailure,
};
use crate::file_keeper::FileKeeper;
use crate::file_keeper::tests::reported;
use crate::private_file::PrivateFile;
use crate::private_file::tests::{scratch_directory, scratch_file};

struct OpenedStore {
    keeper: FileKeeper<AppAccessSaver>,
    writable: bool,
    next_revision: u64,
    load_failures: Vec<AppAccessFailure>,
    save_failures: Receiver<VersionedAppAccessFailure>,
    saved_policies: Receiver<(u64, AppAccessPolicy)>,
}

impl OpenedStore {
    fn current(&self) -> AppAccessPolicy {
        self.keeper.kept().current().policy
    }

    fn save(&mut self, policy: &AppAccessPolicy) -> u64 {
        self.next_revision += 1;
        let revision = self.next_revision;
        self.keeper.kept().keep(&VersionedAppAccess {
            revision,
            policy: policy.clone(),
        });
        revision
    }

    fn ended(self) -> (Vec<VersionedAppAccessFailure>, Vec<(u64, AppAccessPolicy)>) {
        drop(self.keeper);
        (
            self.save_failures.iter().collect(),
            self.saved_policies.iter().collect(),
        )
    }
}

fn open_in(file: PrivateFile) -> OpenedStore {
    let LoadedAppAccess {
        policy,
        failures,
        saver,
    } = AppAccessFile(file).load();
    let writable = saver.is_writable();
    let (saved_tx, saved_policies) = mpsc::channel();
    let saver = saver.with_on_saved(move |rev, saved| {
        assert!(saved_tx.send((rev, saved)).is_ok());
    });
    let (report, save_failures) = reported();
    let initial = VersionedAppAccess {
        revision: 0,
        policy,
    };
    let keeper = FileKeeper::start("app-access", initial, saver, report)
        .unwrap_or_else(|error| panic!("{error}"));
    OpenedStore {
        keeper,
        writable,
        next_revision: 0,
        load_failures: failures,
        save_failures,
        saved_policies,
    }
}

fn stored_text(file: &PrivateFile) -> Option<String> {
    file.read().unwrap_or_else(|error| panic!("{error}"))
}

fn file_holding(test: &str, stored: &str) -> PrivateFile {
    let file = scratch_file(test);
    file.replace(stored)
        .unwrap_or_else(|error| panic!("{error}"));
    file
}

#[test]
fn a_missing_file_loads_an_empty_policy() {
    let store = open_in(scratch_file("app-access-missing"));

    assert!(store.writable);
    assert_eq!(store.current(), AppAccessPolicy::new());
    assert!(store.load_failures.is_empty());
    let (failures, saved) = store.ended();
    assert!(failures.is_empty());
    assert_eq!(saved, []);
}

#[test]
fn locked_and_hidden_rules_round_trip_and_resetting_to_shown_removes_the_file() {
    let path = scratch_directory("app-access-round-trip").join("file");
    let chat = AppAccessKey::package("org.example.chat");
    let maps = AppAccessKey::provider(ProviderId::new("org.example.maps/.Projected"));

    let mut first = open_in(PrivateFile::at(path.clone()));
    let saved_policy = AppAccessPolicy::from_rules([
        (chat.clone(), AppAccess::Locked),
        (maps.clone(), AppAccess::Hidden),
    ]);
    let first_rev = first.save(&saved_policy);
    let (failures, saved) = first.ended();
    assert!(failures.is_empty());
    assert_eq!(saved, [(first_rev, saved_policy.clone())]);

    let mut second = open_in(PrivateFile::at(path.clone()));
    assert!(second.load_failures.is_empty());
    assert_eq!(second.current(), saved_policy);
    assert_eq!(second.current().access(&chat), AppAccess::Locked);
    assert_eq!(second.current().access(&maps), AppAccess::Hidden);

    let clear_rev = second.save(&AppAccessPolicy::new());
    let (failures, saved) = second.ended();
    assert!(failures.is_empty());
    assert_eq!(saved, [(clear_rev, AppAccessPolicy::new())]);
    assert_eq!(stored_text(&PrivateFile::at(path)), None);
}

#[test]
fn an_unreadable_file_fails_closed_is_reported_and_never_overwritten() {
    let path = scratch_directory("app-access-unreadable").join("file");
    let unreadable = [0xff, 0xfe, 0x00];
    fs::write(&path, unreadable).unwrap_or_else(|error| panic!("{error}"));

    let mut store = open_in(PrivateFile::at(path.clone()));
    assert!(!store.writable);
    assert_eq!(store.current(), AppAccessPolicy::new().with_lock_all(true));
    assert!(matches!(
        store.load_failures.as_slice(),
        [AppAccessFailure::Read(_)]
    ));
    assert!(store.load_failures[0].is_load_failure());

    let rev = store.save(
        &AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked),
    );
    let (failures, saved) = store.ended();
    assert!(
        matches!(
            failures.as_slice(),
            [VersionedAppAccessFailure {
                revision: Some(failed_rev),
                failure: AppAccessFailure::SaveRefused
            }] if *failed_rev == rev
        ),
        "{failures:?}"
    );
    assert_eq!(saved, []);
    let kept = fs::read(&path).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(kept, unreadable);
}

#[test]
fn a_non_toml_file_or_non_array_rule_fails_closed_and_is_never_overwritten() {
    let syntax_invalid = "[[rule]\n";
    let syntax_file = file_holding("app-access-invalid-syntax", syntax_invalid);
    let mut syntax_store = open_in(syntax_file.clone());
    assert!(!syntax_store.writable);
    assert_eq!(
        syntax_store.current(),
        AppAccessPolicy::new().with_lock_all(true)
    );
    assert!(matches!(
        syntax_store.load_failures.as_slice(),
        [AppAccessFailure::Malformed(_)]
    ));
    assert!(syntax_store.load_failures[0].is_load_failure());
    let syntax_rev = syntax_store.save(
        &AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Hidden),
    );
    let (failures, saved) = syntax_store.ended();
    assert!(matches!(
        failures.as_slice(),
        [VersionedAppAccessFailure {
            revision: Some(failed_rev),
            failure: AppAccessFailure::SaveRefused,
        }] if *failed_rev == syntax_rev
    ));
    assert_eq!(saved, []);
    assert_eq!(stored_text(&syntax_file).as_deref(), Some(syntax_invalid));

    let non_array = "rule = \"not-an-array\"\n";
    let non_array_file = file_holding("app-access-invalid-rule-type", non_array);
    let mut non_array_store = open_in(non_array_file.clone());
    assert!(!non_array_store.writable);
    assert_eq!(
        non_array_store.current(),
        AppAccessPolicy::new().with_lock_all(true)
    );
    assert!(matches!(
        non_array_store.load_failures.as_slice(),
        [AppAccessFailure::InvalidRulesField]
    ));
    assert!(non_array_store.load_failures[0].is_load_failure());
    let non_array_rev = non_array_store.save(
        &AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Hidden),
    );
    let (failures, saved) = non_array_store.ended();
    assert!(matches!(
        failures.as_slice(),
        [VersionedAppAccessFailure {
            revision: Some(failed_rev),
            failure: AppAccessFailure::SaveRefused,
        }] if *failed_rev == non_array_rev
    ));
    assert_eq!(saved, []);
    assert_eq!(stored_text(&non_array_file).as_deref(), Some(non_array));
}

#[test]
fn unknown_fields_and_unrecognized_rules_are_preserved_across_saves() {
    let stored = "\
schema_version = 2

[[rule]]
kind = \"widget\"
package = \"org.example.widget\"
access = \"locked\"

[[rule]]
kind = \"package\"
package = \"\"
access = \"hidden\"

[[rule]]
kind = \"package\"
package = \"org.example.extra\"
access = \"locked\"
unknown = true

[[rule]]
kind = \"package\"
package = \"org.example.chat\"
access = \"locked\"

[[rule]]
kind = \"provider\"
provider = \"org.example.maps/.Projected\"
access = \"hidden\"
";
    let file = file_holding("app-access-partial-preserve", stored);
    let mut store = open_in(file.clone());
    assert!(store.writable);
    let expected = AppAccessPolicy::from_rules([
        (AppAccessKey::package("org.example.chat"), AppAccess::Locked),
        (
            AppAccessKey::provider(ProviderId::new("org.example.maps/.Projected")),
            AppAccess::Hidden,
        ),
    ]);

    assert_eq!(store.current(), expected);
    assert_eq!(store.load_failures.len(), 3);
    assert!(store.load_failures.iter().all(|failure| matches!(
        failure,
        AppAccessFailure::InvalidRule(_)
    ) && !failure.is_load_failure()));

    let updated = expected.with(
        AppAccessKey::package("org.example.notes"),
        AppAccess::Locked,
    );
    let rev = store.save(&updated);
    let (failures, saved) = store.ended();
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(saved, [(rev, updated.clone())]);

    let written = stored_text(&file).unwrap_or_else(|| panic!("file was unexpectedly removed"));
    assert!(written.contains("schema_version = 2"), "{written}");
    assert!(written.contains("org.example.widget"), "{written}");
    assert!(written.contains("org.example.extra"), "{written}");

    let reloaded = open_in(file);
    assert_eq!(reloaded.current(), updated);
    assert_eq!(reloaded.load_failures.len(), 3);
    let (failures, reloaded_saved) = reloaded.ended();
    assert!(failures.is_empty());
    assert_eq!(reloaded_saved, []);
}

#[test]
fn revision_tracker_ignores_stale_save_failure_when_newer_write_is_queued_or_saved() {
    let chat = AppAccessKey::package("org.example.chat");
    let maps = AppAccessKey::package("org.example.maps");
    let mut tracker = AppAccessTracker::new(AppAccessPolicy::new());

    let save_a = tracker.stage(chat, AppAccess::Locked);
    let save_b = tracker.stage(maps, AppAccess::Hidden);
    assert_eq!(save_a.revision, 1);
    assert_eq!(save_b.revision, 2);

    let stale = tracker.on_save_failed(Some(save_a.revision));
    assert_eq!(stale, SaveFailureOutcome::Stale);
    assert_eq!(tracker.current(), &save_b.policy);

    let ack = tracker.on_saved(save_b.revision, save_b.policy.clone());
    assert_eq!(ack, SaveAck::Synced(save_b.policy.clone()));
    assert_eq!(tracker.current(), &save_b.policy);
    assert_eq!(tracker.current_version(), save_b);

    let late_stale = tracker.on_save_failed(Some(save_a.revision));
    assert_eq!(late_stale, SaveFailureOutcome::Stale);
    assert_eq!(tracker.current(), &save_b.policy);
    assert_eq!(tracker.current_version(), save_b);
}

#[test]
fn revision_tracker_rolls_back_weakenings_and_keeps_stricter_rules_on_save_failure() {
    let chat = AppAccessKey::package("org.example.chat");
    let maps = AppAccessKey::package("org.example.maps");
    let notes = AppAccessKey::package("org.example.notes");
    let store = open_in(scratch_file("app-access-rollback-kept"));
    let initial = AppAccessPolicy::from_parts(
        true,
        [
            (chat.clone(), AppAccess::Locked),
            (maps.clone(), AppAccess::Hidden),
        ],
    );
    let mut tracker = AppAccessTracker::new(initial);

    let save_a = tracker.stage(maps.clone(), AppAccess::Locked);
    store.keeper.kept().keep(&save_a);
    let save_b = tracker.stage(chat.clone(), AppAccess::Shown);
    store.keeper.kept().keep(&save_b);
    assert_eq!(
        tracker.on_saved(save_a.revision, save_a.policy.clone()),
        SaveAck::Superseded
    );
    assert_eq!(tracker.current(), &save_b.policy);

    let outcome = tracker.on_save_failed(Some(save_b.revision));
    assert_eq!(
        outcome,
        SaveFailureOutcome::RolledBack(save_a.policy.clone())
    );
    store.keeper.kept().revert(&tracker.current_version());
    assert_eq!(tracker.current(), &save_a.policy);
    assert_eq!(store.current(), save_a.policy);

    let save_c = tracker.stage(notes, AppAccess::Hidden);
    assert_eq!(save_c.revision, 3);
    assert_eq!(
        tracker.on_save_failed(Some(save_c.revision)),
        SaveFailureOutcome::KeptStricter(save_c.policy.clone())
    );
    assert_eq!(tracker.current(), &save_c.policy);
    assert_eq!(tracker.current_version().policy, save_c.policy);

    let save_d = tracker.stage_lock_all(false);
    assert_eq!(save_d.revision, 4);
    assert_eq!(
        tracker.on_save_failed(None),
        SaveFailureOutcome::RolledBack(save_c.policy.clone())
    );
    assert_eq!(tracker.current(), &save_c.policy);
    let (failures, persisted) = store.ended();
    assert!(failures.is_empty());
    assert_eq!(persisted.last(), Some(&(save_b.revision, save_b.policy)));
}

#[test]
fn lock_all_round_trips_preserves_rules_and_omits_false_value() {
    let path = scratch_directory("app-access-lock-all").join("file");
    let chat = AppAccessKey::package("org.example.chat");
    let maps = AppAccessKey::package("org.example.maps");

    let mut first = open_in(PrivateFile::at(path.clone()));
    let only_lock_all = AppAccessPolicy::new().with_lock_all(true);
    let rev_1 = first.save(&only_lock_all);
    let (failures, saved) = first.ended();
    assert!(failures.is_empty());
    assert_eq!(saved, [(rev_1, only_lock_all.clone())]);
    let written = stored_text(&PrivateFile::at(path.clone()))
        .unwrap_or_else(|| panic!("expected file to exist while lock-all is true"));
    assert!(written.contains("lock-all = true"), "{written}");

    let mut second = open_in(PrivateFile::at(path.clone()));
    assert!(second.load_failures.is_empty());
    assert_eq!(second.current(), only_lock_all);
    let with_rules = only_lock_all
        .with(chat.clone(), AppAccess::Locked)
        .with(maps.clone(), AppAccess::Hidden);
    let rev_2 = second.save(&with_rules);
    let (failures, saved) = second.ended();
    assert!(failures.is_empty());
    assert_eq!(saved, [(rev_2, with_rules.clone())]);

    let mut third = open_in(PrivateFile::at(path.clone()));
    assert!(third.load_failures.is_empty());
    assert_eq!(third.current(), with_rules);
    let lock_all_off = with_rules.with_lock_all(false);
    let rev_3 = third.save(&lock_all_off);
    let (failures, saved) = third.ended();
    assert!(failures.is_empty());
    assert_eq!(saved, [(rev_3, lock_all_off.clone())]);

    let written_off = stored_text(&PrivateFile::at(path.clone()))
        .unwrap_or_else(|| panic!("expected rules file to remain"));
    assert!(!written_off.contains("lock-all"), "{written_off}");

    let mut fourth = open_in(PrivateFile::at(path.clone()));
    assert!(fourth.load_failures.is_empty());
    assert_eq!(fourth.current(), lock_all_off);
    assert_eq!(fourth.current().rule(&chat), AppAccess::Locked);
    assert_eq!(fourth.current().rule(&maps), AppAccess::Hidden);

    let rev_4 = fourth.save(&AppAccessPolicy::new());
    let (failures, saved) = fourth.ended();
    assert!(failures.is_empty());
    assert_eq!(saved, [(rev_4, AppAccessPolicy::new())]);
    assert_eq!(stored_text(&PrivateFile::at(path)), None);
}

#[test]
fn non_boolean_lock_all_fails_closed_preserves_valid_rules_and_never_overwrites() {
    let broken = "\
lock-all = \"yes\"

[[rule]]
kind = \"package\"
package = \"org.example.chat\"
access = \"locked\"

[[rule]]
kind = \"package\"
package = \"org.example.notes\"
access = \"hidden\"
";
    let file = file_holding("app-access-invalid-lock-all", broken);

    let mut store = open_in(file.clone());
    assert!(!store.writable);
    assert!(matches!(
        store.load_failures.as_slice(),
        [AppAccessFailure::InvalidLockAllField]
    ));
    assert!(store.load_failures[0].is_load_failure());

    let loaded = store.current();
    assert!(loaded.lock_all());
    assert_eq!(
        loaded.rule(&AppAccessKey::package("org.example.chat")),
        AppAccess::Locked
    );
    assert_eq!(
        loaded.rule(&AppAccessKey::package("org.example.notes")),
        AppAccess::Hidden
    );
    assert_eq!(
        loaded.access(&AppAccessKey::package("org.example.other")),
        AppAccess::Locked
    );

    let rev = store.save(&AppAccessPolicy::new());
    let (failures, saved) = store.ended();
    assert_eq!(saved, []);
    assert!(matches!(
        failures.as_slice(),
        [VersionedAppAccessFailure {
            revision: Some(failed_rev),
            failure: AppAccessFailure::SaveRefused
        }] if *failed_rev == rev
    ));
    assert_eq!(stored_text(&file).as_deref(), Some(broken));
}

#[test]
fn revision_tracker_keeps_stricter_lock_all_when_enabling_fails_and_rolls_back_disable_failure() {
    let chat = AppAccessKey::package("org.example.chat");
    let base = AppAccessPolicy::new().with(chat, AppAccess::Hidden);
    let mut tracker = AppAccessTracker::new(base);

    let enable = tracker.stage_lock_all(true);
    assert_eq!(enable.revision, 1);
    assert!(enable.policy.lock_all());
    assert_eq!(tracker.current(), &enable.policy);

    assert_eq!(
        tracker.on_save_failed(Some(enable.revision)),
        SaveFailureOutcome::KeptStricter(enable.policy.clone())
    );
    assert_eq!(tracker.current(), &enable.policy);

    let disable = tracker.stage_lock_all(false);
    assert_eq!(disable.revision, 2);
    assert_eq!(
        tracker.on_save_failed(Some(disable.revision)),
        SaveFailureOutcome::RolledBack(enable.policy.clone())
    );
    assert_eq!(tracker.current(), &enable.policy);
}
