// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::process::ExitCode;

use librehup_words_build_script::write_words;

fn main() -> ExitCode {
    write_words()
}
