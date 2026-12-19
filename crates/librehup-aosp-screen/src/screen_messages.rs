// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, SyncSender};

use lavashell_runtime::App;
use lavashell_runtime::view_messages::{self, MessageSender};

enum ScreenMessage<M> {
    Change(M),
    End,
}

type Sender<M> = MessageSender<ScreenMessage<M>>;

pub(crate) fn handoff<M>() -> (MessagesHandoff<M>, HandedMessages<M>) {
    let (handoff, handed) = mpsc::sync_channel(1);
    (MessagesHandoff(handoff), HandedMessages(handed))
}

pub struct MessagesHandoff<M>(SyncSender<Sender<M>>);

impl<M: Send + 'static> MessagesHandoff<M> {
    #[must_use]
    pub fn hand(self, mut app: App, mut apply: impl FnMut(M) + 'static) -> App {
        let ended = Rc::new(Cell::new(false));
        let ending = Rc::clone(&ended);
        let messages = app.on_message(move |message| match message {
            ScreenMessage::Change(change) => apply(change),
            ScreenMessage::End => ending.set(true),
        });
        if self.0.send(messages).is_err() {
            ended.set(true);
        }
        app.exit_when(move || ended.get())
    }
}

pub(crate) struct HandedMessages<M>(Receiver<Sender<M>>);

impl<M> HandedMessages<M> {
    pub(crate) fn wait(self) -> ScreenMessages<M> {
        ScreenMessages(self.0.recv().ok())
    }
}

pub struct ScreenMessages<M>(Option<Sender<M>>);

impl<M> ScreenMessages<M> {
    /// # Errors
    /// Returns an error when the views of the run have ended or never took messages.
    pub fn send(&self, message: M) -> Result<(), SendError> {
        self.deliver(ScreenMessage::Change(message))
    }

    fn deliver(&self, message: ScreenMessage<M>) -> Result<(), SendError> {
        let sender = self.0.as_ref().ok_or(SendError::NotTaken)?;
        sender.send(message).map_err(SendError::Send)
    }
}

impl<M> Clone for ScreenMessages<M> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

pub(crate) struct EndOnDrop<M>(pub(crate) ScreenMessages<M>);

impl<M> Drop for EndOnDrop<M> {
    fn drop(&mut self) {
        match self.0.deliver(ScreenMessage::End) {
            Ok(())
            | Err(SendError::NotTaken | SendError::Send(view_messages::Error::SendMessage(_))) => {}
        }
    }
}

#[derive(Debug)]
pub enum SendError {
    NotTaken,
    Send(view_messages::Error),
}

impl Display for SendError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotTaken => "the run of a screen ended before it took messages",
            Self::Send(_) => "cannot send a message to the views of a screen",
        })
    }
}

impl StdError for SendError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::NotTaken => None,
            Self::Send(error) => Some(error),
        }
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests;
