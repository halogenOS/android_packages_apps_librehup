// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::ShellApp;

#[derive(Default)]
pub(crate) struct DiscGrowth {
    launcher_shown: bool,
    shown: Option<(ShellApp, bool)>,
}

impl DiscGrowth {
    pub(crate) fn follow(&mut self, app: Option<&ShellApp>, launcher_shown: bool) -> bool {
        let grows = match (&self.shown, app) {
            (Some((shown, grows)), Some(app)) if shown == app => *grows,
            _ => self.launcher_shown,
        };
        self.shown = app.map(|app| (app.clone(), grows));
        self.launcher_shown = launcher_shown;
        grows
    }
}
