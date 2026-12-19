// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fmt::{self, Display, Formatter};
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs, io};

use librehup_aosp_constants::{
    Definition, DefinitionError, GenerateError, JarRole, UnknownJarRole, generate,
};
use librehup_cause_chain::CauseChain;

fn main() -> ExitCode {
    write_constants().map_or_else(
        |error| {
            eprintln!("{}", CauseChain(&error));
            ExitCode::FAILURE
        },
        |()| ExitCode::SUCCESS,
    )
}

fn write_constants() -> Result<(), CommandError> {
    let mut arguments = env::args_os().skip(1);
    let (Some(definition), Some(output)) = (arguments.next(), arguments.next()) else {
        return Err(CommandError::Usage);
    };
    let definition = Definition::read(definition.as_ref()).map_err(CommandError::Definition)?;
    let jars = arguments
        .map(parse_jar_argument)
        .collect::<Result<Vec<_>, _>>()?;
    let constants = generate(&definition, &jars).map_err(CommandError::Generate)?;
    let output = PathBuf::from(output);
    fs::write(&output, constants).map_err(|source| CommandError::Write { output, source })
}

fn parse_jar_argument(argument: OsString) -> Result<(JarRole, PathBuf), CommandError> {
    let text = argument
        .into_string()
        .map_err(|argument| CommandError::JarArgument(argument.to_string_lossy().into_owned()))?;
    let (role, jar) = text
        .split_once('=')
        .ok_or_else(|| CommandError::JarArgument(text.clone()))?;
    let role = role.parse().map_err(CommandError::JarRole)?;
    Ok((role, PathBuf::from(jar)))
}

#[derive(Debug)]
enum CommandError {
    Usage,
    Definition(DefinitionError),
    JarArgument(String),
    JarRole(UnknownJarRole),
    Generate(GenerateError),
    Write { output: PathBuf, source: io::Error },
}

impl Display for CommandError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage => formatter.write_str(
                "usage: librehup-aosp-constants <definition> <output.rs> <role>=<jar>..., with \
                 one jar for each role of the class path of the definition",
            ),
            Self::Definition(_) => formatter.write_str("cannot read the constants definition"),
            Self::JarArgument(argument) => write!(
                formatter,
                "{argument} does not name a jar as <role>=<jar>; write one of the roles of the \
                 class path of the definition before the jar"
            ),
            Self::JarRole(_) => formatter.write_str("cannot read the role of a jar"),
            Self::Generate(_) => formatter.write_str("cannot generate the AOSP constants"),
            Self::Write { output, .. } => write!(
                formatter,
                "cannot write the AOSP constants to {}",
                output.display()
            ),
        }
    }
}

impl StdError for CommandError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Usage | Self::JarArgument(_) => None,
            Self::Definition(error) => Some(error),
            Self::JarRole(error) => Some(error),
            Self::Generate(error) => Some(error),
            Self::Write { source, .. } => Some(source),
        }
    }
}
