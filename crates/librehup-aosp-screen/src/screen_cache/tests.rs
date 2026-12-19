// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use lavashell_platform::{CacheEntry, CacheError, CacheStorage, CacheStore};

use crate::screen_name::ScreenName;

use super::{ScreenCacheError, ScreenCacheStore, create_unclaimed_partial, remove_screen_cache};

static SCRATCH_ID: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
enum TestError {
    Io(io::Error),
    Cache(CacheError),
    ScreenCache(ScreenCacheError),
    ThreadPanicked,
}

impl From<io::Error> for TestError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<CacheError> for TestError {
    fn from(error: CacheError) -> Self {
        Self::Cache(error)
    }
}

impl From<ScreenCacheError> for TestError {
    fn from(error: ScreenCacheError) -> Self {
        Self::ScreenCache(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Io(_) => "scratch filesystem operation failed",
            Self::Cache(_) => "cache storage operation failed",
            Self::ScreenCache(_) => "screen cache store operation failed",
            Self::ThreadPanicked => "concurrent cache test thread panicked",
        })
    }
}

impl StdError for TestError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Cache(error) => Some(error),
            Self::ScreenCache(error) => Some(error),
            Self::ThreadPanicked => None,
        }
    }
}

type TestResult = Result<(), TestError>;

struct ScratchDirectory(PathBuf);

impl ScratchDirectory {
    fn create(label: &str) -> Result<Self, TestError> {
        let id = SCRATCH_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "librehup-screen-cache-{label}-{}-{id}",
            std::process::id()
        ));
        if let Err(error) = fs::remove_dir_all(&path)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(TestError::Io(error));
        }
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0)
            && !std::thread::panicking()
            && error.kind() != io::ErrorKind::NotFound
        {
            panic!(
                "cannot remove scratch directory {}: {error}",
                self.0.display()
            );
        }
    }
}

fn entry_names(directory: &Path) -> Result<Vec<String>, io::Error> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

#[test]
fn pipeline_cache_is_isolated_per_screen() -> TestResult {
    let scratch = ScratchDirectory::create("pipeline-cache-isolation")?;
    let device = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("device"));
    let vehicle = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("vehicle"));

    device.write(CacheEntry::PipelineCache, b"device-pipeline")?;
    vehicle.write(CacheEntry::PipelineCache, b"vehicle-pipeline")?;

    assert_eq!(
        device.read(CacheEntry::PipelineCache)?,
        Some(b"device-pipeline".to_vec())
    );
    assert_eq!(
        vehicle.read(CacheEntry::PipelineCache)?,
        Some(b"vehicle-pipeline".to_vec())
    );
    assert!(
        scratch
            .path()
            .join("screens/device/pipeline-cache")
            .is_file()
    );
    assert!(
        scratch
            .path()
            .join("screens/vehicle/pipeline-cache")
            .is_file()
    );
    assert_eq!(
        entry_names(&scratch.path().join("screens/device"))?,
        vec!["pipeline-cache".to_owned()]
    );
    assert_eq!(
        entry_names(&scratch.path().join("screens/vehicle"))?,
        vec!["pipeline-cache".to_owned()]
    );
    Ok(())
}

#[test]
fn drawn_pipelines_are_isolated_per_screen() -> TestResult {
    let scratch = ScratchDirectory::create("drawn-pipelines-isolation")?;
    let device = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("device"));
    let vehicle = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("vehicle"));

    device.write(CacheEntry::DrawnPipelines, b"device-drawn")?;
    vehicle.write(CacheEntry::DrawnPipelines, b"vehicle-drawn")?;

    assert_eq!(
        device.read(CacheEntry::DrawnPipelines)?,
        Some(b"device-drawn".to_vec())
    );
    assert_eq!(
        vehicle.read(CacheEntry::DrawnPipelines)?,
        Some(b"vehicle-drawn".to_vec())
    );
    assert!(
        scratch
            .path()
            .join("screens/device/drawn-pipelines")
            .is_file()
    );
    assert!(
        scratch
            .path()
            .join("screens/vehicle/drawn-pipelines")
            .is_file()
    );
    assert_eq!(
        entry_names(&scratch.path().join("screens/device"))?,
        vec!["drawn-pipelines".to_owned()]
    );
    assert_eq!(
        entry_names(&scratch.path().join("screens/vehicle"))?,
        vec!["drawn-pipelines".to_owned()]
    );
    Ok(())
}

