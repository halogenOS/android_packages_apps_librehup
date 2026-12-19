// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::ReportedPlayback;

#[test]
fn no_app_plays_before_the_first_report() {
    let mut playback = ReportedPlayback::default();
    assert_eq!(playback.report(false), None);
}

#[test]
fn every_report_tells_the_complete_state() {
    let mut playback = ReportedPlayback::default();
    assert_eq!(playback.report(true), Some(true));
    assert_eq!(playback.report(false), Some(false));
    assert_eq!(playback.report(true), Some(true));
}

#[test]
fn a_repeated_report_changes_nothing() {
    let mut playback = ReportedPlayback::default();
    assert_eq!(playback.report(true), Some(true));
    assert_eq!(playback.report(true), None);
    assert_eq!(playback.report(false), Some(false));
    assert_eq!(playback.report(false), None);
}
