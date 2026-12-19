// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{Display, Formatter};

use icu_provider::DataError;
use lavashell_core::animation::KeyframesError;

#[derive(Debug)]
pub enum AppBuildError {
    DecodeIcon(lavashell_lucide::Error),
    BuildMotion(KeyframesError),
    LoadLocaleData(DataError),
}

impl Display for AppBuildError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::DecodeIcon(_) => "cannot decode an icon of the app",
            Self::BuildMotion(_) => "cannot build the keyframes of a motion of the app",
            Self::LoadLocaleData(_) => "cannot load the locale data used by the app",
        })
    }
}

impl Error for AppBuildError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::DecodeIcon(source) => Some(source),
            Self::BuildMotion(source) => Some(source),
            Self::LoadLocaleData(source) => Some(source),
        }
    }
}
