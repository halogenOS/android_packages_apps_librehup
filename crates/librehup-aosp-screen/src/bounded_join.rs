// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::any::Any;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_ACTIVE_REAPERS: usize = 8;

static REAPERS: ReaperPool = ReaperPool::new(MAX_ACTIVE_REAPERS);

struct ReaperPool {
    active: AtomicUsize,
    limit: usize,
}

impl ReaperPool {
    const fn new(limit: usize) -> Self {
        Self {
            active: AtomicUsize::new(0),
            limit,
        }
    }

    fn reserve(&'static self) -> Result<(ActiveReaperGuard, usize), usize> {
        let mut current = self.active.load(Ordering::Acquire);
        loop {
            if current >= self.limit {
                return Err(current);
            }
            let next = current + 1;
            match self.active.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok((ActiveReaperGuard { pool: self }, next)),
                Err(observed) => current = observed,
            }
        }
    }
}

struct ActiveReaperGuard {
    pool: &'static ReaperPool,
}

impl Drop for ActiveReaperGuard {
    fn drop(&mut self) {
        let previous = self.pool.active.fetch_sub(1, Ordering::AcqRel);
        debug_assert!(previous > 0);
    }
}

type WorkResult<T> = Result<T, Option<String>>;
type CompletionSlot<T> = Arc<(Mutex<Option<WorkResult<T>>>, Condvar)>;
type ReapCallback<T> = Box<dyn FnOnce(WorkResult<T>) + Send>;

enum TlsJoinHandoff<T> {
    Waiting(WorkResult<T>),
    Delivered(WorkResult<T>),
    TimedOut(WorkResult<T>, ReapCallback<T>),
    Done,
}

pub struct BoundedThread<T> {
    handle: JoinHandle<()>,
    completion: CompletionSlot<T>,
}

#[derive(Debug)]
pub enum JoinOutcome<T> {
    Joined(T),
    Panicked(Option<String>),
    ReapedInBackground { active_reapers: usize },
    ReaperLimitReached { active_reapers: usize },
    ReaperStartFailed(io::Error),
}

/// # Errors
/// Returns the OS error if the thread cannot be spawned.
pub fn spawn_bounded<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> io::Result<BoundedThread<T>> {
    let completion: CompletionSlot<T> = Arc::new((Mutex::new(None), Condvar::new()));
    let worker_completion = Arc::clone(&completion);
    let handle = thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(work)).map_err(panic_message);
            let (lock, ready) = &*worker_completion;
            let mut slot = lock.lock().unwrap_or_else(PoisonError::into_inner);
            *slot = Some(result);
            ready.notify_one();
        })?;
    Ok(BoundedThread { handle, completion })
}

impl<T: Send + 'static> BoundedThread<T> {
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.handle.is_finished()
    }

    pub fn join_or_reap(
        self,
        timeout: Duration,
        reaper_name: &str,
        on_reaped: impl FnOnce(WorkResult<T>) + Send + 'static,
    ) -> JoinOutcome<T> {
        self.join_or_reap_in(timeout, reaper_name, &REAPERS, on_reaped)
    }

    fn join_or_reap_in(
        self,
        timeout: Duration,
        reaper_name: &str,
        pool: &'static ReaperPool,
        on_reaped: impl FnOnce(WorkResult<T>) + Send + 'static,
    ) -> JoinOutcome<T> {
        let deadline = Instant::now() + timeout;
        let completed = wait_for_completion(&self.completion, deadline, timeout);
        match completed {
            None => reap_running_thread(self.handle, self.completion, reaper_name, pool, on_reaped),
            Some(result) => join_exiting_thread(
                self.handle,
                result,
                deadline,
                timeout,
                reaper_name,
                pool,
                on_reaped,
            ),
        }
    }
}

fn wait_for_completion<T>(
    completion: &CompletionSlot<T>,
    deadline: Instant,
    timeout: Duration,
) -> Option<WorkResult<T>> {
    let (lock, ready) = &**completion;
    let mut slot = lock.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(result) = slot.take() {
        return Some(result);
    }
    if timeout.is_zero() {
        return None;
    }
    while slot.is_none() {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if remaining.is_zero() {
            break;
        }
        let (next, wait_result) = ready
            .wait_timeout(slot, remaining)
            .unwrap_or_else(PoisonError::into_inner);
        slot = next;
        if wait_result.timed_out() {
            break;
        }
    }
    slot.take()
}

