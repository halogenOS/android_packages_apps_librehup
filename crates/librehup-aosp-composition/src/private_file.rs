// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::ffi::OsString;
use std::fmt::{Display, Formatter};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

static WRITES: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
pub(crate) struct PrivateFile {
    path: PathBuf,
}

impl PrivateFile {
    pub(crate) fn at(path: PathBuf) -> Self {
        Self { path }
    }

    pub(crate) fn read(&self) -> io::Result<Option<String>> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn replace(&self, text: &str) -> io::Result<()> {
        self.write_with(text, |from, to| fs::rename(from, to))
    }

    pub(crate) fn remove(&self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            removed => removed,
        }
    }

    pub(crate) fn write_with(
        &self,
        text: &str,
        place: impl FnOnce(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let temporary = self.temporary_path();
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let written = file
            .write_all(text.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        match written.and_then(|()| place(&temporary, &self.path)) {
            Ok(()) => File::open(self.directory())?.sync_all(),
            Err(placing) => Err(match fs::remove_file(&temporary) {
                Ok(()) => placing,
                Err(removing) => io::Error::new(
                    placing.kind(),
                    TemporaryFileLeft {
                        temporary,
                        placing,
                        removing,
                    },
                ),
            }),
        }
    }

    fn temporary_path(&self) -> PathBuf {
        let mut path = OsString::from(&self.path);
        path.push(format!(
            ".tmp.{}.{}",
            process::id(),
            WRITES.fetch_add(1, Ordering::Relaxed)
        ));
        PathBuf::from(path)
    }

    fn directory(&self) -> &Path {
        (self.path.parent())
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    }
}

#[derive(Debug)]
struct TemporaryFileLeft {
    temporary: PathBuf,
    placing: io::Error,
    removing: io::Error,
}

impl Display for TemporaryFileLeft {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "cannot write the file, and cannot remove its temporary file {} ({})",
            self.temporary.display(),
            self.removing
        )
    }
}

impl StdError for TemporaryFileLeft {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.placing)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    use super::PrivateFile;

    pub(crate) fn scratch_directory(test: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("aosp-composition-{test}-{}", std::process::id()));
        drop(fs::remove_dir_all(&directory));
        fs::create_dir_all(&directory).unwrap_or_else(|error| panic!("{error}"));
        directory
    }

    pub(crate) fn scratch_file(test: &str) -> PrivateFile {
        PrivateFile::at(scratch_directory(test).join("file"))
    }

    fn written(file: &PrivateFile, text: &str) {
        file.replace(text).unwrap_or_else(|error| panic!("{error}"));
    }

    #[test]
    fn a_missing_file_reads_as_none() {
        let file = scratch_file("missing");

        assert!(matches!(file.read(), Ok(None)));
    }

    #[test]
    fn a_written_text_reads_back_and_replaces_the_text_before_it() {
        let file = scratch_file("written");

        written(&file, "first");
        written(&file, "second");

        assert_eq!(file.read().ok().flatten().as_deref(), Some("second"));
    }

    #[test]
    fn a_removed_file_reads_as_none_and_removing_it_again_succeeds() {
        let file = scratch_file("removed");
        written(&file, "first");

        assert!(file.remove().is_ok());
        assert!(file.remove().is_ok());
        assert!(matches!(file.read(), Ok(None)));
    }

    fn names_in(directory: &Path) -> Vec<OsString> {
        let entries = fs::read_dir(directory).unwrap_or_else(|error| panic!("{error}"));
        let mut names: Vec<OsString> = entries
            .map(|entry| entry.unwrap_or_else(|error| panic!("{error}")).file_name())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_write_that_cannot_be_placed_leaves_the_file_and_no_temporary_file() {
        let directory = scratch_directory("unplaced");
        let file = PrivateFile::at(directory.join("file"));
        written(&file, "first");

        let placed = file.write_with("second", |_, _| Err(io::ErrorKind::AlreadyExists.into()));

        assert!(placed.is_err());
        assert_eq!(file.read().ok().flatten().as_deref(), Some("first"));
        assert_eq!(names_in(&directory), ["file"]);
    }

    #[test]
    fn each_write_uses_a_temporary_file_of_its_own() {
        let file = scratch_file("temporary-per-write");
        let mut temporaries = Vec::new();

        for text in ["first", "second"] {
            let placed = file.write_with(text, |from, to| {
                temporaries.push(from.to_owned());
                fs::rename(from, to)
            });
            assert!(placed.is_ok(), "{placed:?}");
        }

        assert_eq!(temporaries.len(), 2);
        assert_ne!(temporaries[0], temporaries[1]);
        assert_eq!(file.read().ok().flatten().as_deref(), Some("second"));
    }
}
