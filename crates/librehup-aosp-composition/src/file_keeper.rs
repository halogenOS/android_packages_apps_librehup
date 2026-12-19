// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use librehup_aosp_host::worker_result;

use crate::latest::Latest;

#[cfg(test)]
pub(crate) mod tests;

pub(crate) trait Saver: Send + 'static {
    type Value: Clone + Send + 'static;
    type Failure: Send + 'static;

    fn save(&mut self, value: &Self::Value) -> Result<(), Self::Failure>;

    fn stopped() -> Self::Failure;
}

pub(crate) struct FileKeeper<S: Saver> {
    kept: Kept<S::Value>,
    saving: Option<JoinHandle<()>>,
    report: Box<dyn Fn(S::Failure) + Send>,
}

pub(crate) struct Kept<T>(Arc<Shared<T>>);

struct Shared<T> {
    current: Mutex<T>,
    unsaved: Latest<T>,
}

impl<S: Saver> FileKeeper<S> {
    pub(crate) fn start(
        name: &str,
        value: S::Value,
        mut saver: S,
        report: impl Fn(S::Failure) + Clone + Send + 'static,
    ) -> io::Result<Self> {
        let kept = Kept(Arc::new(Shared {
            current: Mutex::new(value),
            unsaved: Latest::new(),
        }));
        let (taken, saving_report) = (Arc::clone(&kept.0), report.clone());
        let saving = thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let ran = worker_result(|| {
                    while let Some(value) = taken.unsaved.take_until_drained() {
                        if let Err(failure) = saver.save(&value) {
                            saving_report(failure);
                        }
                    }
                });
                if ran.is_err() {
                    saving_report(S::stopped());
                }
            })?;
        Ok(Self {
            kept,
            saving: Some(saving),
            report: Box::new(report),
        })
    }

    pub(crate) fn kept(&self) -> Kept<S::Value> {
        self.kept.clone()
    }
}

impl<S: Saver> Drop for FileKeeper<S> {
    fn drop(&mut self) {
        self.kept.0.unsaved.close();
        if let Some(saving) = self.saving.take()
            && saving.join().is_err()
        {
            (self.report)(S::stopped());
        }
    }
}

impl<T> Clone for Kept<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Clone> Kept<T> {
    pub(crate) fn current(&self) -> T {
        self.0.current().clone()
    }

    pub(crate) fn keep(&self, value: &T) {
        self.0.current().clone_from(value);
        self.0.unsaved.post(value.clone());
    }

    pub(crate) fn revert(&self, value: &T) {
        self.0.current().clone_from(value);
    }
}

impl<T> Shared<T> {
    fn current(&self) -> MutexGuard<'_, T> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
