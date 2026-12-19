// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::iter;

use crate::name::is_snake_case_name;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    pub(crate) key: String,
    pub(crate) value: String,
    pub(crate) line: usize,
}

pub(crate) fn read_mapping(text: &str) -> Result<Vec<Entry>, YamlError> {
    let lines = text.split('\n').collect::<Vec<_>>();
    for (index, line) in lines.iter().enumerate() {
        if line.contains('\r') {
            return Err(YamlError::new(index + 1, YamlProblem::CarriageReturn));
        }
        if line.contains('\t') {
            return Err(YamlError::new(index + 1, YamlProblem::Tab));
        }
    }
    let mut entries = Vec::new();
    let mut index = 0;
    while let Some(&line) = lines.get(index) {
        let number = index + 1;
        index += 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(' ') {
            return Err(YamlError::new(number, YamlProblem::IndentedOutsideValue));
        }
        let (key, rest) = line
            .split_once(':')
            .ok_or(YamlError::new(number, YamlProblem::NotKeyValue))?;
        if !is_snake_case_name(key) {
            return Err(YamlError::new(number, YamlProblem::Key(key.to_owned())));
        }
        if !(rest.is_empty() || rest.starts_with(' ')) {
            return Err(YamlError::new(number, YamlProblem::NotKeyValue));
        }
        let following = lines.get(index..).unwrap_or_default();
        let continued = following
            .iter()
            .take_while(|line| line.trim().is_empty() || line.starts_with(' '))
            .count();
        let continued =
            without_trailing_blank_lines(following.get(..continued).unwrap_or_default());
        let value = read_scalar(rest.trim_start(), continued)
            .map_err(|problem| YamlError::new(number, problem))?;
        index += continued.len();
        entries.push(Entry {
            key: key.to_owned(),
            value,
            line: number,
        });
    }
    Ok(entries)
}

