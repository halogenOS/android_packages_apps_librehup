// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::{fs, io};

use serde::Deserialize;

use crate::rust_constant::RustType;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum JarRole {
    Platform,
    SystemStubs,
    ProjectedAppContract,
}

impl JarRole {
    const ALL: [Self; 3] = [
        Self::Platform,
        Self::SystemStubs,
        Self::ProjectedAppContract,
    ];

    #[must_use]
    pub const fn name_in_definition(self) -> &'static str {
        match self {
            Self::Platform => "platform",
            Self::SystemStubs => "system-stubs",
            Self::ProjectedAppContract => "projected-app-contract",
        }
    }
}

#[derive(Debug)]
pub struct UnknownJarRole(String);

impl FromStr for JarRole {
    type Err = UnknownJarRole;

    fn from_str(text: &str) -> Result<Self, UnknownJarRole> {
        Self::ALL
            .into_iter()
            .find(|role| role.name_in_definition() == text)
            .ok_or_else(|| UnknownJarRole(text.to_owned()))
    }
}

impl TryFrom<String> for JarRole {
    type Error = UnknownJarRole;

    fn try_from(text: String) -> Result<Self, UnknownJarRole> {
        text.parse()
    }
}

impl Display for UnknownJarRole {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} is not a jar role; write one of", self.0)?;
        JarRole::ALL
            .iter()
            .try_for_each(|role| write!(formatter, " {}", role.name_in_definition()))
    }
}

impl StdError for UnknownJarRole {}

#[derive(Deserialize)]
#[serde(try_from = "Vec<JarRole>")]
struct Classpath(Vec<JarRole>);

impl TryFrom<Vec<JarRole>> for Classpath {
    type Error = ClasspathError;

    fn try_from(roles: Vec<JarRole>) -> Result<Self, ClasspathError> {
        if roles.is_empty() {
            return Err(ClasspathError::Empty);
        }
        for (index, &role) in roles.iter().enumerate() {
            if roles[..index].contains(&role) {
                return Err(ClasspathError::Duplicate(role));
            }
        }
        Ok(Self(roles))
    }
}

#[derive(Debug)]
enum ClasspathError {
    Empty,
    Duplicate(JarRole),
}

impl Display for ClasspathError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("the class path names no jar; name at least one"),
            Self::Duplicate(role) => write!(
                formatter,
                "the class path names {} twice; name it once",
                role.name_in_definition()
            ),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Constant {
    pub(crate) class: String,
    pub(crate) field: String,
    #[serde(rename = "type")]
    pub(crate) rust_type: RustType,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    classpath: Classpath,
    constants: BTreeMap<String, Constant>,
}

impl Definition {
    /// # Errors
    /// Returns the error that stops reading the file.
    pub fn read(file: &Path) -> Result<Self, DefinitionError> {
        let text = fs::read_to_string(file).map_err(|source| DefinitionError::Read {
            file: file.to_owned(),
            source,
        })?;
        toml::from_str(&text).map_err(|source| DefinitionError::Parse {
            file: file.to_owned(),
            source,
        })
    }

    #[must_use]
    pub fn classpath(&self) -> &[JarRole] {
        &self.classpath.0
    }

    pub(crate) fn constants_by_class(&self) -> BTreeMap<&str, Vec<(&str, &Constant)>> {
        self.constants
            .iter()
            .fold(BTreeMap::new(), |mut by_class, (name, constant)| {
                by_class
                    .entry(constant.class.as_str())
                    .or_insert_with(Vec::new)
                    .push((name.as_str(), constant));
                by_class
            })
    }
}

#[derive(Debug)]
pub enum DefinitionError {
    Read {
        file: PathBuf,
        source: io::Error,
    },
    Parse {
        file: PathBuf,
        source: toml::de::Error,
    },
}

impl Display for DefinitionError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { file, .. } => write!(formatter, "cannot read {}", file.display()),
            Self::Parse { file, .. } => write!(
                formatter,
                "{} does not hold a valid definition",
                file.display()
            ),
        }
    }
}

impl StdError for DefinitionError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
        }
    }
}
