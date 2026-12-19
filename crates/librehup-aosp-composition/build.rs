// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::process::ExitCode;

use librehup_aosp_constants_build_script::write_aosp_constants;
use librehup_words_build_script::write_words;

fn main() -> ExitCode {
    let words = write_words();
    if words != ExitCode::SUCCESS || !build_rs::input::cargo_feature("receiver-bench") {
        return words;
    }
    write_aosp_constants()
}
