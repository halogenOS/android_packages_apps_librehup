// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::env;
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::path::PathBuf;
use std::process::ExitCode;

use lavashell_build_script::{manifest_directory, output_directory, rerun_if_changed, run, write};

use librehup_aosp_constants::{Definition, DefinitionError, GenerateError, JarRole, generate};

const DEFINITION: &str = "aosp-constants.toml";
const OUTPUT: &str = "aosp_constants.rs";

const fn variable(role: JarRole) -> &'static str {
    match role {
        JarRole::Platform => "LIBREHUP_AOSP_PLATFORM_JAR",
        JarRole::SystemStubs => "LIBREHUP_AOSP_SYSTEM_STUBS_JAR",
        JarRole::ProjectedAppContract => "LIBREHUP_PROJECTED_APP_CONTRACT",
    }
}

const fn description(role: JarRole) -> &'static str {
    match role {
        JarRole::Platform => "the android.jar of the SDK platform",
        JarRole::SystemStubs => "the system API stubs android.jar of prebuilts/sdk",
        JarRole::ProjectedAppContract => {
            "the contract.jar of the projected-app-contract package of the librehup flake"
        }
    }
}

fn jar_path(role: JarRole) -> Result<(JarRole, PathBuf), BuildScriptError> {
    build_rs::output::rerun_if_env_changed(variable(role));
    let path = env::var_os(variable(role))
        .map(PathBuf::from)
        .ok_or(BuildScriptError::JarNotSet(role))?;
    rerun_if_changed(&path)?;
    Ok((role, path))
}

#[must_use]
pub fn write_aosp_constants() -> ExitCode {
    if build_rs::input::cargo_cfg_target_os() == "android" {
        run(write_constants)
    } else {
        ExitCode::SUCCESS
    }
}

fn write_constants() -> Result<(), BuildScriptError> {
    let definition = manifest_directory()?.join(DEFINITION);
    rerun_if_changed(&definition)?;
    let definition = Definition::read(&definition).map_err(BuildScriptError::Definition)?;
    let jars = definition
        .classpath()
        .iter()
        .map(|&role| jar_path(role))
        .collect::<Result<Vec<_>, _>>()?;
    let constants = generate(&definition, &jars).map_err(BuildScriptError::Generate)?;
    write(output_directory()?.join(OUTPUT), constants)?;
    Ok(())
}

#[derive(Debug)]
pub enum BuildScriptError {
    Definition(DefinitionError),
    JarNotSet(JarRole),
    Script(lavashell_build_script::BuildScriptError),
    Generate(GenerateError),
}

impl From<lavashell_build_script::BuildScriptError> for BuildScriptError {
    fn from(error: lavashell_build_script::BuildScriptError) -> Self {
        Self::Script(error)
    }
}

impl Display for BuildScriptError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Definition(_) => formatter.write_str("cannot read the AOSP constants definition"),
            Self::JarNotSet(role) => write!(
                formatter,
                "{} is not set. Build inside `nix develop .#aosp`, or set it to {}.",
                variable(*role),
                description(*role)
            ),
            Self::Script(_) => formatter.write_str("cannot write the AOSP constants into OUT_DIR"),
            Self::Generate(_) => formatter.write_str("cannot generate the AOSP constants"),
        }
    }
}

impl StdError for BuildScriptError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::JarNotSet(_) => None,
            Self::Definition(error) => Some(error),
            Self::Script(error) => Some(error),
            Self::Generate(error) => Some(error),
        }
    }
}
