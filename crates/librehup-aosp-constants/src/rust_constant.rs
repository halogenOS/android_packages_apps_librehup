// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter, Write};
use std::str::FromStr;

use serde::Deserialize;

use crate::class_file::{JavaType, JavaValue};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(try_from = "String")]
pub enum RustType {
    I8,
    I32,
    I64,
    U16,
    U32,
    Usize,
    Str,
}

impl RustType {
    pub(crate) const ALL: [Self; 7] = [
        Self::I8,
        Self::I32,
        Self::I64,
        Self::U16,
        Self::U32,
        Self::Usize,
        Self::Str,
    ];

    pub(crate) const fn name_in_definition(self) -> &'static str {
        match self {
            Self::Str => "str",
            integer => integer.name_in_rust(),
        }
    }

    const fn name_in_rust(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::Usize => "usize",
            Self::Str => "&str",
        }
    }

    pub(crate) const fn java_type(self) -> JavaType {
        match self {
            Self::I8 => JavaType::Byte,
            Self::I32 | Self::U16 | Self::U32 | Self::Usize => JavaType::Int,
            Self::I64 => JavaType::Long,
            Self::Str => JavaType::String,
        }
    }

    const fn holding_every(java_type: JavaType) -> Self {
        match java_type {
            JavaType::Byte => Self::I8,
            JavaType::Int => Self::I32,
            JavaType::Long => Self::I64,
            JavaType::String => Self::Str,
        }
    }

    fn holds(self, number: u64) -> bool {
        match self {
            Self::I8 => i8::try_from(number).is_ok(),
            Self::I32 => i32::try_from(number).is_ok(),
            Self::I64 => i64::try_from(number).is_ok(),
            Self::U16 => u16::try_from(number).is_ok(),
            Self::U32 | Self::Usize => u32::try_from(number).is_ok(),
            Self::Str => false,
        }
    }
}

#[derive(Debug)]
pub struct UnknownRustType(String);

impl FromStr for RustType {
    type Err = UnknownRustType;

    fn from_str(text: &str) -> Result<Self, UnknownRustType> {
        Self::ALL
            .into_iter()
            .find(|rust_type| rust_type.name_in_definition() == text)
            .ok_or_else(|| UnknownRustType(text.to_owned()))
    }
}

impl TryFrom<String> for RustType {
    type Error = UnknownRustType;

    fn try_from(text: String) -> Result<Self, UnknownRustType> {
        text.parse()
    }
}

impl Display for UnknownRustType {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} is not a Rust type of a constant; write one of",
            self.0
        )?;
        RustType::ALL
            .iter()
            .try_for_each(|known| write!(formatter, " {}", known.name_in_definition()))
    }
}

impl StdError for UnknownRustType {}

pub(crate) enum Literal {
    Integer(u64),
    Text(String),
}

impl Literal {
    pub(crate) fn new(value: JavaValue<'_>, rust_type: RustType) -> Result<Self, ValueError> {
        match value {
            JavaValue::Integer(number) => integer(number.into(), rust_type),
            JavaValue::Long(number) => integer(number, rust_type),
            JavaValue::String(text) => plain_text(text),
        }
    }
}

fn integer(number: i64, rust_type: RustType) -> Result<Literal, ValueError> {
    let magnitude = u64::try_from(number).map_err(|_| ValueError::Negative(number))?;
    if rust_type.holds(magnitude) {
        Ok(Literal::Integer(magnitude))
    } else {
        Err(ValueError::OutOfRange {
            number,
            rust_type,
            wide_enough: RustType::holding_every(rust_type.java_type()),
        })
    }
}

fn plain_text(text: &[u8]) -> Result<Literal, ValueError> {
    let plain = !text.is_empty()
        && text
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/._-".contains(byte));
    if plain {
        Ok(Literal::Text(
            text.iter().copied().map(char::from).collect(),
        ))
    } else {
        Err(ValueError::NotPlainText(
            String::from_utf8_lossy(text).into_owned(),
        ))
    }
}

impl Display for Literal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(number) => {
                let digits = number.to_string();
                for (index, digit) in digits.chars().enumerate() {
                    if index > 0 && (digits.len() - index) % 3 == 0 {
                        formatter.write_char('_')?;
                    }
                    formatter.write_char(digit)?;
                }
                Ok(())
            }
            Self::Text(text) => write!(formatter, "{text:?}"),
        }
    }
}

pub(crate) struct RustConstant<'a> {
    pub(crate) name: &'a str,
    pub(crate) rust_type: RustType,
    pub(crate) value: Literal,
}

impl Display for RustConstant<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        writeln!(
            formatter,
            "pub(crate) const {}: {} = {};",
            self.name,
            self.rust_type.name_in_rust(),
            self.value
        )
    }
}

#[derive(Debug)]
pub enum ValueError {
    Negative(i64),
    OutOfRange {
        number: i64,
        rust_type: RustType,
        wide_enough: RustType,
    },
    NotPlainText(String),
}

impl Display for ValueError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Negative(number) => write!(
                formatter,
                "the value {number} is negative, and only integers from 0 up are taken; name \
                 another field, or remove the line"
            ),
            Self::OutOfRange {
                number,
                rust_type,
                wide_enough,
            } => write!(
                formatter,
                "the value {number} does not fit {}; declare the constant as {}",
                rust_type.name_in_definition(),
                wide_enough.name_in_definition()
            ),
            Self::NotPlainText(text) => write!(
                formatter,
                "the value {text:?} is not plain text of ASCII letters, digits, '/', '.', '_' and \
                 '-'; name another field, or remove the line"
            ),
        }
    }
}

impl StdError for ValueError {}
