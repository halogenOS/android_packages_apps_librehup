// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod database;

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fmt::{Display, Formatter};
use std::path::PathBuf;
use std::process::ExitCode;

use librehup_cause_chain::CauseChain;

use crate::database::{PrepareError, checkout_directory, prepare_checkout};

struct Arguments {
    url: String,
    source: PathBuf,
    root: PathBuf,
}

impl Arguments {
    fn read(mut arguments: impl Iterator<Item = OsString>) -> Result<Self, CommandError> {
        let (Some(url), Some(source), Some(root), None) = (
            arguments.next(),
            arguments.next(),
            arguments.next(),
            arguments.next(),
        ) else {
            return Err(CommandError::Usage);
        };
        Ok(Self {
            url: url.into_string().map_err(|_| CommandError::Usage)?,
            source: source.into(),
            root: root.into(),
        })
    }
}

#[derive(Debug)]
enum CommandError {
    Usage,
    Prepare(PrepareError),
}

impl From<PrepareError> for CommandError {
    fn from(error: PrepareError) -> Self {
        Self::Prepare(error)
    }
}

impl Display for CommandError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usage => formatter.write_str(
                "usage: librehup-prepare-advisory-database <database-url> <database-source> <advisory-root>",
            ),
            Self::Prepare(_) => formatter.write_str("cannot prepare the advisory database"),
        }
    }
}

impl StdError for CommandError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Usage => None,
            Self::Prepare(error) => Some(error),
        }
    }
}

fn run() -> Result<(), CommandError> {
    let arguments = Arguments::read(std::env::args_os().skip(1))?;
    let checkout = checkout_directory(&arguments.root, &arguments.url)?;
    Ok(prepare_checkout(&arguments.source, &checkout)?)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("librehup-prepare-advisory-database: {}", CauseChain(&error));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::io;
    use std::path::PathBuf;

    use super::{CommandError, PrepareError};

    #[test]
    fn a_wrapper_names_its_own_operation_and_returns_the_inner_error_as_source() {
        let prepare = || PrepareError::MarkFetched {
            checkout: PathBuf::from("checkout"),
            error: io::Error::other("the disk is full"),
        };
        let wrapper = CommandError::Prepare(prepare());
        assert_eq!(
            wrapper.source().map(ToString::to_string),
            Some(prepare().to_string())
        );
        assert_ne!(wrapper.to_string(), prepare().to_string());
    }
}
