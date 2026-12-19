// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::State;

use crate::entries::LaunchTarget;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MenuOrigin {
    Board,
    OpenAppsRow,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct OpenedMenu {
    pub target: LaunchTarget,
    pub origin: MenuOrigin,
}

#[derive(Clone)]
pub struct LauncherMenu {
    opened: State<Option<OpenedMenu>>,
}

impl Default for LauncherMenu {
    fn default() -> Self {
        Self {
            opened: State::new(None),
        }
    }
}

impl LauncherMenu {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.opened.peek_with(Option::is_some)
    }

    pub fn close(&self) {
        self.opened.set_if_changed(None);
    }

    pub(crate) fn open_for(&self, target: LaunchTarget) {
        self.opened.set_if_changed(Some(OpenedMenu {
            target,
            origin: MenuOrigin::Board,
        }));
    }

    pub(crate) fn open_from_open_apps(&self, target: LaunchTarget) {
        self.opened.set_if_changed(Some(OpenedMenu {
            target,
            origin: MenuOrigin::OpenAppsRow,
        }));
    }

    pub(crate) fn opened(&self) -> Option<OpenedMenu> {
        self.opened.get()
    }
}

pub(crate) struct MenuHeldByLauncher(LauncherMenu);

impl MenuHeldByLauncher {
    pub(crate) const fn new(menu: LauncherMenu) -> Self {
        Self(menu)
    }

    pub(crate) fn opened(&self) -> Option<OpenedMenu> {
        self.0.opened()
    }
}

impl Drop for MenuHeldByLauncher {
    fn drop(&mut self) {
        self.0.close();
    }
}
