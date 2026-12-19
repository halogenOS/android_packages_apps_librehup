// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_shell_model::{HomeApp, HomeAppsChange};

use crate::entries::LaunchTarget;
use crate::shell_app::ShellApp;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LauncherAction {
    Launch(LaunchTarget),
    ShowOpenApp(ShellApp),
    CloseApp(ShellApp),
    ChangeHome(HomeAppsChange<HomeApp>),
}
