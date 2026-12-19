// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{Display, Formatter};

#[derive(Debug)]
pub enum SettingsScreenError {
    Icon(lavashell_lucide::Error),
}

impl Display for SettingsScreenError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Icon(_) => formatter.write_str("cannot decode an icon of the settings page"),
        }
    }
}

impl Error for SettingsScreenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Icon(source) => Some(source),
        }
    }
}
