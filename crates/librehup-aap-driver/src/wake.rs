// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WaitOutcome {
    Notified,
    TimedOut,
}

#[derive(Clone, Default)]
pub(crate) struct WaitWake {
    state: Arc<(Mutex<u64>, Condvar)>,
}

impl WaitWake {
    pub(crate) fn snapshot(&self) -> u64 {
        *self.state.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn notify(&self) {
        let mut sequence = self.state.0.lock().unwrap_or_else(PoisonError::into_inner);
        *sequence = sequence.wrapping_add(1);
        drop(sequence);
        self.state.1.notify_all();
    }

    pub(crate) fn wait_since(&self, observed: u64, timeout: Option<Duration>) -> WaitOutcome {
        let guard = self.state.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(limit) = timeout {
            let (guard, result) = self
                .state
                .1
                .wait_timeout_while(guard, limit, |sequence| *sequence == observed)
                .unwrap_or_else(PoisonError::into_inner);
            if *guard == observed && result.timed_out() {
                WaitOutcome::TimedOut
            } else {
                WaitOutcome::Notified
            }
        } else {
            drop(
                self.state
                    .1
                    .wait_while(guard, |sequence| *sequence == observed)
                    .unwrap_or_else(PoisonError::into_inner),
            );
            WaitOutcome::Notified
        }
    }
}