fn reap_running_thread<T: Send + 'static>(
    handle: JoinHandle<()>,
    completion: CompletionSlot<T>,
    reaper_name: &str,
    pool: &'static ReaperPool,
    on_reaped: impl FnOnce(WorkResult<T>) + Send + 'static,
) -> JoinOutcome<T> {
    let (guard, active_reapers) = match pool.reserve() {
        Ok(reserved) => reserved,
        Err(active_reapers) => {
            drop(handle);
            drop(on_reaped);
            return JoinOutcome::ReaperLimitReached { active_reapers };
        }
    };
    let spawned = thread::Builder::new()
        .name(reaper_name.to_owned())
        .spawn(move || {
            let _guard = guard;
            let joined = handle.join();
            let (lock, _) = &*completion;
            let work_result = lock
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .unwrap_or(Err(None));
            on_reaped(merge_tls_join(work_result, joined));
        });
    match spawned {
        Ok(reaper) => {
            drop(reaper);
            JoinOutcome::ReapedInBackground { active_reapers }
        }
        Err(error) => JoinOutcome::ReaperStartFailed(error),
    }
}

fn join_exiting_thread<T: Send + 'static>(
    handle: JoinHandle<()>,
    result: WorkResult<T>,
    deadline: Instant,
    timeout: Duration,
    reaper_name: &str,
    pool: &'static ReaperPool,
    on_reaped: impl FnOnce(WorkResult<T>) + Send + 'static,
) -> JoinOutcome<T> {
    let remaining = deadline
        .checked_duration_since(Instant::now())
        .unwrap_or(Duration::ZERO);
    if timeout.is_zero() || remaining.is_zero() {
        drop(handle);
        drop(on_reaped);
        return result_to_outcome(result);
    }
    let Ok((guard, active_reapers)) = pool.reserve() else {
        drop(handle);
        drop(on_reaped);
        return result_to_outcome(result);
    };
    let state = Arc::new((Mutex::new(TlsJoinHandoff::Waiting(result)), Condvar::new()));
    let joiner_state = Arc::clone(&state);
    let spawned = thread::Builder::new()
        .name(reaper_name.to_owned())
        .spawn(move || {
            let _guard = guard;
            let joined = handle.join();
            let (lock, ready) = &*joiner_state;
            let mut handoff = lock.lock().unwrap_or_else(PoisonError::into_inner);
            match std::mem::replace(&mut *handoff, TlsJoinHandoff::Done) {
                TlsJoinHandoff::Waiting(work_result) => {
                    *handoff = TlsJoinHandoff::Delivered(merge_tls_join(work_result, joined));
                    ready.notify_one();
                }
                TlsJoinHandoff::TimedOut(work_result, callback) => {
                    drop(handoff);
                    callback(merge_tls_join(work_result, joined));
                }
                TlsJoinHandoff::Delivered(_) | TlsJoinHandoff::Done => {}
            }
        });
    let Ok(reaper) = spawned else {
        drop(on_reaped);
        let (lock, _) = &*state;
        let mut handoff = lock.lock().unwrap_or_else(PoisonError::into_inner);
        return match std::mem::replace(&mut *handoff, TlsJoinHandoff::Done) {
            TlsJoinHandoff::Waiting(result)
            | TlsJoinHandoff::Delivered(result)
            | TlsJoinHandoff::TimedOut(result, _) => result_to_outcome(result),
            TlsJoinHandoff::Done => JoinOutcome::Panicked(None),
        };
    };
    drop(reaper);

    let (lock, ready) = &*state;
    let mut handoff = lock.lock().unwrap_or_else(PoisonError::into_inner);
    while matches!(*handoff, TlsJoinHandoff::Waiting(_)) {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if left.is_zero() {
            break;
        }
        let (next, wait_result) = ready
            .wait_timeout(handoff, left)
            .unwrap_or_else(PoisonError::into_inner);
        handoff = next;
        if wait_result.timed_out() {
            break;
        }
    }
    match std::mem::replace(&mut *handoff, TlsJoinHandoff::Done) {
        TlsJoinHandoff::Delivered(result) => {
            drop(handoff);
            drop(on_reaped);
            result_to_outcome(result)
        }
        TlsJoinHandoff::Waiting(result) => {
            *handoff = TlsJoinHandoff::TimedOut(result, Box::new(on_reaped));
            drop(handoff);
            JoinOutcome::ReapedInBackground { active_reapers }
        }
        TlsJoinHandoff::TimedOut(_, _) | TlsJoinHandoff::Done => {
            drop(handoff);
            JoinOutcome::ReapedInBackground { active_reapers }
        }
    }
}

