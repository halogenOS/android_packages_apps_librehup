// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;

use librehup_screens_controls::matching;
use librehup_settings_core::ManagedApp;

pub(crate) fn filter_managed_apps<'a>(apps: &'a [ManagedApp], query: &str) -> Vec<&'a ManagedApp> {
    matching(apps, query, |app| vec![Cow::Borrowed(app.label.as_str())])
}
