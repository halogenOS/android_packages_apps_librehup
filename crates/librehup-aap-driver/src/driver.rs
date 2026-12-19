// SPDX-License-Identifier: GPL-3.0-only
use std::io::{self, Read, Write};
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, sync_channel};
use std::time::Duration;

use librehup_aap_session::{CommandError, VideoCodec};

use crate::command::{Commands, Inbox, Message, ShutdownReply};
use crate::session::session_end;
use crate::wake::{WaitOutcome, WaitWake};
use crate::worker::{
    IoWorkers, OUTPUT_SLOTS, WORKER_COUNT, WorkerExits, WriteEvent, spawn_reader, spawn_writer,
    worker_error,
};
use crate::{Clock, DriveError, IoOperation, SessionEnd, SessionEvent, SessionPort};

pub struct Driver<R, W, F> {
    reader: R,
    writer: W,
    read_capacity: NonZeroUsize,
    cancel: F,
}

impl<R, W, F> Driver<R, W, F>
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
    F: Fn() -> io::Result<()> + Send + Sync + 'static,
{
    #[must_use]
    pub fn new(reader: R, writer: W, read_capacity: NonZeroUsize, cancel: F) -> Self {
        Self {
            reader,
            writer,
            read_capacity,
            cancel,
        }
    }

    /// # Errors
    /// Returns session, transport, worker or cleanup failures.
    pub fn run<S, C, O>(
        self,
        session: S,
        clock: C,
        commands: Commands<S::Error>,
        observer: O,
    ) -> Result<Outcome, DriveError<S::Error>>
    where
        S: SessionPort,
        S::Error: Send + Sync + 'static,
        C: Clock,
        O: FnMut(DriverEvent),
    {
        let Commands {
            messages,
            inbox,
            wake,
        } = commands;
        let (terminal, worker_exits) = sync_channel(WORKER_COUNT);
        let (output, writer_output) = sync_channel(OUTPUT_SLOTS - 1);
        let (write_events, written) = sync_channel(OUTPUT_SLOTS + 1);
        let reader = spawn_reader(
            self.reader,
            self.read_capacity.get(),
            messages.clone(),
            terminal.clone(),
        );
        let reader = match reader {
            Ok(reader) => reader,
            Err(error) => return Err(DriveError::io(IoOperation::StartReader, error)),
        };
        let writer = match spawn_writer(
            self.writer,
            writer_output,
            messages.clone(),
            write_events,
            wake.clone(),
            terminal,
        ) {
            Ok(writer) => writer,
            Err(error) => {
                drop((self.cancel)());
                drop(inbox);
                drop(output);
                let mut exits = WorkerExits::new(worker_exits);
                exits.wait_for_reader();
                drop(reader.join());
                return Err(DriveError::io(IoOperation::StartWriter, error));
            }
        };
        let workers = IoWorkers { reader, writer };
        let mut exits = WorkerExits::new(worker_exits);
        let channels = DriverChannels {
            output: &output,
            written: &written,
            wake: &wake,
            inbox: &inbox,
        };
        let running = catch_unwind(AssertUnwindSafe(|| {
            drive_loop(session, &channels, clock, &mut exits, observer)
        }));
        let result = match running {
            Ok(result) => result,
            Err(_) => Err(DriveError::DriverStopped),
        };
        drop(inbox);
        drop(written);
        finish(result, &self.cancel, output, workers, exits)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    SessionEnded(SessionEnd),
    StreamClosed,
}

#[derive(Debug)]
pub enum DriverEvent {
    Session(SessionEvent),
    VideoCodec(VideoCodec),
}

struct DriverChannels<'a, E> {
    output: &'a SyncSender<Vec<u8>>,
    written: &'a Receiver<WriteEvent>,
    wake: &'a WaitWake,
    inbox: &'a Inbox<E>,
}

