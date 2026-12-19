// SPDX-License-Identifier: GPL-3.0-only
use std::panic::{AssertUnwindSafe, catch_unwind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkerStopped;

/// # Errors
/// Returns `WorkerStopped` when the worker unwinds.
pub fn worker_result<T>(work: impl FnOnce() -> T) -> Result<T, WorkerStopped> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|_| WorkerStopped)
}

#[cfg(test)]
mod tests {
    use super::{WorkerStopped, worker_result};

    #[test]
    fn worker_unwinding_becomes_a_typed_terminal_outcome() {
        assert_eq!(worker_result(|| 7), Ok(7));
        assert_eq!(
            worker_result(|| panic!("injected worker panic")),
            Err(WorkerStopped)
        );
    }
}
