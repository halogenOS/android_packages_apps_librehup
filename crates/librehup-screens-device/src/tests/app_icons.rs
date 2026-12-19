// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;
use std::sync::Arc;

use librehup_settings_core::{AppAccessKey, ManagedApp, ManagedAppIcon};

use crate::app_icons::ManagedAppIcons;

fn icon(bytes: &[u8], side: u32) -> Option<ManagedAppIcon> {
    let side = NonZeroU32::new(side)?;
    ManagedAppIcon::new(bytes.to_vec(), side, side)
}

#[test]
fn managed_app_icons_cache_keeps_image_identity_while_bytes_stay_equal() {
    let chat_key = AppAccessKey::package("org.example.chat");
    let maps_key = AppAccessKey::package("org.example.maps");
    let chat_icon = icon(&[1, 2, 3, 4], 64);

    let apps = vec![
        ManagedApp {
            key: chat_key.clone(),
            label: "Chat".to_owned(),
            icon: chat_icon.clone(),
        },
        ManagedApp {
            key: maps_key.clone(),
            label: "Maps".to_owned(),
            icon: None,
        },
    ];

    let mut cache = ManagedAppIcons::default();
    cache.sync(&apps);
    let first = cache.get(&chat_key);
    assert!(first.is_some());
    assert!(cache.get(&maps_key).is_none());

    cache.sync(&apps);
    let second = cache.get(&chat_key);
    assert_eq!(
        first.as_ref().map(lavashell_core::prelude::Image::id),
        second.as_ref().map(lavashell_core::prelude::Image::id)
    );

    let reloaded_icon = icon(&[1, 2, 3, 4], 64);
    let reloaded_png = reloaded_icon.as_ref().map(|icon| Arc::clone(icon.png()));
    let initial_png = chat_icon.as_ref().map(|icon| Arc::clone(icon.png()));
    let (Some(initial_png), Some(reloaded_png)) = (initial_png, reloaded_png) else {
        panic!("expected non-empty icon fixtures");
    };
    assert!(!Arc::ptr_eq(&initial_png, &reloaded_png));
    let initial_refs_before_reload = Arc::strong_count(&initial_png);
    let reloaded_refs_before_sync = Arc::strong_count(&reloaded_png);

    let cloned_same_bytes = vec![ManagedApp {
        key: chat_key.clone(),
        label: "Chat".to_owned(),
        icon: reloaded_icon,
    }];
    cache.sync(&cloned_same_bytes);
    assert_eq!(
        Arc::strong_count(&reloaded_png),
        reloaded_refs_before_sync + 1,
        "byte-equal reload should refresh the cached source Arc for pointer equality"
    );
    assert_eq!(
        Arc::strong_count(&initial_png),
        initial_refs_before_reload - 1,
        "byte-equal reload should release the replaced source Arc reference"
    );
    let third = cache.get(&chat_key);
    assert_eq!(
        first.as_ref().map(lavashell_core::prelude::Image::id),
        third.as_ref().map(lavashell_core::prelude::Image::id)
    );

    cache.sync(&cloned_same_bytes);
    let fourth = cache.get(&chat_key);
    assert_eq!(
        first.as_ref().map(lavashell_core::prelude::Image::id),
        fourth.as_ref().map(lavashell_core::prelude::Image::id)
    );
    assert_eq!(
        Arc::strong_count(&reloaded_png),
        reloaded_refs_before_sync + 1
    );

    let replaced = vec![ManagedApp {
        key: chat_key.clone(),
        label: "Chat".to_owned(),
        icon: icon(&[9, 8, 7, 6], 64),
    }];
    cache.sync(&replaced);
    let updated = cache.get(&chat_key);
    assert_ne!(
        first.as_ref().map(lavashell_core::prelude::Image::id),
        updated.as_ref().map(lavashell_core::prelude::Image::id)
    );

    cache.sync(&[]);
    assert!(cache.get(&chat_key).is_none());
}