fn drive_loop<S, C, O>(
    mut session: S,
    channels: &DriverChannels<'_, S::Error>,
    mut clock: C,
    exits: &mut WorkerExits,
    mut observer: O,
) -> Result<Outcome, DriveError<S::Error>>
where
    S: SessionPort,
    C: Clock,
    O: FnMut(DriverEvent),
{
    let mut video_codec = None;
    let mut pending_output = None;
    let mut unacknowledged = 0_usize;
    let mut ending = flush_session(
        &mut session,
        channels.output,
        &mut pending_output,
        &mut unacknowledged,
        &mut video_codec,
        &mut observer,
    )?
    .map(Outcome::SessionEnded);
    loop {
        if let Some(outcome) = ending
            && (matches!(outcome, Outcome::SessionEnded(SessionEnd::LocalRequest))
                || (pending_output.is_none() && unacknowledged == 0))
        {
            return Ok(outcome);
        }
        let now = clock.now();
        let (pending_shutdown, woken) = next_wake(
            ending,
            unacknowledged,
            session.next_deadline(),
            now,
            channels,
            &mut clock,
        );
        let step = match answer_shutdowns(
            &mut session,
            pending_shutdown,
            &channels.inbox.shutdowns,
            clock.now(),
        ) {
            Step::Continue => match woken {
                Woken::Written(Ok(event)) => write_step(event, &mut unacknowledged, exits),
                Woken::Written(Err(RecvTimeoutError::Disconnected)) => {
                    Step::Fail(DriveError::WriterStopped)
                }
                Woken::Shutdown | Woken::Message(Ok(Message::ShutdownRecorded)) => Step::Continue,
                Woken::Due => session.advance(now).map_err(DriveError::Session).into(),
                Woken::Message(Ok(Message::Read(Ok(Some(bytes))))) => session
                    .receive(&bytes, clock.now())
                    .map_err(DriveError::Session)
                    .into(),
                Woken::Message(Ok(Message::Read(Ok(None)))) => Step::End(Outcome::StreamClosed),
                Woken::Message(Ok(Message::Read(Err(error)))) => {
                    Step::Fail(DriveError::io(IoOperation::Read, error))
                }
                Woken::Message(Ok(Message::Command { command, reply })) => {
                    answer(session.command(command, clock.now()), &reply)
                }
                Woken::Message(Ok(Message::WorkerWake)) => {
                    receive_written(channels.written, &mut unacknowledged, exits)
                }
                Woken::Written(Err(RecvTimeoutError::Timeout))
                | Woken::Message(Err(RecvTimeoutError::Timeout)) => session
                    .advance(clock.now())
                    .map_err(DriveError::Session)
                    .into(),
                Woken::Message(Err(RecvTimeoutError::Disconnected)) => {
                    Step::Fail(DriveError::ReaderStopped)
                }
            },
            stopped => stopped,
        };
        let flushed = flush_session(
            &mut session,
            channels.output,
            &mut pending_output,
            &mut unacknowledged,
            &mut video_codec,
            &mut observer,
        );
        match (step, flushed) {
            (Step::Fail(first), Err(second)) => return Err(DriveError::combine(first, second)),
            (Step::Fail(error), Ok(_)) | (_, Err(error)) => return Err(error),
            (Step::End(Outcome::StreamClosed) | Step::Continue, Ok(Some(cause))) => {
                ending = Some(Outcome::SessionEnded(cause));
            }
            (Step::End(outcome), Ok(_)) => ending = Some(outcome),
            (Step::Continue, Ok(None)) => {}
        }
    }
}

fn write_step<E>(
    event: WriteEvent,
    unacknowledged: &mut usize,
    exits: &mut WorkerExits,
) -> Step<E> {
    match event {
        WriteEvent::Written(result) => {
            *unacknowledged = unacknowledged.saturating_sub(1);
            match result {
                Ok(()) => Step::Continue,
                Err(error) => Step::Fail(DriveError::io(IoOperation::Write, error)),
            }
        }
        WriteEvent::Stopped => exits
            .unexpected()
            .map_or(Step::Fail(DriveError::WriterStopped), |worker| {
                Step::Fail(worker_error(worker))
            }),
    }
}

fn receive_written<E>(
    written: &Receiver<WriteEvent>,
    unacknowledged: &mut usize,
    exits: &mut WorkerExits,
) -> Step<E> {
    let mut progressed = false;
    loop {
        match written.try_recv() {
            Ok(event) => {
                progressed = true;
                let step = write_step(event, unacknowledged, exits);
                if !matches!(step, Step::Continue) {
                    return step;
                }
            }
            Err(TryRecvError::Empty) => {
                return if progressed {
                    Step::Continue
                } else {
                    exits
                        .unexpected()
                        .map_or(Step::Continue, |worker| Step::Fail(worker_error(worker)))
                };
            }
            Err(TryRecvError::Disconnected) => return Step::Fail(DriveError::WriterStopped),
        }
    }
}

fn next_wake<C: Clock, E>(
    ending: Option<Outcome>,
    unacknowledged: usize,
    deadline: Option<Duration>,
    now: Duration,
    channels: &DriverChannels<'_, E>,
    clock: &mut C,
) -> (Option<ShutdownReply<E>>, Woken<E>) {
    if ending.is_some() {
        wait_written(
            channels.written,
            &channels.inbox.shutdowns,
            channels.wake,
            None,
            clock,
        )
    } else if deadline.is_some_and(|due| due <= now) {
        (None, Woken::Due)
    } else if unacknowledged == OUTPUT_SLOTS {
        wait_written(
            channels.written,
            &channels.inbox.shutdowns,
            channels.wake,
            deadline,
            clock,
        )
    } else {
        (
            None,
            Woken::Message(receive_until(&channels.inbox.messages, deadline, now)),
        )
    }
}

