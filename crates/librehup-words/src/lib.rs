// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fmt::{self, Display, Formatter};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use librehup_language::Language;

mod catalog;
mod name;
mod rust_code;
mod rust_names;
mod template;
mod yaml;

use catalog::Catalog;
pub use catalog::CatalogError;
pub use rust_names::{RustNameClash, RustNameSource};
pub use template::TemplateError;
pub use yaml::YamlError;

const EXTENSION: &str = "yaml";

/// # Errors
/// Returns the step that failed, with the file and the words it failed on.
pub fn generate_words(directory: &Path) -> Result<String, WordsError> {
    let expected = Language::ALL.map(|language| (language, file_of(directory, language)));
    check_files(directory, &expected)?;
    let texts = expected
        .into_iter()
        .map(|(language, file)| {
            fs::read_to_string(&file)
                .map(|text| (language, text))
                .map_err(|source| WordsError::Read { file, source })
        })
        .collect::<Result<Vec<_>, WordsError>>()?;
    let catalog = Catalog::read(texts)?;
    rust_names::check_rust_names(catalog.reference()).map_err(WordsError::RustNames)?;
    rust_code::generate(&catalog).map_err(WordsError::Generate)
}

fn file_of(directory: &Path, language: Language) -> PathBuf {
    directory
        .join(language.subtag().as_str())
        .with_extension(EXTENSION)
}

fn check_files(directory: &Path, expected: &[(Language, PathBuf)]) -> Result<(), WordsError> {
    let listing = fs::read_dir(directory).map_err(|source| WordsError::List {
        directory: directory.to_owned(),
        source,
    })?;
    let mut extra = Vec::new();
    for entry in listing {
        let entry = entry.map_err(|source| WordsError::List {
            directory: directory.to_owned(),
            source,
        })?;
        if !expected.iter().any(|(_, file)| *file == entry.path()) {
            extra.push(entry.file_name());
        }
    }
    extra.sort();
    if !extra.is_empty() {
        return Err(WordsError::ExtraFiles(extra));
    }
    match expected.iter().find(|(_, file)| !file.is_file()) {
        Some((language, file)) => Err(WordsError::Missing {
            language: *language,
            file: file.clone(),
        }),
        None => Ok(()),
    }
}

#[derive(Debug)]
pub enum WordsError {
    List {
        directory: PathBuf,
        source: io::Error,
    },
    ExtraFiles(Vec<OsString>),
    Missing {
        language: Language,
        file: PathBuf,
    },
    Read {
        file: PathBuf,
        source: io::Error,
    },
    Catalog(CatalogError),
    RustNames(RustNameClash),
    Generate(fmt::Error),
}

impl From<CatalogError> for WordsError {
    fn from(error: CatalogError) -> Self {
        Self::Catalog(error)
    }
}

impl Display for WordsError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::List { directory, .. } => {
                write!(formatter, "cannot list {}", directory.display())
            }
            Self::ExtraFiles(files) => write!(
                formatter,
                "the words directory has files {files:?} for no language of librehup-language"
            ),
            Self::Missing { language, file } => write!(
                formatter,
                "the words of {} are missing; write them to {}",
                language.subtag(),
                file.display()
            ),
            Self::Read { file, .. } => write!(formatter, "cannot read {}", file.display()),
            Self::Catalog(_) => formatter.write_str("the words do not agree"),
            Self::RustNames(_) => formatter.write_str("the words cannot become Rust code"),
            Self::Generate(_) => formatter.write_str("cannot write the Rust code of the words"),
        }
    }
}

impl StdError for WordsError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::List { source, .. } | Self::Read { source, .. } => Some(source),
            Self::Catalog(error) => Some(error),
            Self::RustNames(error) => Some(error),
            Self::Generate(error) => Some(error),
            Self::ExtraFiles(_) | Self::Missing { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
