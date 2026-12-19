// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::ffi::{CString, NulError, c_char, c_int};
use std::fmt::{Display, Formatter};
use std::panic;

use librehup_cause_chain::CauseChain;
use log::{Log, Metadata, Record, SetLoggerError};

use crate::Priority;
use crate::log_entry::LogEntry;

mod constants {
    include!(concat!(env!("OUT_DIR"), "/aosp_constants.rs"));
}

pub const TAG: &str = "librehup";

impl Priority {
    const fn level(self) -> c_int {
        match self {
            Self::Info => constants::INFO,
            Self::Warning => constants::WARN,
            Self::Error => constants::ERROR,
        }
    }
}

#[link(name = "log")]
unsafe extern "C" {
    /// # Safety
    /// `tag` and `text` must point to NUL-terminated strings that stay valid for the call.
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

/// # Errors
/// Returns an error when `tag` or `text` contains a NUL byte, or when the log does not write the
/// entry.
pub fn write(priority: Priority, tag: &str, text: &str) -> Result<(), LogError> {
    let tag = CString::new(tag).map_err(LogError::Tag)?;
    let text = CString::new(text).map_err(LogError::Text)?;
    // SAFETY: `tag` and `text` are NUL-terminated strings that live until the end of this
    // function, which outlasts the call, and the call does not use them after it returns.
    let written = unsafe { __android_log_write(priority.level(), tag.as_ptr(), text.as_ptr()) };
    if written < 0 {
        return Err(LogError::Rejected(written));
    }
    Ok(())
}

pub fn log_warning(what: &str, error: &dyn StdError) {
    let text = format!("{what}: {}", CauseChain(error));
    let _the_log_is_where_a_failure_ends = write(Priority::Warning, TAG, &text);
}

pub fn record_panics() {
    panic::set_hook(Box::new(|panic| {
        let _the_log_is_where_a_panic_ends = write(Priority::Error, TAG, &panic.to_string());
    }));
}

/// # Errors
/// Returns an error when the log crate already has a logger.
pub fn forward_log_records() -> Result<(), LogError> {
    log::set_logger(&AospLogger).map_err(LogError::LoggerSet)?;
    log::set_max_level(LogEntry::max_written_level());
    Ok(())
}

struct AospLogger;

impl Log for AospLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        LogEntry::is_written(metadata.level())
    }

    fn log(&self, record: &Record<'_>) {
        if let Some(entry) = LogEntry::of(record) {
            let _the_log_is_where_a_failure_ends = write(entry.priority, TAG, &entry.text);
        }
    }

    fn flush(&self) {}
}

#[derive(Debug)]
pub enum LogError {
    Tag(NulError),
    Text(NulError),
    Rejected(c_int),
    LoggerSet(SetLoggerError),
}

impl Display for LogError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tag(_) => formatter.write_str("the tag of a log entry contains a NUL byte"),
            Self::Text(_) => formatter.write_str("the text of a log entry contains a NUL byte"),
            Self::Rejected(code) => write!(formatter, "the AOSP log wrote nothing: {code}"),
            Self::LoggerSet(_) => formatter.write_str("the log crate already has a logger"),
        }
    }
}

impl StdError for LogError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Tag(error) | Self::Text(error) => Some(error),
            Self::LoggerSet(error) => Some(error),
            Self::Rejected(_) => None,
        }
    }
}
