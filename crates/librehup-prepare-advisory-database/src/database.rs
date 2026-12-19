// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use twox_hash::XxHash64;
use url::Url;

const CARGO_DENY_URL_SEED: u64 = 0xca80_de71;

pub fn checkout_directory(root: &Path, url: &str) -> Result<PathBuf, PrepareError> {
    let parsed = Url::parse(&url.to_lowercase()).map_err(|error| PrepareError::Url {
        url: url.to_owned(),
        error,
    })?;
    let name = parsed
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or("empty_");
    let hash = XxHash64::oneshot(CARGO_DENY_URL_SEED, parsed.as_str().as_bytes());
    Ok(root.join(format!("{name}-{hash:016x}")))
}

pub fn prepare_checkout(source: &Path, checkout: &Path) -> Result<(), PrepareError> {
    copy_tree(source, checkout)?;
    let git = checkout.join(".git");
    fs::create_dir_all(&git)
        .and_then(|()| File::create(git.join("FETCH_HEAD")))
        .map(drop)
        .map_err(|error| PrepareError::MarkFetched {
            checkout: checkout.to_path_buf(),
            error,
        })
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), PrepareError> {
    let failed = |from: &Path, to: &Path| {
        let (from, to) = (from.to_path_buf(), to.to_path_buf());
        move |error| PrepareError::Copy { from, to, error }
    };
    fs::create_dir_all(to).map_err(failed(from, to))?;
    for entry in fs::read_dir(from).map_err(failed(from, to))? {
        let entry = entry.map_err(failed(from, to))?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let path = entry.path();
        let target = to.join(name);
        if entry.file_type().map_err(failed(&path, &target))?.is_dir() {
            copy_tree(&path, &target)?;
        } else {
            copy_contents(&path, &target).map_err(failed(&path, &target))?;
        }
    }
    Ok(())
}

fn copy_contents(from: &Path, to: &Path) -> io::Result<()> {
    io::copy(&mut File::open(from)?, &mut File::create(to)?).map(drop)
}

#[derive(Debug)]
pub enum PrepareError {
    Url {
        url: String,
        error: url::ParseError,
    },
    Copy {
        from: PathBuf,
        to: PathBuf,
        error: io::Error,
    },
    MarkFetched {
        checkout: PathBuf,
        error: io::Error,
    },
}

impl Display for PrepareError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Url { url, .. } => write!(
                formatter,
                "{url} is not a valid URL; pass the advisory database URL cargo-deny uses"
            ),
            Self::Copy { from, to, .. } => write!(
                formatter,
                "cannot copy {} to {}; make the source readable and the advisory root writable",
                from.display(),
                to.display()
            ),
            Self::MarkFetched { checkout, .. } => write!(
                formatter,
                "cannot mark {} as fetched; make the checkout writable",
                checkout.display()
            ),
        }
    }
}

impl StdError for PrepareError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Url { error, .. } => Some(error),
            Self::Copy { error, .. } | Self::MarkFetched { error, .. } => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{checkout_directory, prepare_checkout};

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "prepare-advisory-database-{name}-{}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&path));
        path
    }

    fn write_database(source: &Path) {
        fs::create_dir_all(source.join("crates/example/.git"))
            .unwrap_or_else(|error| panic!("{error}"));
        fs::write(
            source.join("crates/example/RUSTSEC-0000-0000.md"),
            "advisory",
        )
        .unwrap_or_else(|error| panic!("{error}"));
        fs::write(source.join("crates/example/.git/HEAD"), "ref")
            .unwrap_or_else(|error| panic!("{error}"));
    }

    #[test]
    fn the_default_database_lands_where_cargo_deny_looks() {
        let directory =
            checkout_directory(Path::new("root"), "https://github.com/rustsec/advisory-db")
                .unwrap_or_else(|error| panic!("{error}"));

        assert_eq!(directory, Path::new("root/advisory-db-3157b0e258782691"));
    }

    #[test]
    fn urls_differing_only_in_case_share_one_checkout() {
        let lower = checkout_directory(Path::new("root"), "https://github.com/rustsec/advisory-db")
            .unwrap_or_else(|error| panic!("{error}"));
        let upper = checkout_directory(Path::new("root"), "https://github.com/RustSec/Advisory-DB")
            .unwrap_or_else(|error| panic!("{error}"));

        assert_eq!(lower, upper);
    }

    #[test]
    fn the_checkout_holds_the_database_without_its_git_directory_and_is_marked_fetched() {
        let source = scratch("source");
        let checkout = scratch("checkout");
        write_database(&source);

        prepare_checkout(&source, &checkout).unwrap_or_else(|error| panic!("{error}"));

        let advisory = fs::read_to_string(checkout.join("crates/example/RUSTSEC-0000-0000.md"));
        assert_eq!(advisory.ok().as_deref(), Some("advisory"));
        assert!(!checkout.join("crates/example/.git").exists());
        assert!(checkout.join(".git/FETCH_HEAD").is_file());
        drop(fs::remove_dir_all(&source));
        drop(fs::remove_dir_all(&checkout));
    }

    #[test]
    fn a_read_only_database_can_be_prepared_into_the_same_checkout_twice() {
        let source = scratch("read-only-source");
        let checkout = scratch("read-only-checkout");
        write_database(&source);
        let advisory = source.join("crates/example/RUSTSEC-0000-0000.md");
        let mut permissions = fs::metadata(&advisory)
            .unwrap_or_else(|error| panic!("{error}"))
            .permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&advisory, permissions).unwrap_or_else(|error| panic!("{error}"));

        prepare_checkout(&source, &checkout).unwrap_or_else(|error| panic!("{error}"));
        prepare_checkout(&source, &checkout).unwrap_or_else(|error| panic!("{error}"));

        drop(fs::remove_dir_all(&source));
        drop(fs::remove_dir_all(&checkout));
    }
}
