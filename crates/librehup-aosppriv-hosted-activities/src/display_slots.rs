// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;

use librehup_shell_model::ActivityName;

use crate::ActivityWindow;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActiveDisplay<V> {
    pub id: i32,
    pub exited: bool,
    pub meta: V,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParkedDisplay {
    pub activity: ActivityName,
    pub id: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenPlan {
    Reopen { id: i32 },
    ReplaceParked { close_parked: i32 },
    OpenFresh,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClosePlan {
    Destroy {
        id: i32,
    },
    Park {
        id: i32,
        close_previous_parked: Option<i32>,
    },
}

#[derive(Debug)]
pub struct DisplaySlots<V> {
    active: BTreeMap<ActivityWindow, ActiveDisplay<V>>,
    parked: Option<ParkedDisplay>,
}

impl<V> Default for DisplaySlots<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V> DisplaySlots<V> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active: BTreeMap::new(),
            parked: None,
        }
    }

    #[must_use]
    pub fn get(&self, window: &ActivityWindow) -> Option<&ActiveDisplay<V>> {
        self.active.get(window)
    }

    pub fn get_mut(&mut self, window: &ActivityWindow) -> Option<&mut ActiveDisplay<V>> {
        self.active.get_mut(window)
    }

    #[must_use]
    pub fn window_on(&self, display_id: i32) -> Option<&ActivityWindow> {
        self.active
            .iter()
            .find(|(_, shown)| shown.id == display_id)
            .map(|(window, _)| window)
    }

    #[must_use]
    pub fn foregrounded_activity(&self, display_id: i32) -> Option<&ActivityName> {
        self.window_on(display_id)
            .map(ActivityWindow::activity)
            .or_else(|| {
                self.parked
                    .as_ref()
                    .filter(|parked| parked.id == display_id)
                    .map(|parked| &parked.activity)
            })
    }

    #[must_use]
    pub fn plan_open(&self, window: &ActivityWindow) -> OpenPlan {
        match &self.parked {
            Some(parked) if parked.activity == *window.activity() => {
                OpenPlan::Reopen { id: parked.id }
            }
            Some(parked) => OpenPlan::ReplaceParked {
                close_parked: parked.id,
            },
            None => OpenPlan::OpenFresh,
        }
    }

    pub fn commit_open(&mut self, window: ActivityWindow, id: i32, meta: V) {
        self.active.extend([(
            window,
            ActiveDisplay {
                id,
                exited: false,
                meta,
            },
        )]);
    }

    pub fn commit_reopen(&mut self, window: ActivityWindow, id: i32, meta: V) {
        if self.parked.as_ref().is_some_and(|parked| parked.id == id) {
            self.parked = None;
        }
        self.commit_open(window, id, meta);
    }

    pub fn mark_exited(&mut self, display_id: i32) -> Option<&ActivityWindow> {
        for (window, shown) in &mut self.active {
            if shown.id == display_id {
                shown.exited = true;
                return Some(window);
            }
        }
        None
    }

    #[must_use]
    pub fn plan_close(&self, window: &ActivityWindow) -> Option<ClosePlan> {
        let shown = self.active.get(window)?;
        if shown.exited {
            Some(ClosePlan::Park {
                id: shown.id,
                close_previous_parked: self.parked.as_ref().map(|parked| parked.id),
            })
        } else {
            Some(ClosePlan::Destroy { id: shown.id })
        }
    }

    pub fn commit_park(&mut self, window: &ActivityWindow) {
        if let Some(shown) = self.active.remove(window) {
            self.parked = Some(ParkedDisplay {
                activity: window.activity().clone(),
                id: shown.id,
            });
        }
    }

    pub fn commit_destroy(&mut self, window: &ActivityWindow) {
        self.active.retain(|open, _| open != window);
    }

    pub fn clear_parked(&mut self, display_id: i32) {
        if self
            .parked
            .as_ref()
            .is_some_and(|parked| parked.id == display_id)
        {
            self.parked = None;
        }
    }

    #[must_use]
    pub fn discard_parked(&mut self, activity: &ActivityName) -> Option<i32> {
        for (window, shown) in &mut self.active {
            if window.activity() == activity {
                shown.exited = false;
            }
        }
        self.parked
            .as_ref()
            .filter(|parked| parked.activity == *activity)
            .map(|parked| parked.id)
    }
}
