// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::process::ExitCode;

use lavashell_build_script::{manifest_directory, output_directory, rerun_if_changed, run, write};
use librehup_words::{WordsError, generate_words};

const DIRECTORY: &str = "words";
const OUTPUT: &str = "words.rs";

#[must_use]
pub fn write_words() -> ExitCode {
    run(write_words_of_crate)
}

fn write_words_of_crate() -> Result<(), BuildScriptError> {
    let directory = manifest_directory()?.join(DIRECTORY);
    rerun_if_changed(&directory)?;
    let code = generate_words(&directory).map_err(BuildScriptError::Words)?;
    write(output_directory()?.join(OUTPUT), code)?;
    Ok(())
}

#[derive(Debug)]
pub enum BuildScriptError {
    Script(lavashell_build_script::BuildScriptError),
    Words(WordsError),
}

impl From<lavashell_build_script::BuildScriptError> for BuildScriptError {
    fn from(error: lavashell_build_script::BuildScriptError) -> Self {
        Self::Script(error)
    }
}

impl Display for BuildScriptError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Script(_) => formatter.write_str("the build script cannot run"),
            Self::Words(_) => formatter.write_str("cannot generate the words of the crate"),
        }
    }
}

impl StdError for BuildScriptError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Script(error) => Some(error),
            Self::Words(error) => Some(error),
        }
    }
}
