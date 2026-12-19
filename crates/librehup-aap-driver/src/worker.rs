// SPDX-License-Identifier: GPL-3.0-only
use std::io::{self, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};

use crate::command::Message;
use crate::wake::WaitWake;
use crate::{DriveError, IoWorker};

pub(crate) const WORKER_COUNT: usize = 2;
pub(crate) const OUTPUT_SLOTS: usize = 2;

#[derive(Debug)]
pub(crate) enum WriteEvent {
    Written(io::Result<()>),
    Stopped,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WorkerExit {
    Completed(IoWorker),
    Panicked(IoWorker),
}

pub(crate) struct WorkerExits {
    terminal: Receiver<WorkerExit>,
    reader: Option<WorkerExit>,
    writer: Option<WorkerExit>,
}

impl WorkerExits {
    pub(crate) fn new(terminal: Receiver<WorkerExit>) -> Self {
        Self {
            terminal,
            reader: None,
            writer: None,
        }
    }

    pub(crate) fn unexpected(&mut self) -> Option<IoWorker> {
        match self.terminal.try_recv() {
            Ok(exit) => {
                self.record(exit);
                exit.unexpected()
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(IoWorker::Reader),
        }
    }

    pub(crate) fn wait_for_reader(&mut self) {
        while self.reader.is_none() {
            match self.terminal.recv() {
                Ok(exit) => self.record(exit),
                Err(_) => return,
            }
        }
    }

    pub(crate) fn wait_for_rest(&mut self) {
        while self.reader.is_none() || self.writer.is_none() {
            match self.terminal.recv() {
                Ok(exit) => self.record(exit),
                Err(_) => return,
            }
        }
    }

    fn record(&mut self, exit: WorkerExit) {
        let slot = match exit.worker() {
            IoWorker::Reader => &mut self.reader,
            IoWorker::Writer => &mut self.writer,
        };
        *slot = Some(exit);
    }
}

impl WorkerExit {
    fn worker(self) -> IoWorker {
        match self {
            Self::Completed(worker) | Self::Panicked(worker) => worker,
        }
    }

    fn unexpected(self) -> Option<IoWorker> {
        match self {
            Self::Completed(IoWorker::Reader) => None,
            Self::Completed(worker) | Self::Panicked(worker) => Some(worker),
        }
    }
}

pub(crate) struct IoWorkers {
    pub(crate) reader: JoinHandle<()>,
    pub(crate) writer: JoinHandle<()>,
}

pub(crate) fn spawn_reader<R, E>(
    reader: R,
    capacity: usize,
    messages: SyncSender<Message<E>>,
    terminal: SyncSender<WorkerExit>,
) -> io::Result<JoinHandle<()>>
where
    R: Read + Send + 'static,
    E: Send + Sync + 'static,
{
    thread::Builder::new().spawn(move || {
        supervise(IoWorker::Reader, &messages, &terminal, || {
            read_input(reader, capacity, &messages);
        });
    })
}

struct NotifyOnDrop(WaitWake);

impl Drop for NotifyOnDrop {
    fn drop(&mut self) {
        self.0.notify();
    }
}

pub(crate) fn spawn_writer<W, E>(
    writer: W,
    output: Receiver<Vec<u8>>,
    messages: SyncSender<Message<E>>,
    write_events: SyncSender<WriteEvent>,
    wake: WaitWake,
    terminal: SyncSender<WorkerExit>,
) -> io::Result<JoinHandle<()>>
where
    W: Write + Send + 'static,
    E: Send + Sync + 'static,
{
    thread::Builder::new().spawn(move || {
        let notify_exit = NotifyOnDrop(wake.clone());
        let events = write_events;
        supervise(IoWorker::Writer, &messages, &terminal, || {
            write_output(writer, &output, &messages, &events, &wake);
        });
        drop(events.try_send(WriteEvent::Stopped));
        drop(events);
        drop(notify_exit);
    })
}

fn supervise<E>(
    worker: IoWorker,
    messages: &SyncSender<Message<E>>,
    terminal: &SyncSender<WorkerExit>,
    work: impl FnOnce(),
) {
    let exit = match catch_unwind(AssertUnwindSafe(work)) {
        Ok(()) => WorkerExit::Completed(worker),
        Err(_) => WorkerExit::Panicked(worker),
    };
    match terminal.send(exit) {
        Ok(()) | Err(_) => {}
    }
    drop(messages.try_send(Message::WorkerWake));
}

fn read_input<R: Read, E>(mut reader: R, capacity: usize, messages: &SyncSender<Message<E>>) {
    let mut buffer = vec![0; capacity];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => {
                drop(messages.send(Message::Read(Ok(None))));
                return;
            }
            Ok(count) => {
                let bytes = buffer[..count].to_vec();
                if messages.send(Message::Read(Ok(Some(bytes)))).is_err() {
                    return;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => {
                drop(messages.send(Message::Read(Err(error))));
                return;
            }
        }
    }
}

fn write_output<W: Write, E>(
    mut writer: W,
    output: &Receiver<Vec<u8>>,
    messages: &SyncSender<Message<E>>,
    write_events: &SyncSender<WriteEvent>,
    wake: &WaitWake,
) {
    while let Ok(bytes) = output.recv() {
        let result = writer.write_all(&bytes).and_then(|()| writer.flush());
        if write_events.send(WriteEvent::Written(result)).is_err() {
            return;
        }
        wake.notify();
        drop(messages.try_send(Message::WorkerWake));
    }
}

pub(crate) fn worker_error<E>(worker: IoWorker) -> DriveError<E> {
    match worker {
        IoWorker::Reader => DriveError::ReaderStopped,
        IoWorker::Writer => DriveError::WriterStopped,
    }
}
