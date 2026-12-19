// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use jni::objects::JThrowable;
use jni::refs::Global;
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::{Env, JValue, JValueOwned, jni_sig, jni_str};
use librehup_aosp_host::catch_java_exception;

use super::call_bridge;
use crate::certificate_update::TransferFailure;

const UNREACHABLE: &str = "org.halogenos.librehup.RepositoryUnreachableException";
const HTTP_STATUS: &str = "org.halogenos.librehup.RepositoryStatusException";
const TOO_LARGE: &str = "org.halogenos.librehup.ResponseTooLargeException";
const DOWNLOAD_FILE: &str = "org.halogenos.librehup.DownloadFileException";

pub(super) fn call_repository<'local>(
    env: &mut Env<'local>,
    method: &JNIStr,
    signature: &MethodSignature<'_, '_>,
    arguments: &[JValue<'_>],
) -> Result<JValueOwned<'local>, RepositoryCallError> {
    let thrown = match call_bridge(env, method, signature, arguments) {
        Ok(value) => return Ok(value),
        Err(thrown) => thrown,
    };
    let failure = match &thrown {
        jni::errors::Error::CaughtJavaException {
            exception, name, ..
        } => match name.as_str() {
            UNREACHABLE => Some(TransferFailure::Unreachable),
            HTTP_STATUS => Some(TransferFailure::HttpStatus(read_status(env, exception)?)),
            TOO_LARGE => Some(TransferFailure::Oversized),
            DOWNLOAD_FILE => Some(TransferFailure::LocalFile),
            _ => None,
        },
        _ => None,
    };
    Err(match failure {
        Some(failure) => RepositoryCallError::Failed { failure, thrown },
        None => RepositoryCallError::Jni(thrown),
    })
}

fn read_status(
    env: &mut Env<'_>,
    exception: &Global<JThrowable<'static>>,
) -> Result<u16, RepositoryCallError> {
    let status = env
        .call_method(&**exception, jni_str!("getStatus"), jni_sig!("()I"), &[])
        .map_err(|error| catch_java_exception(env, error))?
        .i()?;
    u16::try_from(status).map_err(RepositoryCallError::Status)
}

#[derive(Debug)]
pub(crate) enum RepositoryCallError {
    Jni(jni::errors::Error),
    Failed {
        failure: TransferFailure,
        thrown: jni::errors::Error,
    },
    Status(TryFromIntError),
}

impl RepositoryCallError {
    pub(crate) const fn transfer_failure(&self) -> Option<TransferFailure> {
        match self {
            Self::Failed { failure, .. } => Some(*failure),
            Self::Jni(_) | Self::Status(_) => None,
        }
    }
}

impl From<jni::errors::Error> for RepositoryCallError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jni(error)
    }
}

impl Display for RepositoryCallError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Jni(_) => formatter.write_str("the request to the app repository failed"),
            Self::Failed { failure, .. } => write!(formatter, "{failure}"),
            Self::Status(_) => {
                formatter.write_str("the app repository answered a status out of the HTTP range")
            }
        }
    }
}

impl StdError for RepositoryCallError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Jni(error) | Self::Failed { thrown: error, .. } => Some(error),
            Self::Status(error) => Some(error),
        }
    }
}