#[test]
fn shader_calibration_is_shared_directly_across_screens() -> TestResult {
    let scratch = ScratchDirectory::create("shared-shader-calibration")?;
    let device = CacheStorage::new(ScreenCacheStore::new(
        scratch.path().to_path_buf(),
        ScreenName::new("device"),
    ));
    let vehicle = CacheStorage::new(ScreenCacheStore::new(
        scratch.path().to_path_buf(),
        ScreenName::new("vehicle"),
    ));

    let device_calibration = device.slot(CacheEntry::ShaderCalibration);
    let vehicle_calibration = vehicle.slot(CacheEntry::ShaderCalibration);

    device_calibration.replace(b"device-calibration")?;
    assert_eq!(
        vehicle_calibration.read()?,
        Some(b"device-calibration".to_vec())
    );

    vehicle_calibration.replace(b"vehicle-calibration")?;
    assert_eq!(
        device_calibration.read()?,
        Some(b"vehicle-calibration".to_vec())
    );
    assert!(scratch.path().join("shared/shader-calibration").is_file());
    assert_eq!(
        entry_names(&scratch.path().join("shared"))?,
        vec!["shader-calibration".to_owned()]
    );
    Ok(())
}

#[test]
fn screen_named_like_shared_entry_stays_disjoint_from_shared_cache() -> TestResult {
    let scratch = ScratchDirectory::create("disjoint-namespaces")?;
    let store = ScreenCacheStore::new(
        scratch.path().to_path_buf(),
        ScreenName::new("shader-calibration"),
    );

    store.write(CacheEntry::PipelineCache, b"screen-pipeline")?;
    store.write(CacheEntry::ShaderCalibration, b"shared-calibration")?;

    assert_eq!(
        store.read(CacheEntry::PipelineCache)?,
        Some(b"screen-pipeline".to_vec())
    );
    assert_eq!(
        store.read(CacheEntry::ShaderCalibration)?,
        Some(b"shared-calibration".to_vec())
    );
    assert!(
        scratch
            .path()
            .join("screens/shader-calibration/pipeline-cache")
            .is_file()
    );
    assert!(scratch.path().join("shared/shader-calibration").is_file());
    Ok(())
}

#[test]
fn reading_missing_entries_returns_none_without_creating_directories() -> TestResult {
    let scratch = ScratchDirectory::create("missing-entries")?;
    let missing_root = scratch.path().join("absent-cache");
    let store = ScreenCacheStore::new(missing_root.clone(), ScreenName::new("vehicle"));

    assert_eq!(store.read(CacheEntry::PipelineCache)?, None);
    assert_eq!(store.read(CacheEntry::DrawnPipelines)?, None);
    assert_eq!(store.read(CacheEntry::ShaderCalibration)?, None);
    assert!(!missing_root.exists());
    Ok(())
}

#[test]
fn overwriting_entries_replaces_content_without_leaving_temporary_files() -> TestResult {
    let scratch = ScratchDirectory::create("atomic-overwrite")?;
    let store = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("device"));

    store.write(CacheEntry::PipelineCache, b"first-pipeline-payload")?;
    store.write(CacheEntry::PipelineCache, b"second")?;
    assert_eq!(
        store.read(CacheEntry::PipelineCache)?,
        Some(b"second".to_vec())
    );

    store.write(CacheEntry::ShaderCalibration, b"first-calibration-payload")?;
    store.write(CacheEntry::ShaderCalibration, b"updated")?;
    assert_eq!(
        store.read(CacheEntry::ShaderCalibration)?,
        Some(b"updated".to_vec())
    );

    assert_eq!(
        entry_names(&scratch.path().join("screens/device"))?,
        vec!["pipeline-cache".to_owned()]
    );
    assert_eq!(
        entry_names(&scratch.path().join("shared"))?,
        vec!["shader-calibration".to_owned()]
    );
    assert_eq!(
        entry_names(scratch.path())?,
        vec!["screens".to_owned(), "shared".to_owned()]
    );
    Ok(())
}

#[test]
fn preexisting_colliding_partial_file_is_skipped_cleanly() -> TestResult {
    let scratch = ScratchDirectory::create("colliding-partial")?;
    let colliding = scratch.path().join("shader-calibration.100.0.partial");
    let free = scratch.path().join("shader-calibration.100.1.partial");
    fs::write(&colliding, b"already-taken")?;

    let partial = create_unclaimed_partial([colliding.clone(), free.clone()].into_iter())?;
    let Some(partial) = partial else {
        panic!("expected create_unclaimed_partial to claim the second candidate");
    };

    assert_eq!(partial.path, free);
    assert_eq!(fs::read(&colliding)?, b"already-taken");
    Ok(())
}