fn without_trailing_blank_lines<'a>(lines: &'a [&'a str]) -> &'a [&'a str] {
    let blank = lines
        .iter()
        .rev()
        .take_while(|line| line.trim().is_empty())
        .count();
    lines.get(..lines.len() - blank).unwrap_or_default()
}

fn read_scalar(first: &str, continued: &[&str]) -> Result<String, YamlProblem> {
    let lines = iter::once(first)
        .chain(continued.iter().map(|line| line.trim_start()))
        .skip_while(|line| line.is_empty() || is_comment(line))
        .collect::<Vec<_>>();
    let value = match lines.first().and_then(|line| line.chars().next()) {
        None => return Err(YamlProblem::EmptyValue),
        Some('"') => read_quoted(&lines, Quote::Double)?,
        Some('\'') => read_quoted(&lines, Quote::Single)?,
        Some(indicator @ ('|' | '>')) => return Err(YamlProblem::BlockScalar(indicator)),
        Some(
            indicator @ ('-' | '?' | ':' | ',' | '[' | ']' | '{' | '}' | '#' | '&' | '*' | '!'
            | '%' | '@' | '`'),
        ) => return Err(YamlProblem::NeedsQuotes(indicator.to_string())),
        Some(_) => read_plain(&lines)?,
    };
    if value.is_empty() {
        return Err(YamlProblem::EmptyValue);
    }
    Ok(value)
}

fn is_comment(line: &str) -> bool {
    line.starts_with('#')
}

fn read_plain(lines: &[&str]) -> Result<String, YamlProblem> {
    let mut content = Vec::with_capacity(lines.len());
    let mut commented = false;
    for line in lines {
        if line.is_empty() {
            content.push(*line);
            continue;
        }
        if is_comment(line) {
            commented = true;
            continue;
        }
        if commented {
            return Err(YamlProblem::AfterComment((*line).to_owned()));
        }
        let (line, comment) = line
            .split_once(" #")
            .map_or((*line, None), |(text, comment)| (text, Some(comment)));
        let line = line.trim_end();
        commented = comment.is_some();
        if line.contains(": ") || line.ends_with(':') {
            return Err(YamlProblem::NeedsQuotes(line.to_owned()));
        }
        content.push(line);
    }
    let value = fold(&content);
    if reads_as_other_than_text(&value) {
        return Err(YamlProblem::NeedsQuotes(value));
    }
    Ok(value)
}

fn reads_as_other_than_text(value: &str) -> bool {
    const NOT_TEXT: [&str; 13] = [
        "~", "null", "true", "false", "yes", "no", "on", "off", "y", "n", ".inf", "-.inf", ".nan",
    ];
    NOT_TEXT.iter().any(|word| value.eq_ignore_ascii_case(word))
        || value.parse::<f64>().is_ok()
        || value.starts_with("0x")
        || value.starts_with("0o")
}

#[derive(Clone, Copy)]
enum Quote {
    Single,
    Double,
}

impl Quote {
    const fn mark(self) -> char {
        match self {
            Self::Single => '\'',
            Self::Double => '"',
        }
    }
}

enum LineEnd {
    Folded,
    Escaped,
}

fn read_quoted(lines: &[&str], quote: Quote) -> Result<String, YamlProblem> {
    let mut value = String::new();
    let mut blank_lines = 0;
    let mut previous_end = None;
    let mut remaining = lines.iter();
    while let Some(line) = remaining.next() {
        let mut characters = line.chars().peekable();
        match previous_end {
            None => {
                let _opening_quote = characters.next_if_eq(&quote.mark());
            }
            Some(_) if line.is_empty() => {
                blank_lines += 1;
                continue;
            }
            Some(LineEnd::Escaped) => {}
            Some(LineEnd::Folded) if blank_lines == 0 => value.push(' '),
            Some(LineEnd::Folded) => value.extend(iter::repeat_n('\n', blank_lines)),
        }
        blank_lines = 0;
        let mut text = String::new();
        let mut escaped_up_to = 0;
        let mut end = LineEnd::Folded;
        while let Some(character) = characters.next() {
            match (quote, character) {
                (Quote::Single, '\'') if characters.next_if_eq(&'\'').is_some() => text.push('\''),
                (_, closing) if closing == quote.mark() => {
                    value.push_str(&text);
                    let rest = characters.collect::<String>();
                    let rest = rest.trim_start();
                    if !(rest.is_empty() || rest.starts_with('#')) {
                        return Err(YamlProblem::AfterQuote(rest.to_owned()));
                    }
                    if let Some(after) =
                        remaining.find(|line| !(line.is_empty() || is_comment(line)))
                    {
                        return Err(YamlProblem::AfterQuote((*after).to_owned()));
                    }
                    return Ok(value);
                }
                (Quote::Double, '\\') => match characters.next() {
                    None => end = LineEnd::Escaped,
                    Some(escape) => {
                        text.push(unescape(escape, &mut characters)?);
                        escaped_up_to = text.len();
                    }
                },
                (_, other) => text.push(other),
            }
        }
        match end {
            LineEnd::Escaped => value.push_str(&text),
            LineEnd::Folded => {
                let (kept, folded) = text.split_at(escaped_up_to);
                value.push_str(kept);
                value.push_str(folded.trim_end());
            }
        }
        previous_end = Some(end);
    }
    Err(YamlProblem::UnclosedQuote)
}

fn unescape(
    escape: char,
    characters: &mut impl Iterator<Item = char>,
) -> Result<char, YamlProblem> {
    let mut hexadecimal = |digits: usize| {
        let code = characters.take(digits).collect::<String>();
        Some(&code)
            .filter(|code| code.len() == digits)
            .and_then(|code| u32::from_str_radix(code, 16).ok())
            .and_then(char::from_u32)
            .ok_or(YamlProblem::Escape(format!("{escape}{code}")))
    };
    match escape {
        '0' => Ok('\0'),
        'a' => Ok('\u{7}'),
        'b' => Ok('\u{8}'),
        't' => Ok('\t'),
        'n' => Ok('\n'),
        'v' => Ok('\u{b}'),
        'f' => Ok('\u{c}'),
        'r' => Ok('\r'),
        'e' => Ok('\u{1b}'),
        ' ' => Ok(' '),
        '"' => Ok('"'),
        '/' => Ok('/'),
        '\\' => Ok('\\'),
        'N' => Ok('\u{85}'),
        '_' => Ok('\u{a0}'),
        'L' => Ok('\u{2028}'),
        'P' => Ok('\u{2029}'),
        'x' => hexadecimal(2),
        'u' => hexadecimal(4),
        'U' => hexadecimal(8),
        other => Err(YamlProblem::Escape(other.to_string())),
    }
}

fn fold(lines: &[&str]) -> String {
    let mut value = String::new();
    let mut blank_lines = 0;
    for line in lines {
        if line.is_empty() {
            blank_lines += 1;
            continue;
        }
        if !value.is_empty() {
            if blank_lines == 0 {
                value.push(' ');
            } else {
                value.extend(iter::repeat_n('\n', blank_lines));
            }
        }
        blank_lines = 0;
        value.push_str(line);
    }
    value
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct YamlError {
    pub(crate) line: usize,
    pub(crate) problem: YamlProblem,
}

impl YamlError {
    const fn new(line: usize, problem: YamlProblem) -> Self {
        Self { line, problem }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum YamlProblem {
    CarriageReturn,
    Tab,
    IndentedOutsideValue,
    NotKeyValue,
    Key(String),
    EmptyValue,
    BlockScalar(char),
    NeedsQuotes(String),
    UnclosedQuote,
    AfterQuote(String),
    AfterComment(String),
    Escape(String),
}

impl Display for YamlError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {} ", self.line)?;
        match &self.problem {
            YamlProblem::CarriageReturn => {
                formatter.write_str("contains a carriage return; end lines with a line feed only")
            }
            YamlProblem::Tab => formatter.write_str("contains a tab; indent with spaces"),
            YamlProblem::IndentedOutsideValue => {
                formatter.write_str("is indented but continues no value")
            }
            YamlProblem::NotKeyValue => formatter.write_str("is not `key: value`"),
            YamlProblem::Key(key) => write!(
                formatter,
                "has key {key:?}, which is not lowercase ASCII letters, digits and underscores \
                 starting with a letter and no Rust keyword"
            ),
            YamlProblem::EmptyValue => formatter.write_str("has no words"),
            YamlProblem::BlockScalar(indicator) => write!(
                formatter,
                "starts a block scalar with {indicator:?}; write the words in quotes instead"
            ),
            YamlProblem::NeedsQuotes(value) => {
                write!(
                    formatter,
                    "has {value:?}, which YAML reads as other than text; quote it"
                )
            }
            YamlProblem::UnclosedQuote => formatter.write_str("opens a quote that never closes"),
            YamlProblem::AfterQuote(rest) => {
                write!(formatter, "has {rest:?} after the closing quote")
            }
            YamlProblem::AfterComment(line) => write!(
                formatter,
                "has {line:?} after a comment, which ends the words; put the comment after \
                 the last line of the words, or quote words that contain #"
            ),
            YamlProblem::Escape(escape) => write!(formatter, "has unknown escape \\{escape}"),
        }
    }
}

impl StdError for YamlError {}
