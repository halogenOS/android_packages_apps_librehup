// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{Display, Formatter};

use librehup_shell_model::ActivityName;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ActivityWindow {
    Home(ActivityName),
    Page(ActivityName),
}

impl ActivityWindow {
    #[must_use]
    pub const fn activity(&self) -> &ActivityName {
        match self {
            Self::Home(activity) | Self::Page(activity) => activity,
        }
    }
}

impl Display for ActivityWindow {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Home(activity) => write!(formatter, "the home window of {activity}"),
            Self::Page(activity) => write!(formatter, "the page of {activity}"),
        }
    }
}
