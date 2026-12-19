// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs, io};

use librehup_cause_chain::CauseChain;
use librehup_words::{WordsError, generate_words};

const TEMPORARY_EXTENSION: &str = "partial";

fn main() -> ExitCode {
    write_words().map_or_else(
        |error| {
            eprintln!("{}", CauseChain(&error));
            ExitCode::FAILURE
        },
        |()| ExitCode::SUCCESS,
    )
}

fn write_words() -> Result<(), CommandError> {
    let mut arguments = env::args_os().skip(1);
    let (Some(directory), Some(output), None) =
        (arguments.next(), arguments.next(), arguments.next())
    else {
        return Err(CommandError::Usage);
    };
    let code = generate_words(directory.as_ref()).map_err(CommandError::Generate)?;
    replace_file(Path::new(&output), code.as_bytes())
}

fn replace_file(output: &Path, contents: &[u8]) -> Result<(), CommandError> {
    let temporary = output.with_added_extension(TEMPORARY_EXTENSION);
    fs::write(&temporary, contents)
        .map_err(|source| CommandError::WriteTemporary {
            temporary: temporary.clone(),
            source,
        })
        .and_then(|()| {
            fs::rename(&temporary, output).map_err(|source| CommandError::Place {
                output: output.to_path_buf(),
                source,
            })
        })
        .map_err(|failure| remove_temporary_after(temporary, failure))
}

fn remove_temporary_after(temporary: PathBuf, failure: CommandError) -> CommandError {
    match fs::remove_file(&temporary) {
        Err(cleanup) if cleanup.kind() != io::ErrorKind::NotFound => {
            CommandError::RemoveTemporary {
                temporary,
                failure: Box::new(failure),
                cleanup,
            }
        }
        _ => failure,
    }
}

#[derive(Debug)]
enum CommandError {
    Usage,
    Generate(WordsError),
    WriteTemporary {
        temporary: PathBuf,
        source: io::Error,
    },
    Place {
        output: PathBuf,
        source: io::Error,
    },
    RemoveTemporary {
        temporary: PathBuf,
        failure: Box<CommandError>,
        cleanup: io::Error,
    },
}

impl Display for CommandError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage => formatter.write_str(
                "usage: librehup-words <words directory> <output.rs>, with one <language>.yaml \
                 in the words directory for each language of librehup-language",
            ),
            Self::Generate(_) => formatter.write_str("cannot generate the words"),
            Self::WriteTemporary { temporary, .. } => {
                write!(
                    formatter,
                    "cannot write the words to {}",
                    temporary.display()
                )
            }
            Self::Place { output, .. } => {
                write!(formatter, "cannot move the words to {}", output.display())
            }
            Self::RemoveTemporary {
                temporary, failure, ..
            } => write!(
                formatter,
                "{}, and cannot remove {}",
                CauseChain(failure.as_ref()),
                temporary.display()
            ),
        }
    }
}

impl StdError for CommandError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Usage => None,
            Self::Generate(error) => Some(error),
            Self::WriteTemporary { source, .. } | Self::Place { source, .. } => Some(source),
            Self::RemoveTemporary { cleanup, .. } => Some(cleanup),
        }
    }
}
