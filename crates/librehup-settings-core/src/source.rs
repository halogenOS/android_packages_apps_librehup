// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::Settings;
use crate::change::SettingsChange;
use crate::keyboard::LayoutError;

type Watcher = dyn Fn(&Settings);

#[derive(Clone)]
pub struct SettingsSource(Rc<Shared>);

struct Shared {
    settings: RefCell<Settings>,
    watchers: RefCell<Vec<Weak<Watcher>>>,
}

impl SettingsSource {
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        Self(Rc::new(Shared {
            settings: RefCell::new(settings),
            watchers: RefCell::default(),
        }))
    }

    #[must_use]
    pub fn current(&self) -> Settings {
        self.0.settings.borrow().clone()
    }

    /// # Errors
    /// Returns the refusal of a keyboard layout change, which leaves the settings as they are.
    pub fn change(&self, change: SettingsChange) -> Result<(), LayoutError> {
        let changed = {
            let mut settings = self.0.settings.borrow_mut();
            let changed = settings.with(change)?;
            if *settings == changed {
                return Ok(());
            }
            settings.clone_from(&changed);
            changed
        };
        let watchers: Vec<Rc<Watcher>> = {
            let mut watchers = self.0.watchers.borrow_mut();
            watchers.retain(|watcher| watcher.strong_count() > 0);
            watchers.iter().filter_map(Weak::upgrade).collect()
        };
        for watcher in watchers {
            watcher(&changed);
        }
        Ok(())
    }

    pub fn watch(&self, watcher: impl Fn(&Settings) + 'static) -> SettingsWatch {
        let watcher: Rc<Watcher> = Rc::new(watcher);
        self.0.watchers.borrow_mut().push(Rc::downgrade(&watcher));
        SettingsWatch { _watcher: watcher }
    }
}

#[must_use = "the watcher stops getting changes once the watch is dropped"]
pub struct SettingsWatch {
    _watcher: Rc<Watcher>,
}