#[test]
fn stale_partial_files_from_other_pids_are_swept_while_current_pid_partial_stays() -> TestResult {
    let scratch = ScratchDirectory::create("sweep-stale-partials")?;
    let shared_dir = scratch.path().join("shared");
    fs::create_dir_all(&shared_dir)?;

    let current_pid = std::process::id();
    let other_pid = if current_pid == 1 { 2 } else { current_pid - 1 };
    let stale_one = shared_dir.join(format!("shader-calibration.{other_pid}.0.partial"));
    let stale_two = shared_dir.join(format!("shader-calibration.{other_pid}.42.partial"));
    let live_partial = shared_dir.join(format!("shader-calibration.{current_pid}.999999.partial"));
    let unrelated = shared_dir.join("unrelated.txt");

    fs::write(&stale_one, b"stale-one")?;
    fs::write(&stale_two, b"stale-two")?;
    fs::write(&live_partial, b"in-flight")?;
    fs::write(&unrelated, b"keep-me")?;

    let store = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("vehicle"));
    store.write(CacheEntry::ShaderCalibration, b"fresh-calibration")?;

    assert!(!stale_one.exists());
    assert!(!stale_two.exists());
    assert_eq!(fs::read(&live_partial)?, b"in-flight");
    assert_eq!(fs::read(&unrelated)?, b"keep-me");
    assert_eq!(
        store.read(CacheEntry::ShaderCalibration)?,
        Some(b"fresh-calibration".to_vec())
    );
    Ok(())
}

#[test]
fn concurrent_writes_and_reads_of_shared_shader_calibration_never_tear() -> TestResult {
    let scratch = ScratchDirectory::create("concurrent-shared-calibration")?;
    let device_payload = b"device-shader-calibration-payload-0123456789abcdef".to_vec();
    let vehicle_payload = b"vehicle-shader-calibration-payload-fedcba9876543210".to_vec();

    let device = CacheStorage::new(ScreenCacheStore::new(
        scratch.path().to_path_buf(),
        ScreenName::new("device"),
    ));
    let vehicle = CacheStorage::new(ScreenCacheStore::new(
        scratch.path().to_path_buf(),
        ScreenName::new("vehicle"),
    ));

    thread::scope(|scope| -> TestResult {
        let device_writer = {
            let slot = device.slot(CacheEntry::ShaderCalibration);
            let payload = device_payload.clone();
            scope.spawn(move || -> TestResult {
                for _ in 0..25 {
                    slot.replace(&payload)?;
                }
                Ok(())
            })
        };
        let vehicle_writer = {
            let slot = vehicle.slot(CacheEntry::ShaderCalibration);
            let payload = vehicle_payload.clone();
            scope.spawn(move || -> TestResult {
                for _ in 0..25 {
                    slot.replace(&payload)?;
                }
                Ok(())
            })
        };
        let device_reader = {
            let slot = device.slot(CacheEntry::ShaderCalibration);
            let expected_a = device_payload.clone();
            let expected_b = vehicle_payload.clone();
            scope.spawn(move || -> TestResult {
                for _ in 0..50 {
                    if let Some(bytes) = slot.read()? {
                        assert!(bytes == expected_a || bytes == expected_b);
                    }
                }
                Ok(())
            })
        };
        let vehicle_reader = {
            let slot = vehicle.slot(CacheEntry::ShaderCalibration);
            let expected_a = device_payload.clone();
            let expected_b = vehicle_payload.clone();
            scope.spawn(move || -> TestResult {
                for _ in 0..50 {
                    if let Some(bytes) = slot.read()? {
                        assert!(bytes == expected_a || bytes == expected_b);
                    }
                }
                Ok(())
            })
        };

        for handle in [device_writer, vehicle_writer, device_reader, vehicle_reader] {
            match handle.join() {
                Ok(result) => result?,
                Err(_) => return Err(TestError::ThreadPanicked),
            }
        }
        Ok(())
    })?;

    let final_bytes = device.slot(CacheEntry::ShaderCalibration).read()?;
    assert!(
        final_bytes.as_ref() == Some(&device_payload)
            || final_bytes.as_ref() == Some(&vehicle_payload)
    );
    assert_eq!(
        entry_names(&scratch.path().join("shared"))?,
        vec!["shader-calibration".to_owned()]
    );
    Ok(())
}

