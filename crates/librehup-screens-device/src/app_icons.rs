// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::sync::Arc;

use lavashell_core::prelude::Image;
use librehup_settings_core::{AppAccessKey, ManagedApp, ManagedAppIcon};

#[derive(Default)]
pub(crate) struct ManagedAppIcons(BTreeMap<AppAccessKey, CachedAppIcon>);

struct CachedAppIcon {
    source: ManagedAppIcon,
    image: Image,
}

impl CachedAppIcon {
    fn of(earlier: Option<Self>, icon: &ManagedAppIcon) -> Self {
        match earlier {
            Some(mut cached) if same_icon(&cached.source, icon) => {
                if !Arc::ptr_eq(cached.source.png(), icon.png()) {
                    cached.source = icon.clone();
                }
                cached
            }
            _ => Self {
                source: icon.clone(),
                image: Image::encoded(
                    Arc::clone(icon.png()),
                    icon.width().get(),
                    icon.height().get(),
                ),
            },
        }
    }
}

impl ManagedAppIcons {
    pub(crate) fn sync(&mut self, apps: &[ManagedApp]) {
        let mut earlier = std::mem::take(&mut self.0);
        for app in apps {
            if let Some(icon) = &app.icon {
                let cached = CachedAppIcon::of(earlier.remove(&app.key), icon);
                drop(self.0.insert(app.key.clone(), cached));
            }
        }
    }

    pub(crate) fn get(&self, key: &AppAccessKey) -> Option<Image> {
        self.0.get(key).map(|cached| cached.image.clone())
    }
}

fn same_icon(first: &ManagedAppIcon, second: &ManagedAppIcon) -> bool {
    (Arc::ptr_eq(first.png(), second.png())
        && first.width() == second.width()
        && first.height() == second.height())
        || first == second
}
