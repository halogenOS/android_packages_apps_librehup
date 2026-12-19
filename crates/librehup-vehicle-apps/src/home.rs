// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_core::prelude::State;
use librehup_shell_model::{HomeApp, HomeApps, HomeAppsChange};

type KeepHomeApps = dyn Fn(&HomeApps<HomeApp>);

#[derive(Clone)]
pub struct HomeAppsChoice {
    chosen: State<HomeApps<HomeApp>>,
    keep: Rc<KeepHomeApps>,
}

impl HomeAppsChoice {
    pub fn new(chosen: HomeApps<HomeApp>, keep: impl Fn(&HomeApps<HomeApp>) + 'static) -> Self {
        Self {
            chosen: State::new(chosen),
            keep: Rc::new(keep),
        }
    }

    pub fn with<R>(&self, read: impl FnOnce(&HomeApps<HomeApp>) -> R) -> R {
        self.chosen.with(read)
    }

    pub fn change(&self, change: HomeAppsChange<HomeApp>) {
        let mut next = self.chosen.peek();
        if next.apply(change) {
            (self.keep)(&next);
            self.chosen.set(next);
        }
    }
}