fn wait_written<C: Clock, E>(
    written: &Receiver<WriteEvent>,
    shutdowns: &Receiver<ShutdownReply<E>>,
    wake: &WaitWake,
    deadline: Option<Duration>,
    clock: &mut C,
) -> (Option<ShutdownReply<E>>, Woken<E>) {
    loop {
        let observed = wake.snapshot();
        match written.try_recv() {
            Ok(event) => return (None, Woken::Written(Ok(event))),
            Err(TryRecvError::Disconnected) => {
                return (None, Woken::Written(Err(RecvTimeoutError::Disconnected)));
            }
            Err(TryRecvError::Empty) => {}
        }
        match shutdowns.try_recv() {
            Ok(reply) => return (Some(reply), Woken::Shutdown),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
        }
        let remaining = match deadline {
            Some(deadline) => match deadline.checked_sub(clock.now()) {
                Some(remaining) if !remaining.is_zero() => Some(remaining),
                Some(_) | None => return (None, Woken::Written(Err(RecvTimeoutError::Timeout))),
            },
            None => None,
        };
        if wake.wait_since(observed, remaining) == WaitOutcome::TimedOut {
            return (None, Woken::Written(Err(RecvTimeoutError::Timeout)));
        }
    }
}

enum Woken<E> {
    Written(Result<WriteEvent, RecvTimeoutError>),
    Shutdown,
    Due,
    Message(Result<Message<E>, RecvTimeoutError>),
}

fn answer_shutdowns<S: SessionPort>(
    session: &mut S,
    first: Option<ShutdownReply<S::Error>>,
    shutdowns: &Receiver<ShutdownReply<S::Error>>,
    now: Duration,
) -> Step<S::Error> {
    first
        .into_iter()
        .chain(shutdowns.try_iter())
        .map(|reply| answer(session.shutdown(now), &reply))
        .find(|step| matches!(step, Step::Fail(_)))
        .unwrap_or(Step::Continue)
}

fn answer<T, E>(
    result: Result<T, CommandError<E>>,
    reply: &SyncSender<Result<T, CommandError<E>>>,
) -> Step<E> {
    let failure = match &result {
        Err(CommandError::Failed(failure)) => Some(failure.clone()),
        _ => None,
    };
    drop(reply.send(result));
    failure.map_or(Step::Continue, |failure| {
        Step::Fail(DriveError::Session(failure))
    })
}

enum Step<E> {
    Continue,
    End(Outcome),
    Fail(DriveError<E>),
}

impl<E> From<Result<(), DriveError<E>>> for Step<E> {
    fn from(result: Result<(), DriveError<E>>) -> Self {
        match result {
            Ok(()) => Self::Continue,
            Err(error) => Self::Fail(error),
        }
    }
}

fn receive_until<T>(
    receiver: &Receiver<T>,
    deadline: Option<Duration>,
    now: Duration,
) -> Result<T, RecvTimeoutError> {
    match deadline {
        Some(deadline) => receiver.recv_timeout(deadline.saturating_sub(now)),
        None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
    }
}

fn flush_session<S, O>(
    session: &mut S,
    output: &SyncSender<Vec<u8>>,
    pending_output: &mut Option<Vec<u8>>,
    unacknowledged: &mut usize,
    video_codec: &mut Option<VideoCodec>,
    observer: &mut O,
) -> Result<Option<SessionEnd>, DriveError<S::Error>>
where
    S: SessionPort,
    O: FnMut(DriverEvent),
{
    loop {
        if pending_output.is_none() {
            let bytes = session.take_output();
            if !bytes.is_empty() {
                *pending_output = Some(bytes);
            }
        }
        if *unacknowledged == OUTPUT_SLOTS {
            break;
        }
        let Some(bytes) = pending_output.take() else {
            break;
        };
        match output.try_send(bytes) {
            Ok(()) => *unacknowledged += 1,
            Err(std::sync::mpsc::TrySendError::Full(bytes)) => {
                *pending_output = Some(bytes);
                break;
            }
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
                return Err(DriveError::WriterStopped);
            }
        }
    }
    let current_codec = session.video_codec();
    if *video_codec != current_codec
        && let Some(codec) = current_codec
    {
        *video_codec = current_codec;
        observer(DriverEvent::VideoCodec(codec));
    }
    let events = session.take_events();
    let end = session_end(&events);
    for event in events {
        observer(DriverEvent::Session(event));
    }
    Ok(end)
}

fn finish<F, E>(
    result: Result<Outcome, DriveError<E>>,
    cancel: &F,
    output: SyncSender<Vec<u8>>,
    workers: IoWorkers,
    mut exits: WorkerExits,
) -> Result<Outcome, DriveError<E>>
where
    F: Fn() -> io::Result<()> + ?Sized,
{
    let cancelled = cancel().map_err(|error| DriveError::io(IoOperation::CancelRead, error));
    drop(output);
    exits.wait_for_rest();
    drop(workers.reader.join());
    drop(workers.writer.join());
    match (result, cancelled) {
        (Ok(_), Err(error)) => Err(error),
        (Err(first), Err(second)) => Err(DriveError::combine(first, second)),
        (result, Ok(())) => result,
    }
}
