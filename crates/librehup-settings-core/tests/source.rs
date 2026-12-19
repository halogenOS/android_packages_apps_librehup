// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;

use librehup_settings_core::{
    DisplayChoice, DisplaySettings, KeyboardChange, KeyboardLayout, KeyboardSettings, LayoutError,
    Settings, SettingsChange, SettingsSource, SettingsWatch, TaskbarEdge,
};

fn settings() -> Settings {
    let offered = vec![
        KeyboardLayout::new("en-qwerty"),
        KeyboardLayout::new("de-qwertz"),
    ];
    let keyboard = KeyboardSettings::offering(offered)
        .unwrap_or_else(|error| panic!("offered keyboard layouts rejected: {error}"));
    Settings::new(DisplaySettings::default(), keyboard)
}

fn edge(edge: TaskbarEdge) -> SettingsChange {
    SettingsChange::Display(DisplayChoice::TaskbarEdge(edge).into())
}

fn recording(source: &SettingsSource) -> (SettingsWatch, Rc<RefCell<Vec<Settings>>>) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let record = Rc::clone(&seen);
    let watch = source.watch(move |settings| record.borrow_mut().push(settings.clone()));
    (watch, seen)
}

fn edges(seen: &RefCell<Vec<Settings>>) -> Vec<TaskbarEdge> {
    (seen.borrow().iter())
        .map(|settings| settings.display().taskbar_edge())
        .collect()
}

fn change(source: &SettingsSource, change: SettingsChange) {
    source
        .change(change)
        .unwrap_or_else(|error| panic!("valid change refused: {error}"));
}

#[test]
fn a_change_made_through_one_clone_reaches_every_reader() {
    let source = SettingsSource::new(settings());
    let reader = source.clone();
    let (_watch, seen) = recording(&reader);

    change(&source, edge(TaskbarEdge::Side));

    assert_eq!(reader.current().display().taskbar_edge(), TaskbarEdge::Side);
    assert_eq!(edges(&seen), [TaskbarEdge::Side]);
}

#[test]
fn a_keyboard_change_reaches_the_watchers_with_the_whole_settings() {
    let source = SettingsSource::new(settings());
    let (_watch, seen) = recording(&source);
    let german = KeyboardLayout::new("de-qwertz");

    change(
        &source,
        SettingsChange::Keyboard(KeyboardChange::AddLayout(german.clone())),
    );

    let seen = seen.borrow();
    let [settings] = seen.as_slice() else {
        panic!("one change gives one call, got {}", seen.len());
    };
    assert!(settings.keyboard().added_layouts().contains(&german));
    assert_eq!(settings, &source.current());
}

#[test]
fn a_change_to_the_value_already_set_reaches_no_watcher() {
    let source = SettingsSource::new(settings());
    let (_watch, seen) = recording(&source);

    change(&source, edge(TaskbarEdge::Bottom));

    assert!(seen.borrow().is_empty());
}

#[test]
fn a_refused_change_reaches_no_watcher_and_keeps_the_settings() {
    let source = SettingsSource::new(settings());
    let (_watch, seen) = recording(&source);
    let before = source.current();
    let unknown = KeyboardLayout::new("xx-unknown");

    let refused = source.change(SettingsChange::Keyboard(KeyboardChange::AddLayout(
        unknown.clone(),
    )));

    assert_eq!(refused, Err(LayoutError::LayoutNotOffered(unknown)));
    assert_eq!(source.current(), before);
    assert!(seen.borrow().is_empty());
}

#[test]
fn a_dropped_watch_gets_no_further_change() {
    let source = SettingsSource::new(settings());
    let (watch, seen) = recording(&source);

    change(&source, edge(TaskbarEdge::Side));
    drop(watch);
    change(&source, edge(TaskbarEdge::Bottom));

    assert_eq!(edges(&seen), [TaskbarEdge::Side]);
}
