// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use lavashell_platform::{CacheEntry, CacheStore};

use crate::screen_name::ScreenName;

static PARTIAL_FILES_NAMED: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub(crate) struct ScreenCacheStore {
    application_cache: PathBuf,
    screen: ScreenName,
}

impl ScreenCacheStore {
    #[must_use]
    pub(crate) const fn new(application_cache: PathBuf, screen: ScreenName) -> Self {
        Self {
            application_cache,
            screen,
        }
    }

    fn directory_for(&self, entry: CacheEntry) -> PathBuf {
        match entry {
            CacheEntry::PipelineCache | CacheEntry::DrawnPipelines => self
                .application_cache
                .join("screens")
                .join(self.screen.as_str()),
            CacheEntry::ShaderCalibration => self.application_cache.join("shared"),
        }
    }

    fn path_for(&self, entry: CacheEntry) -> PathBuf {
        self.directory_for(entry).join(entry.name())
    }
}

pub(crate) fn remove_screen_cache(application_cache: &Path, screen: ScreenName) -> io::Result<()> {
    let directory = application_cache.join("screens").join(screen.as_str());
    match fs::remove_dir_all(directory) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

impl CacheStore for ScreenCacheStore {
    type Error = ScreenCacheError;

    fn read(&self, entry: CacheEntry) -> Result<Option<Vec<u8>>, Self::Error> {
        let path = self.path_for(entry);
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(ScreenCacheError::Read { path, source }),
        }
    }

    fn write(&self, entry: CacheEntry, bytes: &[u8]) -> Result<(), Self::Error> {
        let directory = self.directory_for(entry);
        let path = directory.join(entry.name());
        fs::create_dir_all(&directory).map_err(|source| ScreenCacheError::CreateDirectory {
            directory: directory.clone(),
            source,
        })?;
        sweep_stale_partials(&directory, entry).map_err(|source| {
            ScreenCacheError::SweepPartials {
                directory: directory.clone(),
                source,
            }
        })?;
        let partial = create_unclaimed_partial(partial_names(&directory, entry))
            .map_err(|source| ScreenCacheError::Write {
                path: path.clone(),
                source,
                cleanup: None,
            })?
            .ok_or_else(|| ScreenCacheError::PartialNamesExhausted {
                directory: directory.clone(),
            })?;
        if let Err(source) =
            write_and_replace(partial.file, &directory, &partial.path, &path, bytes)
        {
            let cleanup = fs::remove_file(&partial.path)
                .err()
                .filter(|error| error.kind() != io::ErrorKind::NotFound);
            return Err(ScreenCacheError::Write {
                path,
                source,
                cleanup,
            });
        }
        Ok(())
    }
}

struct PartialFile {
    path: PathBuf,
    file: File,
}

fn next_partial_number() -> Option<u64> {
    let mut current = PARTIAL_FILES_NAMED.load(Ordering::Relaxed);
    loop {
        let next = current.checked_add(1)?;
        match PARTIAL_FILES_NAMED.compare_exchange_weak(
            current,
            next,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(previous) => return Some(previous),
            Err(observed) => current = observed,
        }
    }
}

fn partial_names(directory: &Path, entry: CacheEntry) -> impl Iterator<Item = PathBuf> + '_ {
    let process = std::process::id();
    let name = entry.name();
    iter::from_fn(next_partial_number)
        .map(move |number| directory.join(format!("{name}.{process}.{number}.partial")))
}

fn is_stale_partial(file_name: &str, entry_name: &str, current_pid: u32) -> bool {
    let Some(rest) = file_name
        .strip_prefix(entry_name)
        .and_then(|rest| rest.strip_prefix('.'))
        .and_then(|rest| rest.strip_suffix(".partial"))
    else {
        return false;
    };
    let Some((pid, number)) = rest.split_once('.') else {
        return false;
    };
    let Ok(pid) = pid.parse::<u32>() else {
        return false;
    };
    pid != current_pid && number.parse::<u64>().is_ok()
}

fn sweep_stale_partials(directory: &Path, entry: CacheEntry) -> io::Result<()> {
    let current_pid = std::process::id();
    let entry_name = entry.name();
    for item in fs::read_dir(directory)? {
        let item = match item {
            Ok(item) => item,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let file_name = item.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !is_stale_partial(name, entry_name, current_pid) {
            continue;
        }
        match item.file_type() {
            Ok(file_type) if file_type.is_file() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        }
        match fs::remove_file(item.path()) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn create_unclaimed_partial(
    names: impl Iterator<Item = PathBuf>,
) -> io::Result<Option<PartialFile>> {
    for path in names {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok(Some(PartialFile { path, file })),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

fn write_and_replace(
    mut file: File,
    directory: &Path,
    partial: &Path,
    target: &Path,
    bytes: &[u8],
) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(partial, target)?;
    File::open(directory)?.sync_all()
}

#[derive(Debug)]
pub(crate) enum ScreenCacheError {
    Read {
        path: PathBuf,
        source: io::Error,
    },
    CreateDirectory {
        directory: PathBuf,
        source: io::Error,
    },
    SweepPartials {
        directory: PathBuf,
        source: io::Error,
    },
    PartialNamesExhausted {
        directory: PathBuf,
    },
    Write {
        path: PathBuf,
        source: io::Error,
        cleanup: Option<io::Error>,
    },
}

impl Display for ScreenCacheError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, .. } => {
                write!(formatter, "cannot read cache entry at {}", path.display())
            }
            Self::CreateDirectory { directory, .. } => write!(
                formatter,
                "cannot create cache directory at {}",
                directory.display()
            ),
            Self::SweepPartials { directory, .. } => write!(
                formatter,
                "cannot sweep stale partial cache files in {}",
                directory.display()
            ),
            Self::PartialNamesExhausted { directory } => write!(
                formatter,
                "exhausted temporary cache file names in {}",
                directory.display()
            ),
            Self::Write {
                path,
                cleanup: Some(cleanup),
                ..
            } => write!(
                formatter,
                "cannot write cache entry at {} (and removing the partial file failed: {cleanup})",
                path.display()
            ),
            Self::Write {
                path,
                cleanup: None,
                ..
            } => write!(formatter, "cannot write cache entry at {}", path.display()),
        }
    }
}

impl StdError for ScreenCacheError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read { source, .. }
            | Self::CreateDirectory { source, .. }
            | Self::SweepPartials { source, .. }
            | Self::Write { source, .. } => Some(source),
            Self::PartialNamesExhausted { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
