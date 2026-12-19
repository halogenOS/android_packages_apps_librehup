// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::process::ExitCode;

use librehup_aosp_constants_build_script::write_aosp_constants;

fn main() -> ExitCode {
    write_aosp_constants()
}
