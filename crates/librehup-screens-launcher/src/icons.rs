// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{self, Display, Formatter};

use lavashell_core::prelude::Icon;
use librehup_screens_controls::AppBadge;

use crate::Part;
use crate::disc::ShownBadge;

pub struct LauncherIcons {
    pub(crate) add_to_home: &'static Icon,
    pub(crate) remove_from_home: &'static Icon,
    pub(crate) close: &'static Icon,
    pub(crate) locked: &'static Icon,
    pub(crate) templated_app: &'static Icon,
}

impl LauncherIcons {
    /// # Errors
    /// Returns an error when an icon of the launcher cannot be decoded.
    pub fn new() -> Result<Self, LauncherIconsError> {
        let decoded = || -> Result<Self, lavashell_lucide::Error> {
            Ok(Self {
                add_to_home: lavashell_lucide::HOUSE_PLUS.icon()?,
                remove_from_home: lavashell_lucide::CIRCLE_MINUS.icon()?,
                close: lavashell_lucide::X.icon()?,
                locked: lavashell_lucide::LOCK.icon()?,
                templated_app: lavashell_lucide::CAR_FRONT.icon()?,
            })
        };
        decoded().map_err(LauncherIconsError)
    }

    pub(crate) fn badge(&self, badge: Option<AppBadge>, part: Part) -> Option<ShownBadge> {
        badge.map(|badge| ShownBadge {
            icon: match badge {
                AppBadge::TemplatedApp => self.templated_app,
            },
            part,
        })
    }
}

#[derive(Clone, Debug)]
pub struct LauncherIconsError(lavashell_lucide::Error);

impl Display for LauncherIconsError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("cannot decode the icons of the launcher")
    }
}

impl Error for LauncherIconsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}
