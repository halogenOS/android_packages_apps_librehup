// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};

use crate::catalog::LanguageWords;
use crate::name::upper_camel_case;
use crate::rust_code::{PART, WORDS, template_type_names};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RustNameSource {
    Generated,
    Key(String),
    Value { key: String, value: String },
}

impl Display for RustNameSource {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Generated => formatter.write_str("the code generated for every words file"),
            Self::Key(key) => write!(formatter, "key {key}"),
            Self::Value { key, value } => write!(formatter, "value {{{value}}} of key {key}"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RustNameClash {
    pub(crate) name: String,
    pub(crate) first: RustNameSource,
    pub(crate) second: RustNameSource,
}

impl Display for RustNameClash {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} and {} both become the Rust name {}; rename {}",
            self.first, self.second, self.name, self.second
        )
    }
}

impl StdError for RustNameClash {}

pub(crate) fn check_rust_names(reference: &LanguageWords) -> Result<(), RustNameClash> {
    let mut types = Names::default();
    for name in [WORDS, PART] {
        types.claim(name.to_owned(), RustNameSource::Generated)?;
    }
    for (key, template) in &reference.words {
        if template.plain_text().is_some() {
            continue;
        }
        for name in template_type_names(key, template) {
            types.claim(name, RustNameSource::Key(key.clone()))?;
        }
        let mut variants = Names::default();
        for value in template.values() {
            variants.claim(
                upper_camel_case(value),
                RustNameSource::Value {
                    key: key.clone(),
                    value: value.to_owned(),
                },
            )?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Names(BTreeMap<String, RustNameSource>);

impl Names {
    fn claim(&mut self, name: String, source: RustNameSource) -> Result<(), RustNameClash> {
        match self.0.entry(name) {
            Entry::Occupied(first) => Err(RustNameClash {
                name: first.key().clone(),
                first: first.get().clone(),
                second: source,
            }),
            Entry::Vacant(slot) => {
                let _source_kept_in_the_map = slot.insert(source);
                Ok(())
            }
        }
    }
}
