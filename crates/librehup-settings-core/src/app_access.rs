// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Debug, Display, Formatter};
use std::num::NonZeroU32;
use std::sync::Arc;

use librehup_shell_model::{HostedApp, ProviderId};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum AppAccess {
    #[default]
    Shown,
    Locked,
    Hidden,
}

impl AppAccess {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Shown => Self::Locked,
            Self::Locked => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }

    #[must_use]
    pub const fn strictest(self, other: Self) -> Self {
        match (self, other) {
            (Self::Hidden, _) | (_, Self::Hidden) => Self::Hidden,
            (Self::Locked, _) | (_, Self::Locked) => Self::Locked,
            (Self::Shown, Self::Shown) => Self::Shown,
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AppAccessKey {
    Package(String),
    Provider(ProviderId),
}

impl AppAccessKey {
    #[must_use]
    pub fn package(name: impl Into<String>) -> Self {
        Self::Package(name.into())
    }

    #[must_use]
    pub const fn provider(provider: ProviderId) -> Self {
        Self::Provider(provider)
    }

    #[must_use]
    pub fn of_hosted(app: &HostedApp) -> Self {
        match app {
            HostedApp::Activity(activity) => Self::Package(activity.package().to_owned()),
            HostedApp::TemplatedApp(app) => Self::Package(app.package().to_owned()),
            HostedApp::Projected(provider) => Self::Provider(provider.clone()),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Package(package) => package,
            Self::Provider(provider) => provider.as_str(),
        }
    }

    #[must_use]
    pub fn provider_package(provider: &ProviderId) -> &str {
        provider
            .as_str()
            .split_once('/')
            .map_or(provider.as_str(), |(package, _)| package)
    }

    #[must_use]
    pub fn package_name(&self) -> &str {
        match self {
            Self::Package(package) => package,
            Self::Provider(provider) => Self::provider_package(provider),
        }
    }
}

impl Display for AppAccessKey {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Package(package) => write!(formatter, "package:{package}"),
            Self::Provider(provider) => write!(formatter, "provider:{provider}"),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AppAccessPolicy {
    lock_all: bool,
    rules: BTreeMap<AppAccessKey, AppAccess>,
}

impl AppAccessPolicy {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn from_rules(rules: impl IntoIterator<Item = (AppAccessKey, AppAccess)>) -> Self {
        Self::from_parts(false, rules)
    }

    #[must_use]
    pub fn from_parts(
        lock_all: bool,
        rules: impl IntoIterator<Item = (AppAccessKey, AppAccess)>,
    ) -> Self {
        let mut policy = Self {
            lock_all,
            rules: BTreeMap::new(),
        };
        for (key, access) in rules {
            policy.set(key, access);
        }
        policy
    }

    #[must_use]
    pub const fn lock_all(&self) -> bool {
        self.lock_all
    }

    #[must_use]
    pub fn with_lock_all(&self, lock_all: bool) -> Self {
        let mut updated = self.clone();
        updated.lock_all = lock_all;
        updated
    }

    #[must_use]
    pub fn rule(&self, key: &AppAccessKey) -> AppAccess {
        self.rules.get(key).copied().unwrap_or(AppAccess::Shown)
    }

    #[must_use]
    pub fn rule_counts(&self) -> (usize, usize) {
        let mut locked = 0;
        let mut hidden = 0;
        for &access in self.rules.values() {
            match access {
                AppAccess::Locked => locked += 1,
                AppAccess::Hidden => hidden += 1,
                AppAccess::Shown => {}
            }
        }
        (locked, hidden)
    }

    #[must_use]
    pub fn access(&self, key: &AppAccessKey) -> AppAccess {
        self.apply_lock_all(self.rule(key))
    }

    #[must_use]
    pub fn access_of(&self, app: &HostedApp) -> AppAccess {
        self.access(&AppAccessKey::of_hosted(app))
    }

    #[must_use]
    pub fn access_of_package(&self, package: &str) -> AppAccess {
        self.access(&AppAccessKey::Package(package.to_owned()))
    }

    #[must_use]
    pub fn access_of_provider(&self, provider: &ProviderId) -> AppAccess {
        self.access(&AppAccessKey::Provider(provider.clone()))
    }

    #[must_use]
    pub fn effective_package_access(&self, package: &str) -> AppAccess {
        let direct = self
            .rules
            .iter()
            .filter(|(key, _)| key.package_name() == package)
            .fold(AppAccess::Shown, |current, (_, &access)| {
                current.strictest(access)
            });
        self.apply_lock_all(direct)
    }

    #[must_use]
    pub fn hidden_packages(&self) -> BTreeSet<String> {
        self.rules
            .iter()
            .filter(|&(_, &access)| access == AppAccess::Hidden)
            .map(|(key, _)| key.package_name().to_owned())
            .collect()
    }

    #[must_use]
    pub fn is_hidden(&self, app: &HostedApp) -> bool {
        self.access_of(app) == AppAccess::Hidden
    }

    #[must_use]
    pub fn is_locked(&self, app: &HostedApp) -> bool {
        self.access_of(app) == AppAccess::Locked
    }

    #[must_use]
    pub fn with(&self, key: AppAccessKey, access: AppAccess) -> Self {
        let mut updated = self.clone();
        updated.set(key, access);
        updated
    }

    pub fn iter(&self) -> impl Iterator<Item = (&AppAccessKey, AppAccess)> {
        self.rules.iter().map(|(key, &access)| (key, access))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    #[must_use]
    pub fn is_default(&self) -> bool {
        self.rules.is_empty() && !self.lock_all
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    #[must_use]
    pub fn strictest(&self, other: &Self) -> Self {
        let mut rules = self.rules.clone();
        for (key, &access) in &other.rules {
            let entry = rules.entry(key.clone()).or_insert(access);
            *entry = entry.strictest(access);
        }
        Self {
            lock_all: self.lock_all || other.lock_all,
            rules,
        }
    }

    const fn apply_lock_all(&self, access: AppAccess) -> AppAccess {
        match access {
            AppAccess::Hidden => AppAccess::Hidden,
            AppAccess::Locked => AppAccess::Locked,
            AppAccess::Shown if self.lock_all => AppAccess::Locked,
            AppAccess::Shown => AppAccess::Shown,
        }
    }

    fn set(&mut self, key: AppAccessKey, access: AppAccess) {
        match access {
            AppAccess::Shown => drop(self.rules.remove(&key)),
            AppAccess::Locked | AppAccess::Hidden => drop(self.rules.insert(key, access)),
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct ManagedAppIcon {
    png: Arc<[u8]>,
    width: NonZeroU32,
    height: NonZeroU32,
}

impl ManagedAppIcon {
    #[must_use]
    pub fn new(png: impl Into<Arc<[u8]>>, width: NonZeroU32, height: NonZeroU32) -> Option<Self> {
        let png = png.into();
        if png.is_empty() {
            return None;
        }
        Some(Self { png, width, height })
    }

    #[must_use]
    pub const fn png(&self) -> &Arc<[u8]> {
        &self.png
    }

    #[must_use]
    pub const fn width(&self) -> NonZeroU32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> NonZeroU32 {
        self.height
    }
}

impl Debug for ManagedAppIcon {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ManagedAppIcon")
            .field("length", &self.png.len())
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManagedApp {
    pub key: AppAccessKey,
    pub label: String,
    pub icon: Option<ManagedAppIcon>,
}

#[derive(Default)]
struct MergedManagedApp {
    label: String,
    icon: Option<ManagedAppIcon>,
}

#[must_use]
pub fn deduplicate_managed_apps(apps: impl IntoIterator<Item = ManagedApp>) -> Vec<ManagedApp> {
    let mut by_key: BTreeMap<AppAccessKey, MergedManagedApp> = BTreeMap::new();
    for app in apps {
        let trimmed = app.label.trim();
        let merged = by_key.entry(app.key).or_default();
        if merged.label.is_empty() && !trimmed.is_empty() {
            merged.label.push_str(trimmed);
        }
        if merged.icon.is_none() {
            merged.icon = app.icon;
        }
    }
    let mut listed: Vec<ManagedApp> = by_key
        .into_iter()
        .map(|(key, merged)| {
            let label = if merged.label.is_empty() {
                key.as_str().to_owned()
            } else {
                merged.label
            };
            ManagedApp {
                key,
                label,
                icon: merged.icon,
            }
        })
        .collect();
    listed.sort_by(|first, second| {
        first
            .label
            .to_lowercase()
            .cmp(&second.label.to_lowercase())
            .then_with(|| first.label.cmp(&second.label))
            .then_with(|| first.key.cmp(&second.key))
    });
    listed
}
