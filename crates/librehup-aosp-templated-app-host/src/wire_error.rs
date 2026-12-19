// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use serde_json::error::Category;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WireError {
    category: WireErrorCategory,
    line: usize,
    column: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WireErrorCategory {
    Syntax,
    Shape,
    Truncated,
}

impl From<serde_json::Error> for WireError {
    fn from(error: serde_json::Error) -> Self {
        Self {
            category: match error.classify() {
                Category::Io | Category::Syntax => WireErrorCategory::Syntax,
                Category::Data => WireErrorCategory::Shape,
                Category::Eof => WireErrorCategory::Truncated,
            },
            line: error.line(),
            column: error.column(),
        }
    }
}

impl Display for WireError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let problem = match self.category {
            WireErrorCategory::Syntax => "is not JSON",
            WireErrorCategory::Shape => "does not have the expected shape",
            WireErrorCategory::Truncated => "ends early",
        };
        write!(
            formatter,
            "the templated app message {problem} at line {} column {}",
            self.line, self.column
        )
    }
}

impl StdError for WireError {}
