// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{IntegrationsAction, KeyboardLayout, SettingsChange};
use librehup_shell_model::{CardId, HomeApp, HomeAppsChange};

use crate::tab::ShownPage;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SettingsAction {
    Show(ShownPage),
    Change(SettingsChange),
    AddLayout(KeyboardLayout),
    Home(HomeAppsChange<HomeApp>),
    SetCard { card: CardId, on: bool },
    Integrations(IntegrationsAction),
}