#[test]
fn write_error_when_target_is_a_directory_returns_error_and_cleans_temporary_file() -> TestResult {
    let scratch = ScratchDirectory::create("write-target-is-dir")?;
    let target_dir = scratch.path().join("shared/shader-calibration");
    fs::create_dir_all(&target_dir)?;

    let store = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("vehicle"));
    let result = store.write(CacheEntry::ShaderCalibration, b"calibration-data");

    assert!(matches!(
        result,
        Err(ScreenCacheError::Write { cleanup: None, .. })
    ));
    assert!(target_dir.is_dir());
    assert_eq!(
        entry_names(&scratch.path().join("shared"))?,
        vec!["shader-calibration".to_owned()]
    );
    Ok(())
}

#[test]
fn read_error_when_target_is_a_directory_returns_read_error() -> TestResult {
    let scratch = ScratchDirectory::create("read-target-is-dir")?;
    let target_dir = scratch.path().join("screens/vehicle/pipeline-cache");
    fs::create_dir_all(&target_dir)?;

    let store = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("vehicle"));
    let result = store.read(CacheEntry::PipelineCache);

    assert!(matches!(result, Err(ScreenCacheError::Read { .. })));
    Ok(())
}

#[test]
fn create_directory_error_when_parent_is_a_file_returns_error() -> TestResult {
    let scratch = ScratchDirectory::create("parent-is-file")?;
    fs::create_dir_all(scratch.path().join("screens"))?;
    fs::write(scratch.path().join("screens/vehicle"), b"blocking-file")?;

    let store = ScreenCacheStore::new(scratch.path().to_path_buf(), ScreenName::new("vehicle"));
    let result = store.write(CacheEntry::PipelineCache, b"pipeline-data");

    assert!(matches!(
        result,
        Err(ScreenCacheError::CreateDirectory { .. })
    ));
    assert_eq!(
        entry_names(&scratch.path().join("screens"))?,
        vec!["vehicle".to_owned()]
    );
    Ok(())
}

#[test]
fn removing_a_stale_screen_cache_leaves_other_screens_and_shared_cache_untouched() -> TestResult {
    let scratch = ScratchDirectory::create("remove-stale-screen-cache")?;
    let legacy = ScreenCacheStore::new(
        scratch.path().to_path_buf(),
        ScreenName::new("phone-screen"),
    );
    let current = ScreenCacheStore::new(
        scratch.path().to_path_buf(),
        ScreenName::new("device-screen"),
    );

    legacy.write(CacheEntry::PipelineCache, b"legacy-pipeline")?;
    legacy.write(CacheEntry::DrawnPipelines, b"legacy-drawn")?;
    current.write(CacheEntry::PipelineCache, b"current-pipeline")?;
    current.write(CacheEntry::ShaderCalibration, b"shared-calibration")?;

    remove_screen_cache(scratch.path(), ScreenName::new("phone-screen"))?;

    assert!(!scratch.path().join("screens/phone-screen").exists());
    assert_eq!(
        current.read(CacheEntry::PipelineCache)?,
        Some(b"current-pipeline".to_vec())
    );
    assert_eq!(
        current.read(CacheEntry::ShaderCalibration)?,
        Some(b"shared-calibration".to_vec())
    );
    assert!(scratch.path().join("shared/shader-calibration").is_file());
    Ok(())
}

#[test]
fn removing_an_absent_screen_cache_succeeds() -> TestResult {
    let scratch = ScratchDirectory::create("remove-absent-screen-cache")?;

    remove_screen_cache(scratch.path(), ScreenName::new("phone-screen"))?;

    assert!(!scratch.path().join("screens/phone-screen").exists());
    Ok(())
}

#[test]
fn removing_a_screen_cache_when_parent_is_a_file_returns_error() -> TestResult {
    let scratch = ScratchDirectory::create("remove-screen-cache-parent-is-file")?;
    let blocking = scratch.path().join("screens");
    fs::write(&blocking, b"blocking-file")?;

    let result = remove_screen_cache(scratch.path(), ScreenName::new("phone-screen"));

    assert!(matches!(
        result,
        Err(error) if error.kind() == io::ErrorKind::NotADirectory
    ));
    assert_eq!(fs::read(&blocking)?, b"blocking-file");
    Ok(())
}
