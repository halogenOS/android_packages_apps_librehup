// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use icu_locale_core::{Locale, ParseError};

use crate::Language;

fn first_of(tags: &[&str]) -> Result<Language, ParseError> {
    let locales = tags
        .iter()
        .map(|tag| Locale::try_from_str(tag))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Language::first_of(&locales))
}

#[test]
fn the_first_preferred_locale_with_words_gives_the_language() -> Result<(), ParseError> {
    assert_eq!(first_of(&["de-AT", "en-US"])?, Language::De);
    assert_eq!(first_of(&["en-IE", "de-DE"])?, Language::En);
    Ok(())
}

#[test]
fn locales_without_words_are_passed_over() -> Result<(), ParseError> {
    assert_eq!(first_of(&["fr-FR", "nl-NL", "de-CH"])?, Language::De);
    Ok(())
}

#[test]
fn the_region_and_extensions_do_not_change_the_language() -> Result<(), ParseError> {
    assert_eq!(first_of(&["de-u-ms-ussystem"])?, Language::De);
    assert_eq!(first_of(&["de-Latn-LI"])?, Language::De);
    Ok(())
}

#[test]
fn english_stands_in_where_no_preferred_locale_has_words() -> Result<(), ParseError> {
    assert_eq!(first_of(&["ja-JP", "fr-CA"])?, Language::En);
    assert_eq!(first_of(&[])?, Language::En);
    Ok(())
}
