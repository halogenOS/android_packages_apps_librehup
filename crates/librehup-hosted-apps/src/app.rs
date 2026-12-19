// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{Display, Formatter};
use std::str::FromStr;

use librehup_shell_model::ProviderId;

use crate::DeclaredParts;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ServiceName {
    package: String,
    class: String,
}

impl ServiceName {
    #[must_use]
    pub fn new(package: impl Into<String>, class: impl Into<String>) -> Self {
        Self {
            package: package.into(),
            class: class.into(),
        }
    }

    #[must_use]
    pub fn package(&self) -> &str {
        &self.package
    }

    #[must_use]
    pub fn class(&self) -> &str {
        &self.class
    }
}

impl Display for ServiceName {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}/{}", self.package, self.class)
    }
}

impl FromStr for ServiceName {
    type Err = NotAServiceName;

    fn from_str(text: &str) -> Result<Self, NotAServiceName> {
        match text.split_once('/') {
            Some((package, class))
                if !package.is_empty() && !class.is_empty() && !class.contains('/') =>
            {
                Ok(Self::new(package, class))
            }
            _ => Err(NotAServiceName),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NotAServiceName;

impl From<&ServiceName> for ProviderId {
    fn from(service: &ServiceName) -> Self {
        Self::new(service.to_string())
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct BindingId(i64);

impl BindingId {
    #[must_use]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn as_i64(self) -> i64 {
        self.0
    }

    pub(crate) const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Version(i32);

impl Version {
    #[must_use]
    pub const fn new(value: i32) -> Self {
        Self(value)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Contract {
    pub version: Version,
    pub bind_permission: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListedService<E> {
    pub name: ServiceName,
    pub permission: Option<String>,
    pub parts: PartDeclaration<E>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PartDeclaration<E> {
    Read(DeclaredParts),
    Unreadable(E),
}
