// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::io;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::mpsc::{self, TryRecvError};
use std::thread::{self, JoinHandle};

use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use rustix::io::{Errno, read, retry_on_intr, write};

#[cfg(test)]
mod tests;

const FENCE_READY: PollFlags = PollFlags::IN
    .union(PollFlags::ERR)
    .union(PollFlags::HUP)
    .union(PollFlags::NVAL);

enum FenceCommand<K> {
    Watch(K, OwnedFd),
    Cancel(K),
    Stop,
}

enum CommandOutcome {
    Continue,
    Stop,
}

pub(crate) struct FenceWaiter<K> {
    commands: mpsc::Sender<FenceCommand<K>>,
    wake: Arc<OwnedFd>,
    thread: Option<JoinHandle<()>>,
}

impl<K: Clone + Ord + Send + 'static> FenceWaiter<K> {
    pub(crate) fn new(on_ready: impl Fn(&K) + Send + 'static) -> Result<Self, FenceWaiterError> {
        let wake = Arc::new(
            eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)
                .map_err(|error| FenceWaiterError::WakeEvent(error.into()))?,
        );
        let (commands, received) = mpsc::channel();
        let thread_wake = Arc::clone(&wake);
        let thread = thread::Builder::new()
            .name("fence-waiter".to_owned())
            .spawn(move || wait_for_fences(&thread_wake, &received, &on_ready))
            .map_err(FenceWaiterError::Thread)?;
        Ok(Self {
            commands,
            wake,
            thread: Some(thread),
        })
    }

    pub(crate) fn watch(&self, key: K, fence: OwnedFd) {
        if self.commands.send(FenceCommand::Watch(key, fence)).is_ok() {
            signal_event(&self.wake);
        } else {
            log::warn!("fence waiter thread stopped; dropping pending producer fence watch");
        }
    }

    pub(crate) fn cancel(&self, key: &K) {
        if self
            .commands
            .send(FenceCommand::Cancel(key.clone()))
            .is_ok()
        {
            signal_event(&self.wake);
        } else {
            log::warn!("fence waiter thread stopped; cannot cancel producer fence watch");
        }
    }
}

impl<K> Drop for FenceWaiter<K> {
    fn drop(&mut self) {
        if self.commands.send(FenceCommand::Stop).is_ok() {
            signal_event(&self.wake);
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            log::warn!("fence waiter thread panicked during shutdown");
        }
    }
}

#[derive(Debug)]
pub enum FenceWaiterError {
    WakeEvent(io::Error),
    Thread(io::Error),
}

impl Display for FenceWaiterError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::WakeEvent(_) => "cannot create the wakeup event for the fence waiter",
            Self::Thread(_) => "cannot start the fence waiter thread",
        })
    }
}

impl StdError for FenceWaiterError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::WakeEvent(error) | Self::Thread(error) => Some(error),
        }
    }
}

fn wait_for_fences<K: Clone + Ord>(
    wake: &OwnedFd,
    commands: &mpsc::Receiver<FenceCommand<K>>,
    on_ready: &impl Fn(&K),
) {
    let mut watched: BTreeMap<K, OwnedFd> = BTreeMap::new();
    loop {
        drain_event(wake);
        if matches!(
            apply_commands(commands, &mut watched, None),
            CommandOutcome::Stop
        ) {
            return;
        }
        let ready = match poll_once(wake, &watched) {
            Ok(ready) => ready,
            Err(error) => {
                log::warn!("fence waiter poll failed; stopping fence waiter: {error}");
                return;
            }
        };
        if ready.is_empty() {
            continue;
        }
        drain_event(wake);
        let mut superseded = BTreeSet::new();
        if matches!(
            apply_commands(commands, &mut watched, Some(&mut superseded)),
            CommandOutcome::Stop
        ) {
            return;
        }
        for key in ready {
            if !superseded.contains(&key) && watched.remove(&key).is_some() {
                on_ready(&key);
            }
        }
    }
}

fn apply_commands<K: Clone + Ord>(
    commands: &mpsc::Receiver<FenceCommand<K>>,
    watched: &mut BTreeMap<K, OwnedFd>,
    mut superseded: Option<&mut BTreeSet<K>>,
) -> CommandOutcome {
    loop {
        match commands.try_recv() {
            Ok(FenceCommand::Watch(key, fence)) => {
                if let Some(superseded) = superseded.as_deref_mut() {
                    superseded.extend([key.clone()]);
                }
                drop(watched.insert(key, fence));
            }
            Ok(FenceCommand::Cancel(key)) => {
                drop(watched.remove(&key));
                if let Some(superseded) = superseded.as_deref_mut() {
                    superseded.extend([key]);
                }
            }
            Ok(FenceCommand::Stop) | Err(TryRecvError::Disconnected) => {
                return CommandOutcome::Stop;
            }
            Err(TryRecvError::Empty) => return CommandOutcome::Continue,
        }
    }
}

fn poll_once<K: Clone + Ord>(
    wake: &OwnedFd,
    watched: &BTreeMap<K, OwnedFd>,
) -> Result<Vec<K>, Errno> {
    let mut poll_fds = Vec::with_capacity(1 + watched.len());
    poll_fds.push(PollFd::new(wake, PollFlags::IN));
    for fd in watched.values() {
        poll_fds.push(PollFd::new(fd, PollFlags::IN));
    }
    let _ready_count = retry_on_intr(|| poll(&mut poll_fds, None))?;
    let ready = watched
        .keys()
        .zip(poll_fds.iter().skip(1))
        .filter(|&(_, poll_fd)| poll_fd.revents().intersects(FENCE_READY))
        .map(|(key, _)| key.clone())
        .collect();
    Ok(ready)
}

fn signal_event(event: &OwnedFd) {
    let one = 1_u64.to_ne_bytes();
    match retry_on_intr(|| write(event, &one)) {
        Ok(_) | Err(Errno::AGAIN) => {}
        Err(error) => log::warn!("cannot wake the fence waiter: {error}"),
    }
}

fn drain_event(event: &OwnedFd) {
    let mut count = [0_u8; size_of::<u64>()];
    match retry_on_intr(|| read(event, &mut count)) {
        Ok(_) | Err(Errno::AGAIN) => {}
        Err(error) => log::warn!("cannot reset the fence waiter wakeup event: {error}"),
    }
}
