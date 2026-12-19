// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::error::Error as StdError;
use std::ffi::OsStr;
use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs, io, process};

use librehup_language::Language;
use librehup_words::{WordsError, generate_words};

const WORDS: &str = "title: \"Vitals\"\ngear: \"Gear {number}\"\n";

struct ScratchDirectory(PathBuf);

impl ScratchDirectory {
    fn new(test: &str) -> io::Result<Self> {
        let path = env::temp_dir().join(format!("librehup-words-{test}-{}", process::id()));
        if let Err(error) = fs::remove_dir_all(&path)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
        fs::create_dir(&path)?;
        Ok(Self(path))
    }

    fn words_directory(&self, words_of: impl Fn(Language) -> &'static str) -> io::Result<PathBuf> {
        let directory = self.0.join("words");
        fs::create_dir(&directory)?;
        for language in Language::ALL {
            let file = directory.join(format!("{}.yaml", language.subtag().as_str()));
            fs::write(file, words_of(language))?;
        }
        Ok(directory)
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("cannot remove {}: {error}", self.0.display());
        }
    }
}

fn run_command(arguments: &[&OsStr]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_librehup-words"))
        .args(arguments)
        .output()
}

fn partial_of(output: &Path) -> PathBuf {
    output.with_added_extension("partial")
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn the_command_writes_the_code_that_generate_words_returns() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("writes")?;
    let directory = scratch.words_directory(|_| WORDS)?;
    let output = scratch.0.join("words.rs");

    let run = run_command(&[directory.as_os_str(), output.as_os_str()])?;

    assert!(run.status.success(), "{}", stderr_of(&run));
    assert_eq!(stderr_of(&run), "");
    assert_eq!(fs::read(&output)?, generate_words(&directory)?.into_bytes());
    assert!(!partial_of(&output).exists());
    Ok(())
}

#[test]
fn words_that_cannot_be_moved_to_the_output_leave_no_partial_file() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("unplaced")?;
    let directory = scratch.words_directory(|_| WORDS)?;
    let output = scratch.0.join("words.rs");
    fs::create_dir(&output)?;
    fs::write(output.join("kept"), "")?;

    let run = run_command(&[directory.as_os_str(), output.as_os_str()])?;

    assert!(!run.status.success());
    assert!(
        stderr_of(&run).starts_with(&format!("cannot move the words to {}: ", output.display())),
        "{}",
        stderr_of(&run)
    );
    assert!(output.join("kept").exists());
    assert!(!partial_of(&output).exists());
    Ok(())
}

#[test]
fn a_missing_words_directory_fails_with_its_path() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("missing")?;
    let directory = scratch.0.join("words");
    let output = scratch.0.join("words.rs");

    let run = run_command(&[directory.as_os_str(), output.as_os_str()])?;

    assert!(!run.status.success());
    assert!(
        stderr_of(&run).starts_with(&format!(
            "cannot generate the words: cannot list {}: ",
            directory.display()
        )),
        "{}",
        stderr_of(&run)
    );
    assert!(!output.exists());
    Ok(())
}

#[test]
fn words_that_do_not_read_as_text_fail_with_their_line() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("unreadable")?;
    let directory = scratch.words_directory(|language| match language {
        Language::En => WORDS,
        Language::De => "title: \"Vitalwerte\"\ngear:\n",
    })?;
    let output = scratch.0.join("words.rs");

    let run = run_command(&[directory.as_os_str(), output.as_os_str()])?;

    assert!(!run.status.success());
    assert_eq!(
        stderr_of(&run),
        "cannot generate the words: the words do not agree: the words of de cannot be read: \
         line 2 has no words\n"
    );
    assert!(!output.exists());
    Ok(())
}

#[test]
fn a_command_line_without_exactly_two_paths_fails_with_the_usage() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("usage")?;
    let directory = scratch.words_directory(|_| WORDS)?;
    let output = scratch.0.join("words.rs");
    let extra = Path::new("extra");

    for arguments in [
        vec![],
        vec![directory.as_os_str()],
        vec![directory.as_os_str(), output.as_os_str(), extra.as_os_str()],
    ] {
        let run = run_command(&arguments)?;

        assert!(!run.status.success(), "{arguments:?}");
        assert!(
            stderr_of(&run).starts_with("usage: librehup-words <words directory> <output.rs>"),
            "{arguments:?}: {}",
            stderr_of(&run)
        );
        assert!(!output.exists(), "{arguments:?}");
    }
    Ok(())
}

#[derive(Debug)]
enum TestError {
    Io(io::Error),
    Words(WordsError),
}

impl From<io::Error> for TestError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<WordsError> for TestError {
    fn from(error: WordsError) -> Self {
        Self::Words(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(_) => formatter.write_str("a file step of the test failed"),
            Self::Words(_) => formatter.write_str("generate_words failed"),
        }
    }
}

impl StdError for TestError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Words(error) => Some(error),
        }
    }
}
