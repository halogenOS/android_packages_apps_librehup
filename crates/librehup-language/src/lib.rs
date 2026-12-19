// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use icu_locale_core::Locale;
use icu_locale_core::subtags::{Language as LanguageSubtag, language};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Language {
    En,
    De,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::En, Self::De];

    pub const FALLBACK: Self = Self::En;

    #[must_use]
    pub const fn subtag(self) -> LanguageSubtag {
        match self {
            Self::En => language!("en"),
            Self::De => language!("de"),
        }
    }

    #[must_use]
    pub const fn variant_name(self) -> &'static str {
        match self {
            Self::En => "En",
            Self::De => "De",
        }
    }

    #[must_use]
    pub fn first_of<'a>(preferred: impl IntoIterator<Item = &'a Locale>) -> Self {
        preferred
            .into_iter()
            .find_map(|locale| Self::of(locale.id.language))
            .unwrap_or(Self::FALLBACK)
    }

    fn of(subtag: LanguageSubtag) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.subtag() == subtag)
    }
}

#[cfg(test)]
mod tests;
