// SPDX-License-Identifier: GPL-3.0-only
use log::{Level, LevelFilter, Record};

use crate::Priority;

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct LogEntry {
    pub priority: Priority,
    pub text: String,
}

impl LogEntry {
    pub fn of(record: &Record<'_>) -> Option<Self> {
        let priority = priority(record.level())?;
        let text = format!("{}: {}", record.target(), record.args()).replace('\0', "\u{FFFD}");
        Some(Self { priority, text })
    }

    pub fn is_written(level: Level) -> bool {
        priority(level).is_some()
    }

    pub fn max_written_level() -> LevelFilter {
        Level::iter()
            .filter(|level| Self::is_written(*level))
            .max()
            .map_or(LevelFilter::Off, |level| level.to_level_filter())
    }
}

const fn priority(level: Level) -> Option<Priority> {
    match level {
        Level::Error => Some(Priority::Error),
        Level::Warn => Some(Priority::Warning),
        Level::Info | Level::Debug | Level::Trace => None,
    }
}

#[cfg(test)]
mod tests {
    use log::{Level, LevelFilter, Record};

    use super::{LogEntry, Priority};

    fn entry(level: Level, text: &str) -> Option<LogEntry> {
        LogEntry::of(
            &Record::builder()
                .level(level)
                .target("renderer")
                .args(format_args!("{text}"))
                .build(),
        )
    }

    #[test]
    fn errors_and_warnings_are_written_with_their_target() {
        let written = |priority| {
            Some(LogEntry {
                priority,
                text: "renderer: frame dropped".to_owned(),
            })
        };
        assert_eq!(
            entry(Level::Error, "frame dropped"),
            written(Priority::Error)
        );
        assert_eq!(
            entry(Level::Warn, "frame dropped"),
            written(Priority::Warning)
        );
    }

    #[test]
    fn less_severe_levels_are_not_written() {
        for level in [Level::Info, Level::Debug, Level::Trace] {
            assert_eq!(entry(level, "frame dropped"), None);
        }
        assert_eq!(LogEntry::max_written_level(), LevelFilter::Warn);
    }

    #[test]
    fn a_nul_byte_does_not_end_the_entry() {
        let text = entry(Level::Error, "before\0after").map(|entry| entry.text);
        assert_eq!(text.as_deref(), Some("renderer: before\u{FFFD}after"));
    }
}
