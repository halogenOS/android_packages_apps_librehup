// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};

use crate::name::is_snake_case_name;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Part {
    Text(String),
    Value(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Template {
    parts: Vec<Part>,
}

impl Template {
    pub(crate) fn plain_text(&self) -> Option<String> {
        self.parts
            .iter()
            .map(|part| match part {
                Part::Text(text) => Some(text.as_str()),
                Part::Value(_) => None,
            })
            .collect()
    }

    pub(crate) fn parts(&self) -> &[Part] {
        &self.parts
    }

    pub(crate) fn values(&self) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        self.parts
            .iter()
            .filter_map(|part| match part {
                Part::Value(name) => seen.insert(name.as_str()).then_some(name.as_str()),
                Part::Text(_) => None,
            })
            .collect()
    }

    pub(crate) fn value_set(&self) -> BTreeSet<&str> {
        self.values().into_iter().collect()
    }
}

pub(crate) fn read_template(words: &str) -> Result<Template, TemplateError> {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut characters = words.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '{' if characters.next_if_eq(&'{').is_some() => text.push('{'),
            '}' if characters.next_if_eq(&'}').is_some() => text.push('}'),
            '{' => {
                let mut name = String::new();
                let closed = characters.by_ref().any(|character| {
                    let closes = character == '}';
                    if !closes {
                        name.push(character);
                    }
                    closes
                });
                if !closed || !is_snake_case_name(&name) {
                    return Err(TemplateError::ValueName(name));
                }
                if !text.is_empty() {
                    parts.push(Part::Text(std::mem::take(&mut text)));
                }
                parts.push(Part::Value(name));
            }
            '}' => return Err(TemplateError::LoneClosingBrace),
            other => text.push(other),
        }
    }
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    Ok(Template { parts })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TemplateError {
    ValueName(String),
    LoneClosingBrace,
}

impl Display for TemplateError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::ValueName(name) => write!(
                formatter,
                "names value {{{name}}}, which is not lowercase ASCII letters, digits and \
                 underscores starting with a letter and no Rust keyword, or closes no brace; write {{{{ for a brace"
            ),
            Self::LoneClosingBrace => {
                formatter.write_str("has a closing brace that closes nothing; write }} for a brace")
            }
        }
    }
}

impl StdError for TemplateError {}
