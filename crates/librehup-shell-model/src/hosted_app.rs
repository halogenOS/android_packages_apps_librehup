// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{Display, Formatter};

use librehup_templated_apps::TemplatedAppId;

use crate::ProviderId;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum HostedApp {
    Projected(ProviderId),
    Activity(ActivityName),
    TemplatedApp(TemplatedAppId),
}

impl HostedApp {
    #[must_use]
    pub const fn draws_own_windows(&self) -> bool {
        match self {
            Self::Projected(_) | Self::Activity(_) => true,
            Self::TemplatedApp(_) => false,
        }
    }
}

impl Display for HostedApp {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Projected(provider) => write!(formatter, "{provider}"),
            Self::Activity(activity) => write!(formatter, "{activity}"),
            Self::TemplatedApp(app) => write!(formatter, "{app}"),
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ActivityName {
    package: String,
    class: String,
}

impl ActivityName {
    #[must_use]
    pub fn new(package: impl Into<String>, class: impl Into<String>) -> Self {
        Self {
            package: package.into(),
            class: class.into(),
        }
    }

    #[must_use]
    pub fn package(&self) -> &str {
        &self.package
    }

    #[must_use]
    pub fn class(&self) -> &str {
        &self.class
    }
}

impl Display for ActivityName {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}/{}", self.package, self.class)
    }
}
