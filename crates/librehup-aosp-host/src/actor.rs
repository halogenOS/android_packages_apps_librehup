// SPDX-License-Identifier: GPL-3.0-only
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvError, SyncSender, sync_channel};
use std::thread::{self, JoinHandle};

type Call<H> = Box<dyn FnOnce(&mut H) + Send + 'static>;

enum Message<H> {
    Call(Call<H>),
    Stop,
}

pub(crate) struct ProcessActor<H> {
    calls: SyncSender<Message<H>>,
    thread: Option<JoinHandle<()>>,
}

impl<H: Send + 'static> ProcessActor<H> {
    pub(crate) fn start(handler: H) -> io::Result<Self> {
        let (calls, receiver) = sync_channel(0);
        let thread = thread::Builder::new().spawn(move || serve(handler, receiver))?;
        Ok(Self {
            calls,
            thread: Some(thread),
        })
    }

    pub(crate) fn run<R: Send + 'static>(
        &self,
        task: impl FnOnce(&mut H) -> R + Send + 'static,
    ) -> Result<R, ActorError> {
        let (reply, receive) = sync_channel(0);
        let call = Box::new(move |handler: &mut H| {
            drop(reply.send(task(handler)));
        });
        self.calls
            .send(Message::Call(call))
            .map_err(|_| ActorError::Stopped)?;
        receive.recv().map_err(ActorError::Reply)
    }
}

fn serve<H>(mut handler: H, calls: Receiver<Message<H>>) {
    for message in calls {
        match message {
            Message::Call(call) => {
                drop(catch_unwind(AssertUnwindSafe(|| call(&mut handler))));
            }
            Message::Stop => break,
        }
    }
}

impl<H> Drop for ProcessActor<H> {
    fn drop(&mut self) {
        drop(self.calls.send(Message::Stop));
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

#[derive(Debug)]
pub(crate) enum ActorError {
    Stopped,
    Reply(RecvError),
}

#[cfg(test)]
mod tests {
    use super::{ActorError, ProcessActor};

    #[test]
    fn a_panicking_call_does_not_stop_later_calls() {
        let Ok(actor) = ProcessActor::start(0_u32) else {
            panic!("cannot start test actor");
        };

        assert!(matches!(
            actor.run(|_: &mut u32| -> u32 { panic!("test task panic") }),
            Err(ActorError::Reply(_))
        ));
        assert!(matches!(
            actor.run(|count: &mut u32| {
                *count += 1;
                *count
            }),
            Ok(1)
        ));
    }
}
