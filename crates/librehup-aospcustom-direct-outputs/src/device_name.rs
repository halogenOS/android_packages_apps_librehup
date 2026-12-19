// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

#[cfg(test)]
mod tests;

const MAX_DEVICE_NAME_BYTES: usize = 127;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutputDeviceName(String);

impl OutputDeviceName {
    /// # Errors
    /// Returns [`BlankDeviceName`] when `raw` has no visible characters after stripping control
    /// characters and trimming surrounding whitespace.
    pub fn new(raw: &str) -> Result<Self, BlankDeviceName> {
        let mut name = String::new();
        for ch in raw.trim().chars().filter(|ch| !ch.is_control()) {
            if name.is_empty() && ch.is_whitespace() {
                continue;
            }
            if name.len() + ch.len_utf8() > MAX_DEVICE_NAME_BYTES {
                break;
            }
            name.push(ch);
        }
        let trimmed_len = name.trim_end().len();
        name.truncate(trimmed_len);
        if name.is_empty() {
            return Err(BlankDeviceName);
        }
        Ok(Self(name))
    }

    /// # Errors
    /// Returns [`BlankDeviceName`] when neither `preferred` nor `fallback` yields a non-blank
    /// name.
    pub fn new_or_fallback<'a>(
        preferred: Option<&str>,
        fallback: impl FnOnce() -> &'a str,
    ) -> Result<Self, BlankDeviceName> {
        if let Some(name) = preferred.and_then(|name| Self::new(name).ok()) {
            return Ok(name);
        }
        Self::new(fallback())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlankDeviceName;

impl Display for BlankDeviceName {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the output device name cannot be blank")
    }
}

impl StdError for BlankDeviceName {}
