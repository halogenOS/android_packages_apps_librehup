// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use lavashell_keyboard::ShippedLayouts;
use librehup_settings_core::KeyboardLayout;

static TOLD_APART_BY_REGION: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| {
    let mut alike: BTreeMap<(&str, &str), Vec<&'static str>> = BTreeMap::new();
    for layout in ShippedLayouts::ALL {
        alike
            .entry((layout.name, layout.arrangement))
            .or_default()
            .push(layout.id);
    }
    (alike.into_values())
        .filter(|ids| ids.len() > 1)
        .flatten()
        .collect()
});

#[must_use]
pub fn shipped_keyboard_layouts() -> Vec<KeyboardLayout> {
    (ShippedLayouts::ALL.iter())
        .map(|layout| KeyboardLayout::new(layout.id))
        .collect()
}

pub(crate) fn layout_name(layout: &KeyboardLayout) -> &str {
    ShippedLayouts::find(layout.as_str()).map_or(layout.as_str(), |shipped| shipped.name)
}

pub(crate) fn layout_status(layout: &KeyboardLayout) -> Option<String> {
    let shipped = ShippedLayouts::find(layout.as_str())?;
    let region = (shipped.region).filter(|_| TOLD_APART_BY_REGION.contains(shipped.id));
    Some(match region {
        Some(region) => format!("{} · {}", shipped.arrangement, region.as_str()),
        None => shipped.arrangement.to_owned(),
    })
}
