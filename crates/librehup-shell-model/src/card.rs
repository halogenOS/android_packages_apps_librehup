// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter};

use crate::CardError;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ProviderId(String);

impl ProviderId {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for ProviderId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CardName(String);

impl CardName {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for CardName {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CardId {
    provider: ProviderId,
    name: CardName,
}

impl CardId {
    #[must_use]
    pub const fn new(provider: ProviderId, name: CardName) -> Self {
        Self { provider, name }
    }

    #[must_use]
    pub const fn provider(&self) -> &ProviderId {
        &self.provider
    }

    #[must_use]
    pub const fn name(&self) -> &CardName {
        &self.name
    }
}

impl Display for CardId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} of {}", self.name, self.provider)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CardNames(Vec<CardName>);

impl CardNames {
    /// # Errors
    /// Returns the first name that is listed a second time.
    pub fn new(names: Vec<CardName>) -> Result<Self, CardError> {
        let mut listed = BTreeSet::new();
        if let Some(repeated) = names.iter().find(|name| !listed.insert(*name)) {
            return Err(CardError::RepeatedName(repeated.clone()));
        }
        Ok(Self(names))
    }

    pub fn iter(&self) -> impl Iterator<Item = &CardName> {
        self.0.iter()
    }

    #[must_use]
    pub fn filtered(&self, keep: impl Fn(&CardName) -> bool) -> Self {
        Self(self.iter().filter(|name| keep(name)).cloned().collect())
    }
}
