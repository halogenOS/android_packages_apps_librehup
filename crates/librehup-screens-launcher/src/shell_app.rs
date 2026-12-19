// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{self, Display, Formatter};

use librehup_shell_model::HostedApp;

use crate::apps::AppId;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ShellApp {
    Included(AppId),
    Hosted(HostedApp),
}

impl Display for ShellApp {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Included(_) => formatter.write_str("an app of librehup"),
            Self::Hosted(app) => write!(formatter, "{app}"),
        }
    }
}
