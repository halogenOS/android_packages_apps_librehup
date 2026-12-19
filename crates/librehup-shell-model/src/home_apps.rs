// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HomeApps<A> {
    listed: Vec<A>,
    removed: Vec<A>,
    active: Option<A>,
    hidden: bool,
}

impl<A> Default for HomeApps<A> {
    fn default() -> Self {
        Self {
            listed: Vec::new(),
            removed: Vec::new(),
            active: None,
            hidden: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RememberedHomeApps<A> {
    pub listed: Vec<A>,
    pub removed: Vec<A>,
    pub active: Option<A>,
    pub hidden: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HomeAppsChange<A> {
    Add(A),
    Select(A),
    Remove(A),
    Hide,
    Show,
    ToggleHidden,
}

impl<A: Clone + Eq> HomeApps<A> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn restored(remembered: RememberedHomeApps<A>) -> Self {
        let RememberedHomeApps {
            listed,
            removed,
            active,
            hidden,
        } = remembered;
        let mut restored = Self {
            hidden,
            ..Self::default()
        };
        for app in listed {
            push_once(&mut restored.listed, app);
        }
        for app in removed {
            if !restored.listed.contains(&app) {
                push_once(&mut restored.removed, app);
            }
        }
        restored.active = active.filter(|active| restored.listed.contains(active));
        restored
    }

    #[must_use]
    pub fn listed(&self) -> &[A] {
        &self.listed
    }

    #[must_use]
    pub fn removed(&self) -> &[A] {
        &self.removed
    }

    #[must_use]
    pub const fn active(&self) -> Option<&A> {
        self.active.as_ref()
    }

    #[must_use]
    pub const fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn shown(&self, available: impl Fn(&A) -> bool) -> Option<&A> {
        if self.hidden {
            return None;
        }
        (self.active.as_ref())
            .filter(|active| available(active))
            .or_else(|| self.listed.iter().find(|app| available(app)))
    }

    pub fn apply(&mut self, change: HomeAppsChange<A>) -> bool {
        let before = self.clone();
        match change {
            HomeAppsChange::Add(app) => self.add(app),
            HomeAppsChange::Select(app) => {
                self.add(app.clone());
                self.active = Some(app);
                self.hidden = false;
            }
            HomeAppsChange::Remove(app) => self.remove(app),
            HomeAppsChange::Hide => self.hidden = true,
            HomeAppsChange::Show => self.hidden = false,
            HomeAppsChange::ToggleHidden => self.hidden = !self.hidden,
        }
        *self != before
    }

    fn add(&mut self, app: A) {
        self.removed.retain(|removed| *removed != app);
        push_once(&mut self.listed, app);
    }

    fn remove(&mut self, app: A) {
        let count = self.listed.len();
        self.listed.retain(|listed| *listed != app);
        if self.listed.len() == count {
            return;
        }
        if self.active.as_ref() == Some(&app) {
            self.active = self.listed.first().cloned();
        }
        push_once(&mut self.removed, app);
    }
}

fn push_once<A: Eq>(apps: &mut Vec<A>, app: A) {
    if !apps.contains(&app) {
        apps.push(app);
    }
}
