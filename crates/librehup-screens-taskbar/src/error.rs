// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{self, Display, Formatter};

#[derive(Clone, Debug)]
pub enum TaskbarError {
    DecodeIcons(lavashell_lucide::Error),
}

impl Display for TaskbarError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::DecodeIcons(_) => formatter.write_str("cannot decode the icons of the taskbar"),
        }
    }
}

impl Error for TaskbarError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::DecodeIcons(error) => Some(error),
        }
    }
}
