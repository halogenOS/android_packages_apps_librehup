// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::iter;

use librehup_language::Language;

use crate::template::{Template, TemplateError, read_template};
use crate::yaml::{YamlError, read_mapping};

pub(crate) struct LanguageWords {
    pub(crate) language: Language,
    pub(crate) words: Vec<(String, Template)>,
}

pub(crate) struct Catalog {
    reference: LanguageWords,
    others: Vec<LanguageWords>,
}

impl Catalog {
    pub(crate) fn read(
        texts: impl IntoIterator<Item = (Language, String)>,
    ) -> Result<Self, CatalogError> {
        let (references, others): (Vec<_>, Vec<_>) = texts
            .into_iter()
            .map(|(language, text)| read_language(language, &text))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .partition(|words| words.language == Language::FALLBACK);
        let mut references = references.into_iter();
        let reference = references
            .next()
            .ok_or(CatalogError::NoWords(Language::FALLBACK))?;
        if references.next().is_some() {
            return Err(CatalogError::WordsTwice(Language::FALLBACK));
        }
        let expected = reference
            .words
            .iter()
            .map(|(key, template)| (key.as_str(), template.value_set()))
            .collect::<BTreeMap<_, _>>();
        for other in &others {
            check_against(&expected, other)?;
        }
        Ok(Self { reference, others })
    }

    pub(crate) fn languages(&self) -> impl Iterator<Item = &LanguageWords> {
        iter::once(&self.reference).chain(&self.others)
    }

    pub(crate) const fn reference(&self) -> &LanguageWords {
        &self.reference
    }
}

fn check_against(
    expected: &BTreeMap<&str, BTreeSet<&str>>,
    other: &LanguageWords,
) -> Result<(), CatalogError> {
    let reference_keys = expected.keys().copied().collect();
    let other_keys = keys(other);
    let missing = differing(&reference_keys, &other_keys);
    let extra = differing(&other_keys, &reference_keys);
    if !missing.is_empty() || !extra.is_empty() {
        return Err(CatalogError::Keys {
            language: other.language,
            missing,
            extra,
        });
    }
    for (key, template) in &other.words {
        let found = template.value_set();
        if expected.get(key.as_str()) != Some(&found) {
            return Err(CatalogError::Values {
                language: other.language,
                key: key.clone(),
                expected: expected.get(key.as_str()).map(owned).unwrap_or_default(),
                found: owned(&found),
            });
        }
    }
    Ok(())
}

fn read_language(language: Language, text: &str) -> Result<LanguageWords, CatalogError> {
    let entries = read_mapping(text).map_err(|error| CatalogError::Yaml { language, error })?;
    let mut lines = BTreeMap::new();
    let mut words = Vec::with_capacity(entries.len());
    for entry in entries {
        if let Some(first) = lines.insert(entry.key.clone(), entry.line) {
            return Err(CatalogError::Duplicate {
                language,
                key: entry.key,
                lines: (first, entry.line),
            });
        }
        let template = read_template(&entry.value).map_err(|error| CatalogError::Template {
            language,
            key: entry.key.clone(),
            error,
        })?;
        words.push((entry.key, template));
    }
    Ok(LanguageWords { language, words })
}

fn keys(words: &LanguageWords) -> BTreeSet<&str> {
    words.words.iter().map(|(key, _)| key.as_str()).collect()
}

fn differing(from: &BTreeSet<&str>, other: &BTreeSet<&str>) -> Vec<String> {
    owned(&from.difference(other).copied().collect())
}

fn owned(names: &BTreeSet<&str>) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[derive(Debug)]
pub enum CatalogError {
    Yaml {
        language: Language,
        error: YamlError,
    },
    Duplicate {
        language: Language,
        key: String,
        lines: (usize, usize),
    },
    Template {
        language: Language,
        key: String,
        error: TemplateError,
    },
    NoWords(Language),
    WordsTwice(Language),
    Keys {
        language: Language,
        missing: Vec<String>,
        extra: Vec<String>,
    },
    Values {
        language: Language,
        key: String,
        expected: Vec<String>,
        found: Vec<String>,
    },
}

impl Display for CatalogError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Yaml { language, .. } => {
                write!(
                    formatter,
                    "the words of {} cannot be read",
                    language.subtag()
                )
            }
            Self::Duplicate {
                language,
                key,
                lines: (first, second),
            } => write!(
                formatter,
                "the words of {} have key {key} twice, on lines {first} and {second}",
                language.subtag()
            ),
            Self::Template { language, key, .. } => write!(
                formatter,
                "the words of {} for {key} cannot be read",
                language.subtag()
            ),
            Self::NoWords(language) => {
                write!(formatter, "there are no words of {}", language.subtag())
            }
            Self::WordsTwice(language) => {
                write!(
                    formatter,
                    "the words of {} are given twice",
                    language.subtag()
                )
            }
            Self::Keys {
                language,
                missing,
                extra,
            } => write!(
                formatter,
                "the words of {} lack keys {missing:?} and have extra keys {extra:?}, measured \
                 against the words of {}",
                language.subtag(),
                Language::FALLBACK.subtag()
            ),
            Self::Values {
                language,
                key,
                expected,
                found,
            } => write!(
                formatter,
                "the words of {} for {key} name values {found:?}, but the words of {} name \
                 {expected:?}",
                language.subtag(),
                Language::FALLBACK.subtag()
            ),
        }
    }
}

impl StdError for CatalogError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Yaml { error, .. } => Some(error),
            Self::Template { error, .. } => Some(error),
            Self::Duplicate { .. }
            | Self::NoWords(_)
            | Self::WordsTwice(_)
            | Self::Keys { .. }
            | Self::Values { .. } => None,
        }
    }
}