fn merge_tls_join<T>(work_result: WorkResult<T>, joined: thread::Result<()>) -> WorkResult<T> {
    match (work_result, joined) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(message), _) => Err(message),
        (Ok(_), Err(panic)) => Err(panic_message(panic)),
    }
}

fn result_to_outcome<T>(result: WorkResult<T>) -> JoinOutcome<T> {
    match result {
        Ok(value) => JoinOutcome::Joined(value),
        Err(message) => JoinOutcome::Panicked(message),
    }
}

fn panic_message(panic: Box<dyn Any + Send>) -> Option<String> {
    panic
        .downcast::<String>()
        .map(|message| *message)
        .or_else(|panic| {
            panic
                .downcast::<&str>()
                .map(|message| (*message).to_owned())
        })
        .ok()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io;
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{JoinOutcome, ReaperPool, spawn_bounded};

    struct BlockingTlsDrop {
        release: Receiver<()>,
    }

    impl Drop for BlockingTlsDrop {
        fn drop(&mut self) {
            assert_eq!(self.release.recv(), Ok(()));
        }
    }

    thread_local! {
        static BLOCKING_TLS: RefCell<Option<BlockingTlsDrop>> = const { RefCell::new(None) };
    }

    #[test]
    fn prompt_thread_joins_immediately() -> io::Result<()> {
        let started = Instant::now();
        let thread = spawn_bounded("test-prompt", || 42u32)?;
        let outcome = thread.join_or_reap(Duration::from_secs(5), "test-reaper", |_| {});
        match outcome {
            JoinOutcome::Joined(value) => assert_eq!(value, 42),
            JoinOutcome::ReaperStartFailed(error) => return Err(error),
            JoinOutcome::Panicked(_)
            | JoinOutcome::ReapedInBackground { .. }
            | JoinOutcome::ReaperLimitReached { .. } => {
                panic!("expected prompt join, got {outcome:?}");
            }
        }
        assert!(started.elapsed() < Duration::from_secs(1));
        Ok(())
    }

    #[test]
    fn zero_timeout_joins_already_finished_thread() -> io::Result<()> {
        let thread = spawn_bounded("test-zero-timeout", || 17u32)?;
        while !thread.is_finished() {
            thread::yield_now();
        }
        let outcome = thread.join_or_reap(Duration::ZERO, "test-zero-reaper", |_| {});
        assert!(matches!(outcome, JoinOutcome::Joined(17)));
        Ok(())
    }

    #[test]
    fn panicked_thread_reports_panic_message_without_waiting_for_timeout() -> io::Result<()> {
        let started = Instant::now();
        let thread = spawn_bounded("test-panic", || -> u32 {
            std::panic::resume_unwind(Box::new("simulated panic"));
        })?;
        let outcome = thread.join_or_reap(Duration::from_secs(5), "test-reaper", |_| {});
        assert!(matches!(
            outcome,
            JoinOutcome::Panicked(Some(ref message)) if message == "simulated panic"
        ));
        assert!(started.elapsed() < Duration::from_secs(1));
        Ok(())
    }

    #[test]
    fn wedged_thread_returns_after_timeout_and_reaps_in_background() -> io::Result<()> {
        static TEST_POOL: ReaperPool = ReaperPool::new(4);
        let (unblock_tx, unblock_rx) = mpsc::sync_channel::<()>(0);
        let (reaped_tx, reaped_rx) = mpsc::sync_channel::<bool>(1);
        let thread = spawn_bounded("test-wedged", move || {
            assert_eq!(unblock_rx.recv(), Ok(()));
            99u32
        })?;

        let started = Instant::now();
        let outcome = thread.join_or_reap_in(
            Duration::from_millis(30),
            "test-wedged-reaper",
            &TEST_POOL,
            move |result| {
                let matched = matches!(result, Ok(99));
                assert_eq!(reaped_tx.send(matched), Ok(()));
            },
        );
        let elapsed = started.elapsed();

        assert!(matches!(
            outcome,
            JoinOutcome::ReapedInBackground { active_reapers: 1 }
        ));
        assert!(elapsed < Duration::from_secs(1));

        assert_eq!(unblock_tx.send(()), Ok(()));
        assert_eq!(reaped_rx.recv_timeout(Duration::from_secs(2)), Ok(true));
        Ok(())
    }

    #[test]
    fn hung_tls_destructor_stays_bounded_and_reaps_in_background() -> io::Result<()> {
        static TLS_POOL: ReaperPool = ReaperPool::new(4);
        let (release_tx, release_rx) = mpsc::sync_channel::<()>(0);
        let (reaped_tx, reaped_rx) = mpsc::sync_channel::<bool>(1);
        let thread = spawn_bounded("test-tls-hang", move || {
            BLOCKING_TLS.with(|slot| {
                drop(slot.borrow_mut().replace(BlockingTlsDrop {
                    release: release_rx,
                }));
            });
            7u32
        })?;

        let started = Instant::now();
        let outcome = thread.join_or_reap_in(
            Duration::from_millis(40),
            "test-tls-reaper",
            &TLS_POOL,
            move |result| {
                let matched = matches!(result, Ok(7));
                assert_eq!(reaped_tx.send(matched), Ok(()));
            },
        );
        let elapsed = started.elapsed();

        assert!(matches!(
            outcome,
            JoinOutcome::ReapedInBackground { active_reapers: 1 }
        ));
        assert!(elapsed < Duration::from_secs(1));

        assert_eq!(release_tx.send(()), Ok(()));
        assert_eq!(reaped_rx.recv_timeout(Duration::from_secs(2)), Ok(true));
        Ok(())
    }

    #[test]
    fn reaper_limit_caps_concurrent_reapers() -> io::Result<()> {
        static CAPPED_POOL: ReaperPool = ReaperPool::new(1);
        let (release_one_tx, release_one_rx) = mpsc::sync_channel::<()>(0);
        let (release_two_tx, release_two_rx) = mpsc::sync_channel::<()>(0);
        let (reaped_tx, reaped_rx) = mpsc::sync_channel::<()>(1);

        let first = spawn_bounded("test-cap-1", move || {
            assert_eq!(release_one_rx.recv(), Ok(()));
        })?;
        let second = spawn_bounded("test-cap-2", move || {
            assert_eq!(release_two_rx.recv(), Ok(()));
        })?;

        let first_outcome = first.join_or_reap_in(
            Duration::from_millis(20),
            "test-cap-reaper-1",
            &CAPPED_POOL,
            move |_| {
                assert_eq!(reaped_tx.send(()), Ok(()));
            },
        );
        assert!(matches!(
            first_outcome,
            JoinOutcome::ReapedInBackground { active_reapers: 1 }
        ));

        let second_outcome = second.join_or_reap_in(
            Duration::from_millis(20),
            "test-cap-reaper-2",
            &CAPPED_POOL,
            |_| {},
        );
        assert!(matches!(
            second_outcome,
            JoinOutcome::ReaperLimitReached { active_reapers: 1 }
        ));

        assert_eq!(release_one_tx.send(()), Ok(()));
        assert_eq!(release_two_tx.send(()), Ok(()));
        assert_eq!(reaped_rx.recv_timeout(Duration::from_secs(2)), Ok(()));
        Ok(())
    }

    #[test]
    fn healthy_thread_joins_even_when_reaper_pool_is_full() -> io::Result<()> {
        static FULL_POOL: ReaperPool = ReaperPool::new(1);
        let (release_tx, release_rx) = mpsc::sync_channel::<()>(0);
        let (reaped_tx, reaped_rx) = mpsc::sync_channel::<()>(1);

        let wedged = spawn_bounded("test-full-wedged", move || {
            assert_eq!(release_rx.recv(), Ok(()));
        })?;
        let wedged_outcome = wedged.join_or_reap_in(
            Duration::from_millis(20),
            "test-full-reaper",
            &FULL_POOL,
            move |_| {
                assert_eq!(reaped_tx.send(()), Ok(()));
            },
        );
        assert!(matches!(
            wedged_outcome,
            JoinOutcome::ReapedInBackground { active_reapers: 1 }
        ));

        let healthy = spawn_bounded("test-full-healthy", || 123u32)?;
        let healthy_outcome = healthy.join_or_reap_in(
            Duration::from_secs(5),
            "test-full-unused-reaper",
            &FULL_POOL,
            |_| {},
        );
        assert!(matches!(healthy_outcome, JoinOutcome::Joined(123)));

        assert_eq!(release_tx.send(()), Ok(()));
        assert_eq!(reaped_rx.recv_timeout(Duration::from_secs(2)), Ok(()));
        Ok(())
    }
}
