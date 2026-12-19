// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::ffi::CString;
use std::fmt::{Display, Formatter};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use jni::objects::JString;
use jni::{jni_sig, jni_str};
use librehup_aosp_host::{ApplicationError, with_application};

use crate::installation::InstallationStore;
use crate::private_file::PrivateFile;

pub(crate) struct PrivateInstallationStore(PrivateFile);

impl PrivateInstallationStore {
    pub(crate) fn new() -> Result<Self, StorageError> {
        PrivateFile::named("installation-id").map(Self)
    }
}

impl PrivateFile {
    pub(crate) fn named(name: &str) -> Result<Self, StorageError> {
        files_directory().map(|directory| Self::at(directory.join(name)))
    }
}

pub(crate) fn files_directory() -> Result<PathBuf, StorageError> {
    let directory = with_application(|env, context| {
        let directory = env
            .call_method(
                context,
                jni_str!("getFilesDir"),
                jni_sig!("()Ljava/io/File;"),
                &[],
            )?
            .l()?;
        let path = env
            .call_method(
                &directory,
                jni_str!("getAbsolutePath"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        // SAFETY: File.getAbsolutePath returns a String, and into_raw transfers the live
        // local reference without creating a second wrapper for it.
        let path = unsafe { JString::from_raw(env, path.into_raw()) };
        Ok(path.mutf8_chars(env)?.to_str().into_owned())
    })
    .map_err(StorageError::ReadPath)?;
    if directory.is_empty() {
        return Err(StorageError::EmptyPath);
    }
    Ok(PathBuf::from(directory))
}

impl InstallationStore for PrivateInstallationStore {
    fn read(&mut self) -> io::Result<Option<String>> {
        self.0.read()
    }

    fn create(&mut self, id: &str) -> io::Result<()> {
        self.0.write_with(id, rename_without_replacing)
    }
}

fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: Both arguments are NUL-terminated paths that live until the call returns, and
    // AT_FDCWD makes renameat2 resolve them exactly as given.
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE.cast_unsigned(),
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[derive(Debug)]
pub enum StorageError {
    ReadPath(ApplicationError<jni::errors::Error>),
    EmptyPath,
}

impl Display for StorageError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadPath(_) => formatter.write_str("cannot locate private storage"),
            Self::EmptyPath => formatter.write_str("private storage has an empty path"),
        }
    }
}

impl StdError for StorageError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::ReadPath(error) => Some(error),
            Self::EmptyPath => None,
        }
    }
}
