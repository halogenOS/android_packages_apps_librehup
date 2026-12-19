// SPDX-License-Identifier: GPL-3.0-only
use std::sync::mpsc::{self, Receiver, Sender};

use librehup_aosp_host::Reply;

pub(crate) struct Inbox<M>(Sender<M>);

impl<M> Clone for Inbox<M> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<M> Inbox<M> {
    pub(crate) fn new() -> (Self, Receiver<M>) {
        let (messages, receiver) = mpsc::channel();
        (Self(messages), receiver)
    }

    #[cfg(target_os = "android")]
    pub(crate) fn sender(&self) -> Sender<M> {
        self.0.clone()
    }

    pub(crate) fn poster<T>(
        &self,
        message: impl Fn(T) -> M + Clone + Send + 'static,
    ) -> impl Fn(T) + Clone + Send + 'static
    where
        M: Send + 'static,
    {
        let inbox = self.clone();
        move |value| inbox.post(message(value))
    }

    pub(crate) fn post(&self, message: M) {
        let _stopped_worker_reads_nothing = self.0.send(message);
    }

    pub(crate) fn ask<T>(&self, request: impl FnOnce(Reply<T>) -> M) -> Result<T, WorkerStopped> {
        librehup_aosp_host::ask(|message| self.post(message), request).map_err(|_| WorkerStopped)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct WorkerStopped;

#[cfg(test)]
mod tests {
    use std::thread;

    use librehup_aosp_host::Reply;

    use super::Inbox;

    enum Message {
        Step(u8),
        Request(Reply<usize>),
    }

    #[test]
    fn a_request_queued_behind_waiting_messages_gets_its_reply() {
        let (inbox, receiver) = Inbox::new();
        inbox.post(Message::Step(1));
        inbox.post(Message::Step(2));
        let caller = inbox.clone();
        let asker = thread::spawn(move || caller.ask(Message::Request));
        drop(inbox);

        let mut steps = Vec::new();
        for message in receiver {
            match message {
                Message::Step(step) => steps.push(step),
                Message::Request(reply) => reply.send(steps.len()),
            }
        }

        assert_eq!(asker.join().ok(), Some(Ok(2)));
        assert_eq!(steps, [1, 2]);
    }

    #[test]
    fn a_worker_joins_a_thread_that_posts_several_messages() {
        let (inbox, receiver) = Inbox::new();
        let producer_inbox = inbox.clone();
        let producer = thread::spawn(move || {
            producer_inbox.post(Message::Step(1));
            producer_inbox.post(Message::Step(2));
        });
        drop(inbox);

        assert!(producer.join().is_ok());
        let steps: Vec<u8> = receiver
            .iter()
            .filter_map(|message| match message {
                Message::Step(step) => Some(step),
                Message::Request(_) => None,
            })
            .collect();
        assert_eq!(steps, [1, 2]);
    }
}
