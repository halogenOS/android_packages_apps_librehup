// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{AppAccessKey, ManagedApp};

use crate::app_search::filter_managed_apps;

fn app(package: &str, label: &str) -> ManagedApp {
    ManagedApp {
        key: AppAccessKey::package(package),
        label: label.to_owned(),
        icon: None,
    }
}

fn names<'a>(apps: &[&'a ManagedApp]) -> Vec<&'a str> {
    apps.iter().map(|entry| entry.label.as_str()).collect()
}

#[test]
fn empty_and_whitespace_queries_preserve_normal_order() {
    let apps = [
        app("org.example.calendar", "Calendar"),
        app("org.example.maps", "Maps"),
        app("org.example.podcasts", "Podcasts"),
    ];

    assert_eq!(
        names(&filter_managed_apps(&apps, "")),
        ["Calendar", "Maps", "Podcasts"]
    );
    assert_eq!(
        names(&filter_managed_apps(&apps, "   \t  ")),
        ["Calendar", "Maps", "Podcasts"]
    );
}

#[test]
fn ranks_exact_then_prefix_then_substring_then_fuzzy_preserving_ties() {
    let apps = [
        app("org.example.fuzzy", "Podcats Radio"),
        app("org.example.sub", "My Podcasts"),
        app("org.example.prefix_a", "Podcasts Kids"),
        app("org.example.prefix_b", "Podcasts Lite"),
        app("org.example.exact", "Podcasts"),
        app("org.example.unrelated", "Calendar"),
    ];

    let found = filter_managed_apps(&apps, "  PODCASTS ");
    assert_eq!(
        names(&found),
        [
            "Podcasts",
            "Podcasts Kids",
            "Podcasts Lite",
            "My Podcasts",
            "Podcats Radio",
        ]
    );
}

#[test]
fn fuzzy_matching_handles_single_deletion_transposition_insertion_and_substitution() {
    let apps = [
        app("org.example.calendar", "Calendar"),
        app("org.example.podcasts", "Podcasts"),
        app("org.example.maps", "Street Maps"),
        app("org.example.weather", "Wetter"),
    ];

    for typo in ["podcats", "podacsts", "podcassts", "podcastx", "podcas"] {
        assert_eq!(
            names(&filter_managed_apps(&apps, typo)),
            ["Podcasts"],
            "query {typo:?} should match Podcasts"
        );
    }

    assert_eq!(names(&filter_managed_apps(&apps, "stret")), ["Street Maps"]);
    assert_eq!(names(&filter_managed_apps(&apps, "mpas")), ["Street Maps"]);
    assert_eq!(
        names(&filter_managed_apps(&apps, "street mpas")),
        ["Street Maps"]
    );
}

#[test]
fn short_queries_below_four_characters_do_not_fuzzy_match_noise() {
    let apps = [
        app("org.example.chat", "Chat"),
        app("org.example.email", "Email"),
        app("org.example.maze", "Maze Music"),
        app("org.example.maps", "Maps"),
        app("org.example.streetmaps", "Street Maps"),
        app("org.example.podcasts", "Podcasts"),
    ];
    let none: [&str; 0] = [];

    assert_eq!(names(&filter_managed_apps(&apps, "q")), none);
    assert_eq!(names(&filter_managed_apps(&apps, "xq")), none);
    assert_eq!(names(&filter_managed_apps(&apps, "px")), none);
    assert_eq!(names(&filter_managed_apps(&apps, "po")), ["Podcasts"]);
    assert_eq!(
        names(&filter_managed_apps(&apps, "ap")),
        ["Maps", "Street Maps"]
    );
    assert_eq!(
        names(&filter_managed_apps(&apps, "map")),
        ["Maps", "Street Maps"]
    );
    assert_eq!(names(&filter_managed_apps(&apps, "mpa")), none);
}

#[test]
fn two_character_edits_do_not_match() {
    let apps = [
        app("org.example.podcasts", "Podcasts"),
        app("org.example.calendar", "Calendar"),
    ];
    let none: [&str; 0] = [];

    assert_eq!(names(&filter_managed_apps(&apps, "podxastz")), none);
    assert_eq!(names(&filter_managed_apps(&apps, "pdcsts")), none);
    assert_eq!(names(&filter_managed_apps(&apps, "zzzzz")), none);
}

#[test]
fn unicode_case_folding_umlauts_and_eszett_match_cleanly() {
    let apps = [
        app("org.example.transit", "ÖPNV Navigator"),
        app("org.example.ueberblick", "Überblick"),
        app("org.example.street", "Straße"),
        app("org.example.street_upper", "STRAẞE Guide"),
    ];

    assert_eq!(
        names(&filter_managed_apps(&apps, "öpnv")),
        ["ÖPNV Navigator"]
    );
    assert_eq!(names(&filter_managed_apps(&apps, "über")), ["Überblick"]);
    assert_eq!(
        names(&filter_managed_apps(&apps, "übeblick")),
        ["Überblick"]
    );
    assert_eq!(
        names(&filter_managed_apps(&apps, "strasse")),
        ["Straße", "STRAẞE Guide"]
    );
}
