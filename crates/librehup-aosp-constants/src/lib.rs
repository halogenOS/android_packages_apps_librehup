// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod byte_reader;
mod class_file;
mod definition;
mod jar;
mod rust_constant;

use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::path::{Path, PathBuf};

use class_file::ClassFile;
pub use class_file::{ClassFileError, FieldError, JavaType};
use definition::Constant;
pub use definition::{Definition, DefinitionError, JarRole, UnknownJarRole};
use jar::Jar;
pub use jar::JarError;
use rust_constant::{Literal, RustConstant};
pub use rust_constant::{RustType, UnknownRustType, ValueError};

/// # Errors
/// Returns the step that failed, with the jar, class and field it failed on.
pub fn generate(
    definition: &Definition,
    jars: &[(JarRole, PathBuf)],
) -> Result<String, GenerateError> {
    let declared = definition.classpath();
    let classpath = declared
        .iter()
        .map(|role| {
            jars.iter()
                .find(|(given, _)| given == role)
                .map(|(_, jar)| jar.as_path())
        })
        .collect::<Option<Vec<_>>>()
        .filter(|_| jars.len() == declared.len())
        .ok_or_else(|| GenerateError::JarRoles {
            declared: declared.to_vec(),
            given: jars.iter().map(|(role, _)| *role).collect(),
        })?;
    let mut jars = classpath
        .into_iter()
        .map(|jar| {
            Jar::open(jar)
                .map(|opened| (jar, opened))
                .map_err(|source| GenerateError::OpenJar {
                    jar: jar.to_owned(),
                    source,
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    definition
        .constants_by_class()
        .into_iter()
        .map(|(class, constants)| write_class_constants(&mut jars, class, &constants))
        .collect()
}

fn write_class_constants(
    jars: &mut [(&Path, Jar)],
    class: &str,
    constants: &[(&str, &Constant)],
) -> Result<String, GenerateError> {
    let (jar, bytes) = read_class(jars, class)?;
    let class_file = ClassFile::parse(&bytes).map_err(|source| GenerateError::ParseClass {
        jar: jar.to_owned(),
        class: class.to_owned(),
        source,
    })?;
    constants
        .iter()
        .map(|&(name, constant)| {
            let failed = |cause| GenerateError::Constant {
                location: ConstantLocation {
                    jar: jar.to_owned(),
                    class: class.to_owned(),
                    field: constant.field.clone(),
                },
                cause,
            };
            let value = class_file
                .constant(&constant.field, constant.rust_type.java_type())
                .map_err(|error| failed(ConstantError::Field(error)))?;
            let value = Literal::new(value, constant.rust_type)
                .map_err(|error| failed(ConstantError::Value(error)))?;
            Ok(RustConstant {
                name,
                rust_type: constant.rust_type,
                value,
            }
            .to_string())
        })
        .collect()
}

fn read_class<'a>(
    jars: &mut [(&'a Path, Jar)],
    class: &str,
) -> Result<(&'a Path, Vec<u8>), GenerateError> {
    let entry = format!("{}.class", class.replace('.', "/"));
    for (path, jar) in jars.iter_mut() {
        let bytes = jar
            .read(&entry)
            .map_err(|source| GenerateError::ReadClass {
                jar: path.to_path_buf(),
                class: class.to_owned(),
                source,
            })?;
        if let Some(bytes) = bytes {
            return Ok((path, bytes));
        }
    }
    Err(GenerateError::ClassNotFound {
        class: class.to_owned(),
        classpath: jars.iter().map(|(path, _)| path.to_path_buf()).collect(),
    })
}

#[derive(Debug)]
pub struct ConstantLocation {
    pub jar: PathBuf,
    pub class: String,
    pub field: String,
}

#[derive(Debug)]
pub enum ConstantError {
    Field(FieldError),
    Value(ValueError),
}

#[derive(Debug)]
pub enum GenerateError {
    JarRoles {
        declared: Vec<JarRole>,
        given: Vec<JarRole>,
    },
    OpenJar {
        jar: PathBuf,
        source: JarError,
    },
    ClassNotFound {
        class: String,
        classpath: Vec<PathBuf>,
    },
    ReadClass {
        jar: PathBuf,
        class: String,
        source: JarError,
    },
    ParseClass {
        jar: PathBuf,
        class: String,
        source: ClassFileError,
    },
    Constant {
        location: ConstantLocation,
        cause: ConstantError,
    },
}

impl Display for GenerateError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::JarRoles { declared, given } => {
                formatter.write_str("the definition reads the jars")?;
                write_roles(formatter, declared)?;
                formatter.write_str(", and the jars given are")?;
                write_roles(formatter, given)?;
                formatter.write_str("; give one jar for each role of the definition")
            }
            Self::OpenJar { jar, .. } => write!(formatter, "cannot open the jar {}", jar.display()),
            Self::ClassNotFound { class, classpath } => {
                write!(formatter, "no jar holds the class {class}; the jars are")?;
                for jar in classpath {
                    write!(formatter, " {}", jar.display())?;
                }
                formatter.write_str(
                    ". Correct the class in the definition, or add the jar that holds it",
                )
            }
            Self::ReadClass { jar, class, .. } => write!(
                formatter,
                "cannot read the class {class} from the jar {}",
                jar.display()
            ),
            Self::ParseClass { jar, class, .. } => write!(
                formatter,
                "cannot parse the class {class} of the jar {}",
                jar.display()
            ),
            Self::Constant { location, .. } => write!(
                formatter,
                "cannot take the constant {} of the class {} in the jar {}",
                location.field,
                location.class,
                location.jar.display()
            ),
        }
    }
}

fn write_roles(formatter: &mut Formatter<'_>, roles: &[JarRole]) -> fmt::Result {
    roles
        .iter()
        .try_for_each(|role| write!(formatter, " {}", role.name_in_definition()))
}

impl StdError for GenerateError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::JarRoles { .. } | Self::ClassNotFound { .. } => None,
            Self::OpenJar { source, .. } | Self::ReadClass { source, .. } => Some(source),
            Self::ParseClass { source, .. } => Some(source),
            Self::Constant {
                cause: ConstantError::Field(error),
                ..
            } => Some(error),
            Self::Constant {
                cause: ConstantError::Value(error),
                ..
            } => Some(error),
        }
    }
}
