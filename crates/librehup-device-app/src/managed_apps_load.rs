// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::io;
use std::thread;

#[derive(Default)]
pub struct ManagedAppsLoader {
    in_flight: bool,
}

impl ManagedAppsLoader {
    /// # Errors
    /// Returns an error when the background loader thread cannot be spawned.
    pub fn request<T: Send + 'static>(
        &mut self,
        load: impl FnOnce() -> T + Send + 'static,
        deliver: impl FnOnce(T) + Send + 'static,
    ) -> Result<bool, io::Error> {
        if self.in_flight {
            return Ok(false);
        }
        drop(
            thread::Builder::new()
                .name("device-managed-apps".to_owned())
                .spawn(move || {
                    let loaded = load();
                    deliver(loaded);
                })?,
        );
        self.in_flight = true;
        Ok(true)
    }

    pub const fn finish(&mut self) {
        self.in_flight = false;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    use super::ManagedAppsLoader;

    #[test]
    fn loads_asynchronously_without_blocking_caller_and_deduplicates_concurrent_requests() {
        let mut loader = ManagedAppsLoader::default();
        let runs = Arc::new(AtomicUsize::new(0));
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();

        let started = loader.request(
            {
                let runs = Arc::clone(&runs);
                move || {
                    assert_eq!(runs.fetch_add(1, Ordering::AcqRel), 0);
                    assert!(started_tx.send(()).is_ok());
                    assert!(release_rx.recv().is_ok());
                    vec!["Maps", "Podcasts"]
                }
            },
            move |apps| {
                assert!(done_tx.send(apps).is_ok());
            },
        );
        assert_eq!(started.ok(), Some(true));
        assert!(loader.in_flight);

        assert!(started_rx.recv().is_ok());

        let duplicate = loader.request(
            {
                let runs = Arc::clone(&runs);
                move || {
                    assert_eq!(runs.fetch_add(1, Ordering::AcqRel), usize::MAX);
                    vec!["Duplicate"]
                }
            },
            |_| {},
        );
        assert_eq!(duplicate.ok(), Some(false));
        assert!(done_rx.try_recv().is_err());

        assert!(release_tx.send(()).is_ok());
        assert_eq!(done_rx.recv().ok(), Some(vec!["Maps", "Podcasts"]));
        assert_eq!(runs.load(Ordering::Acquire), 1);

        loader.finish();
        assert!(!loader.in_flight);

        let (second_tx, second_rx) = mpsc::channel();
        let restarted = loader.request(
            {
                let runs = Arc::clone(&runs);
                move || {
                    assert_eq!(runs.fetch_add(1, Ordering::AcqRel), 1);
                    vec!["Calendar"]
                }
            },
            move |apps| {
                assert!(second_tx.send(apps).is_ok());
            },
        );
        assert_eq!(restarted.ok(), Some(true));
        assert_eq!(second_rx.recv().ok(), Some(vec!["Calendar"]));
        assert_eq!(runs.load(Ordering::Acquire), 2);
    }
}
