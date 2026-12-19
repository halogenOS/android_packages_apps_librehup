// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};

use librehup_aap_session::{Command, CommandError, CommandReply};

use crate::wake::WaitWake;

pub(crate) type Reply<E> = SyncSender<Result<CommandReply, CommandError<E>>>;
pub(crate) type ShutdownReply<E> = SyncSender<Result<(), CommandError<E>>>;

pub(crate) enum Message<E> {
    Command { command: Command, reply: Reply<E> },
    Read(io::Result<Option<Vec<u8>>>),
    WorkerWake,
    ShutdownRecorded,
}

pub(crate) struct Inbox<E> {
    pub(crate) messages: Receiver<Message<E>>,
    pub(crate) shutdowns: Receiver<ShutdownReply<E>>,
}

pub struct Commander<E> {
    messages: SyncSender<Message<E>>,
    shutdowns: Sender<ShutdownReply<E>>,
    wake: WaitWake,
}

impl<E> Clone for Commander<E> {
    fn clone(&self) -> Self {
        Self {
            messages: self.messages.clone(),
            shutdowns: self.shutdowns.clone(),
            wake: self.wake.clone(),
        }
    }
}

impl<E> Commander<E> {
    /// # Errors
    /// Returns command or driver-stopped failures.
    pub fn command(&self, command: Command) -> Result<CommandReply, CommandFailure<E>> {
        let (reply, result) = sync_channel(0);
        self.messages
            .send(Message::Command { command, reply })
            .map_err(|_| CommandFailure::DriverStopped)?;
        answered(&result)
    }

    /// # Errors
    /// Returns shutdown or driver-stopped failures.
    pub fn shutdown(&self) -> Result<(), CommandFailure<E>> {
        let (reply, result) = sync_channel(0);
        self.shutdowns
            .send(reply)
            .map_err(|_| CommandFailure::DriverStopped)?;
        drop(self.messages.try_send(Message::ShutdownRecorded));
        self.wake.notify();
        answered(&result)
    }
}

fn answered<T, E>(result: &Receiver<Result<T, CommandError<E>>>) -> Result<T, CommandFailure<E>> {
    result
        .recv()
        .map_err(|_| CommandFailure::DriverStopped)?
        .map_err(CommandFailure::Session)
}

pub struct Commands<E> {
    pub(crate) messages: SyncSender<Message<E>>,
    pub(crate) inbox: Inbox<E>,
    pub(crate) wake: WaitWake,
}

#[must_use]
pub fn command_channel<E>() -> (Commander<E>, Commands<E>) {
    let (messages, received) = sync_channel(1);
    let (shutdowns, shutdowns_received) = channel();
    let wake = WaitWake::default();
    (
        Commander {
            messages: messages.clone(),
            shutdowns,
            wake: wake.clone(),
        },
        Commands {
            messages,
            inbox: Inbox {
                messages: received,
                shutdowns: shutdowns_received,
            },
            wake,
        },
    )
}

#[derive(Debug)]
pub enum CommandFailure<E> {
    DriverStopped,
    Session(CommandError<E>),
}

impl<E> CommandFailure<E> {
    #[must_use]
    pub const fn is_session_gone(&self) -> bool {
        matches!(
            self,
            Self::DriverStopped | Self::Session(CommandError::SessionEnded)
        )
    }
}

impl<E> Display for CommandFailure<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DriverStopped => formatter.write_str("the AAP driver stopped"),
            Self::Session(_) => formatter.write_str("the AAP session cannot run the command"),
        }
    }
}

impl<E: StdError + 'static> StdError for CommandFailure<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::DriverStopped => None,
            Self::Session(error) => Some(error),
        }
    }
}
