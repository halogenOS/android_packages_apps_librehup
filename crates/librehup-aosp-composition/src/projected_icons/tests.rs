// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::num::NonZeroU32;

use lavashell_core::prelude::Image;
use librehup_media_core::{PackageName, Picture, SourceApp};
use librehup_screens_launcher::ProjectedApp;
use librehup_shell_model::ProviderId;

use super::ProjectedIcons;
use crate::offered_windows::{OfferedHome, OfferedWindows};

const SIDE: NonZeroU32 = NonZeroU32::MIN;

fn identity(icon: &[u8]) -> SourceApp {
    SourceApp {
        package: PackageName::new("org.example.music"),
        label: "Music".to_owned(),
        icon: Some(Picture::new(icon, SIDE, SIDE)),
    }
}

fn offering(apps: impl IntoIterator<Item = (ProviderId, SourceApp)>) -> OfferedWindows {
    OfferedWindows {
        identities: BTreeMap::from_iter(apps),
        ..OfferedWindows::default()
    }
}

fn same_icons(first: &[ProjectedApp], second: &[ProjectedApp]) -> bool {
    let icons = |apps: &[ProjectedApp]| -> Vec<_> {
        (apps.iter())
            .map(|app| app.icon.as_ref().map(Image::id))
            .collect()
    };
    icons(first) == icons(second)
}

#[test]
fn an_icon_with_the_same_picture_keeps_its_image_across_updates() {
    let music = ProviderId::new("org.example.music/.Projected");
    let mut icons = ProjectedIcons::default();

    let first = icons.apps(&offering([(music.clone(), identity(b"icon"))]));
    let again = icons.apps(&offering([(music.clone(), identity(b"icon"))]));

    assert!(first.iter().all(|app| app.icon.is_some()));
    assert!(same_icons(&first, &again));
}

#[test]
fn an_icon_with_a_new_picture_gets_a_new_image() {
    let music = ProviderId::new("org.example.music/.Projected");
    let mut icons = ProjectedIcons::default();

    let first = icons.apps(&offering([(music.clone(), identity(b"old icon"))]));
    let changed = icons.apps(&offering([(music.clone(), identity(b"new icon"))]));

    assert!(!same_icons(&first, &changed));
}

#[test]
fn an_app_opens_full_screen_and_offers_home_as_it_declared_to_the_device() {
    let music = ProviderId::new("org.example.music/.Projected");
    let radio = ProviderId::new("org.example.radio/.Projected");
    let mut offered = offering([
        (music.clone(), identity(b"music")),
        (radio.clone(), identity(b"radio")),
    ]);
    offered.full_screen.extend([music.clone()]);
    offered.homes.push(OfferedHome {
        app: radio.clone(),
        shown: None,
    });

    let apps = ProjectedIcons::default().apps(&offered);

    let flags: Vec<_> = (apps.iter())
        .map(|app| (&app.provider, app.opens_full_screen, app.offers_home))
        .collect();
    assert_eq!(flags, [(&music, true, false), (&radio, false, true)]);
}
