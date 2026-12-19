// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::os::fd::OwnedFd;
use std::sync::mpsc::{self, RecvError};

use rustix::event::{EventfdFlags, eventfd};
use rustix::io::write;

use super::{CommandOutcome, FenceCommand, FenceWaiter, FenceWaiterError, apply_commands};

const SYNC_KEY: u32 = u32::MAX;

fn mock_fence(initial: u32) -> OwnedFd {
    eventfd(initial, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)
        .unwrap_or_else(|error| panic!("cannot create test eventfd: {error}"))
}

fn clone_fd(fd: &OwnedFd) -> OwnedFd {
    fd.try_clone()
        .unwrap_or_else(|error| panic!("cannot clone test eventfd: {error}"))
}

fn signal_fence(fd: &OwnedFd) {
    let written = write(fd, &1_u64.to_ne_bytes())
        .unwrap_or_else(|error| panic!("cannot signal test eventfd: {error}"));
    assert_eq!(written, size_of::<u64>());
}

fn new_waiter() -> Result<(FenceWaiter<u32>, mpsc::Receiver<u32>), FenceWaiterError> {
    let (tx, rx) = mpsc::channel();
    let waiter = FenceWaiter::new(move |&key| {
        tx.send(key)
            .unwrap_or_else(|error| panic!("test ready receiver closed unexpectedly: {error}"));
    })?;
    Ok((waiter, rx))
}

fn sync_barrier(waiter: &FenceWaiter<u32>, ready: &mpsc::Receiver<u32>) {
    waiter.watch(SYNC_KEY, mock_fence(1));
    assert_eq!(ready.recv(), Ok(SYNC_KEY));
}

#[test]
fn unsignalled_fence_waits_until_signalled_and_fires_once() -> Result<(), FenceWaiterError> {
    let (waiter, ready) = new_waiter()?;
    let fence = mock_fence(0);

    waiter.watch(1, clone_fd(&fence));
    sync_barrier(&waiter, &ready);

    signal_fence(&fence);
    assert_eq!(ready.recv(), Ok(1));

    sync_barrier(&waiter, &ready);
    Ok(())
}

#[test]
fn replacing_a_key_cancels_the_previous_fence_and_fires_on_the_new_one()
-> Result<(), FenceWaiterError> {
    let (waiter, ready) = new_waiter()?;
    let first = mock_fence(0);
    let second = mock_fence(0);

    waiter.watch(1, clone_fd(&first));
    waiter.watch(1, clone_fd(&second));
    sync_barrier(&waiter, &ready);

    signal_fence(&first);
    sync_barrier(&waiter, &ready);

    signal_fence(&second);
    assert_eq!(ready.recv(), Ok(1));
    sync_barrier(&waiter, &ready);
    Ok(())
}

#[test]
fn cancel_prevents_a_subsequent_signal_from_firing() -> Result<(), FenceWaiterError> {
    let (waiter, ready) = new_waiter()?;
    let fence = mock_fence(0);

    waiter.watch(1, clone_fd(&fence));
    sync_barrier(&waiter, &ready);

    waiter.cancel(&1);
    sync_barrier(&waiter, &ready);

    signal_fence(&fence);
    sync_barrier(&waiter, &ready);
    Ok(())
}

#[test]
fn superseding_a_ready_key_suppresses_the_stale_ready_notification() {
    let (tx, rx) = mpsc::channel();
    let mut watched = BTreeMap::from([(1_u32, mock_fence(1)), (2_u32, mock_fence(1))]);
    tx.send(FenceCommand::Watch(1, mock_fence(0)))
        .unwrap_or_else(|error| panic!("cannot queue replacement watch: {error}"));
    tx.send(FenceCommand::Cancel(2))
        .unwrap_or_else(|error| panic!("cannot queue cancel: {error}"));

    let mut superseded = BTreeSet::new();
    let outcome = apply_commands(&rx, &mut watched, Some(&mut superseded));
    assert!(matches!(outcome, CommandOutcome::Continue));
    assert_eq!(superseded, BTreeSet::from([1, 2]));
    assert!(watched.contains_key(&1));
    assert!(!watched.contains_key(&2));
}

#[test]
fn drop_shuts_down_cleanly_with_pending_unsignalled_fences() -> Result<(), FenceWaiterError> {
    let (waiter, ready) = new_waiter()?;
    let pending = [
        (0_u32, mock_fence(0)),
        (1_u32, mock_fence(0)),
        (2_u32, mock_fence(0)),
    ];
    for (key, fence) in &pending {
        waiter.watch(*key, clone_fd(fence));
    }
    sync_barrier(&waiter, &ready);

    drop(waiter);
    assert_eq!(ready.recv(), Err(RecvError));
    Ok(())
}
