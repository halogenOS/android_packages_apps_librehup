// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_shell_model::ActivityName;

use crate::{ActivityWindow, ClosePlan, DisplaySlots, OpenPlan};

fn gallery() -> ActivityName {
    ActivityName::new("org.example.gallery", "org.example.gallery.Gallery")
}

fn maps() -> ActivityName {
    ActivityName::new("org.example.maps", "org.example.maps.Maps")
}

#[test]
fn non_exited_close_destroys_display_instead_of_parking() {
    let mut slots = DisplaySlots::new();
    let page = ActivityWindow::Page(gallery());
    slots.commit_open(page.clone(), 7, ());

    assert_eq!(slots.plan_close(&page), Some(ClosePlan::Destroy { id: 7 }));
    slots.commit_destroy(&page);
    assert_eq!(slots.window_on(7), None);
    assert_eq!(slots.foregrounded_activity(7), None);
    assert_eq!(slots.plan_open(&page), OpenPlan::OpenFresh);
}

#[test]
fn exited_close_parks_display_and_reuses_it_across_page_and_home_windows() {
    let mut slots = DisplaySlots::new();
    let page = ActivityWindow::Page(gallery());
    let home = ActivityWindow::Home(gallery());
    slots.commit_open(page.clone(), 11, ());

    assert_eq!(slots.mark_exited(11), Some(&page));
    assert_eq!(
        slots.plan_close(&page),
        Some(ClosePlan::Park {
            id: 11,
            close_previous_parked: None,
        })
    );
    slots.commit_park(&page);

    assert_eq!(slots.window_on(11), None);
    assert_eq!(slots.foregrounded_activity(11), Some(&gallery()));
    assert_eq!(slots.plan_open(&home), OpenPlan::Reopen { id: 11 });

    slots.commit_reopen(home.clone(), 11, ());
    assert_eq!(slots.window_on(11), Some(&home));
    assert_eq!(slots.plan_open(&page), OpenPlan::OpenFresh);
}

#[test]
fn opening_another_activity_replaces_any_parked_display() {
    let mut slots = DisplaySlots::new();
    let gallery_page = ActivityWindow::Page(gallery());
    let maps_page = ActivityWindow::Page(maps());
    slots.commit_open(gallery_page.clone(), 3, ());
    assert_eq!(slots.mark_exited(3), Some(&gallery_page));
    slots.commit_park(&gallery_page);

    assert_eq!(
        slots.plan_open(&maps_page),
        OpenPlan::ReplaceParked { close_parked: 3 }
    );
    slots.clear_parked(3);
    slots.commit_open(maps_page.clone(), 4, ());

    assert_eq!(slots.foregrounded_activity(3), None);
    assert_eq!(slots.foregrounded_activity(4), Some(&maps()));
}

#[test]
fn discard_parked_clears_exited_flag_and_returns_parked_id() {
    let mut slots = DisplaySlots::new();
    let page = ActivityWindow::Page(gallery());
    slots.commit_open(page.clone(), 9, ());
    assert_eq!(slots.mark_exited(9), Some(&page));

    assert_eq!(slots.discard_parked(&gallery()), None);
    assert_eq!(slots.plan_close(&page), Some(ClosePlan::Destroy { id: 9 }));

    assert_eq!(slots.mark_exited(9), Some(&page));
    slots.commit_park(&page);
    assert_eq!(slots.discard_parked(&gallery()), Some(9));
    slots.clear_parked(9);
    assert_eq!(slots.foregrounded_activity(9), None);
}
