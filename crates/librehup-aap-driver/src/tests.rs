// SPDX-License-Identifier: GPL-3.0-only
mod errors;

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use librehup_aap_session::{Command, CommandReply, Event, VideoCodec, Writability};
use librehup_aap_vehicle_services::VehicleServiceError;

use crate::{Clock, Driver, MonotonicClock, Outcome, SessionEnd, SessionPort, command_channel};

type Failure = librehup_aap_session::Failure<VehicleServiceError>;
type CommandError = librehup_aap_session::CommandError<VehicleServiceError>;
type DriveError = crate::DriveError<VehicleServiceError>;

#[derive(Default)]
struct SessionState {
    received: Vec<Vec<u8>>,
    advances: usize,
    shutdowns: usize,
    output: Vec<u8>,
    events: Vec<Event>,
}

struct FakeSession {
    state: Arc<Mutex<SessionState>>,
    deadline: Option<Duration>,
}

impl FakeSession {
    fn new(deadline: Option<Duration>) -> (Self, Arc<Mutex<SessionState>>) {
        let state = Arc::new(Mutex::new(SessionState::default()));
        (
            Self {
                state: Arc::clone(&state),
                deadline,
            },
            state,
        )
    }
}

impl SessionPort for FakeSession {
    type Error = VehicleServiceError;

    fn receive(&mut self, bytes: &[u8], _now: Duration) -> Result<(), Failure> {
        let mut state = lock(&self.state);
        state.received.push(bytes.to_vec());
        state.output.extend_from_slice(bytes);
        Ok(())
    }

    fn advance(&mut self, _now: Duration) -> Result<(), Failure> {
        let mut state = lock(&self.state);
        state.advances += 1;
        state.events.push(Event::new(SessionEnd::LocalRequest));
        Ok(())
    }

    fn command(&mut self, _command: Command, _now: Duration) -> Result<CommandReply, CommandError> {
        Ok(CommandReply {
            video: Writability::Stopped,
        })
    }

    fn shutdown(&mut self, _now: Duration) -> Result<(), CommandError> {
        let mut state = lock(&self.state);
        state.shutdowns += 1;
        state.events.push(Event::new(SessionEnd::LocalRequest));
        Ok(())
    }

    fn next_deadline(&self) -> Option<Duration> {
        self.deadline
    }

    fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut lock(&self.state).output)
    }

    fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut lock(&self.state).events)
    }

    fn video_codec(&self) -> Option<VideoCodec> {
        None
    }
}

struct FixedClock(Duration);

impl Clock for FixedClock {
    fn now(&mut self) -> Duration {
        self.0
    }
}

struct ScriptedReader {
    chunks: VecDeque<Vec<u8>>,
}

impl Read for ScriptedReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(chunk) = self.chunks.pop_front() else {
            return Ok(0);
        };
        let count = chunk.len().min(buffer.len());
        buffer[..count].copy_from_slice(&chunk[..count]);
        if count < chunk.len() {
            self.chunks.push_front(chunk[count..].to_vec());
        }
        Ok(count)
    }
}

struct PendingReader(Receiver<()>);

impl Read for PendingReader {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        match self.0.recv() {
            Ok(()) | Err(_) => Ok(0),
        }
    }
}

#[derive(Default)]
struct Writes {
    writes: Vec<Vec<u8>>,
}

#[derive(Clone, Default)]
struct RecordingWriter(Arc<Mutex<Writes>>);

impl Write for RecordingWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        lock(&self.0).writes.push(buffer.to_vec());
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

fn capacity() -> NonZeroUsize {
    match NonZeroUsize::new(3) {
        Some(capacity) => capacity,
        None => panic!("test capacity is zero"),
    }
}

#[test]
fn chunked_input_reaches_the_session_and_each_output_is_written() {
    let chunks = vec![vec![1], vec![2, 3], vec![4, 5, 6]];
    let reader = ScriptedReader {
        chunks: chunks.clone().into(),
    };
    let writer = RecordingWriter::default();
    let (session, state) = FakeSession::new(None);
    let (_commander, commands) = command_channel();
    let driver = Driver::new(reader, writer.clone(), capacity(), || Ok(()));
    let mut events = Vec::new();

    let outcome = driver.run(session, FixedClock(Duration::ZERO), commands, |event| {
        events.push(event);
    });

    assert!(matches!(outcome, Ok(Outcome::StreamClosed)));
    assert_eq!(lock(&state).received, chunks);
    assert_eq!(lock(&writer.0).writes, chunks);
    assert!(events.is_empty());
}

#[test]
fn a_stream_closing_mid_session_has_a_distinct_outcome() {
    let reader = ScriptedReader {
        chunks: vec![vec![7, 8]].into(),
    };
    let writer = RecordingWriter::default();
    let (session, state) = FakeSession::new(None);
    let (_commander, commands) = command_channel();
    let driver = Driver::new(reader, writer, capacity(), || Ok(()));

    let outcome = driver.run(session, FixedClock(Duration::ZERO), commands, |_| {});

    assert!(matches!(outcome, Ok(Outcome::StreamClosed)));
    assert_eq!(lock(&state).received, [vec![7, 8]]);
    assert_eq!(lock(&state).advances, 0);
}

#[test]
fn a_due_deadline_advances_without_input() {
    let (wake, waiting) = channel();
    let reader = PendingReader(waiting);
    let writer = RecordingWriter::default();
    let (session, state) = FakeSession::new(Some(Duration::ZERO));
    let (_commander, commands) = command_channel();
    let driver = Driver::new(reader, writer, capacity(), move || {
        wake.send(()).map_err(io::Error::other)
    });

    let outcome = driver.run(session, FixedClock(Duration::ZERO), commands, |_| {});

    assert!(matches!(
        outcome,
        Ok(Outcome::SessionEnded(SessionEnd::LocalRequest))
    ));
    assert_eq!(lock(&state).advances, 1);
}

#[test]
fn a_shutdown_arriving_while_idle_is_processed_and_answered() {
    let (wake, waiting) = channel();
    let reader = PendingReader(waiting);
    let writer = RecordingWriter::default();
    let (session, state) = FakeSession::new(None);
    let (commander, commands) = command_channel();
    let driver = Driver::new(reader, writer, capacity(), move || {
        let _an_earlier_cancel_already_ended_the_reader = wake.send(());
        Ok(())
    });

    thread::scope(|scope| {
        let running =
            scope.spawn(|| driver.run(session, FixedClock(Duration::ZERO), commands, |_| {}));
        assert!(commander.shutdown().is_ok());
        match running.join() {
            Ok(Ok(Outcome::SessionEnded(SessionEnd::LocalRequest))) => {}
            _ => panic!("shutdown did not end the session"),
        }
    });
    assert_eq!(lock(&state).shutdowns, 1);
}

struct PanickingReader;

impl Read for PanickingReader {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        panic!("injected reader panic")
    }
}

struct PanickingWriter;

impl Write for PanickingWriter {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        panic!("injected writer panic")
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_reader_panic_returns_reader_stopped() {
    let (wake, _waiting) = channel();
    let (session, _state) = FakeSession::new(None);
    let (_commander, commands) = command_channel();
    let driver = Driver::new(
        PanickingReader,
        RecordingWriter::default(),
        capacity(),
        move || wake.send(()).map_err(io::Error::other),
    );

    let outcome = driver.run(session, FixedClock(Duration::ZERO), commands, |_| {});

    assert!(matches!(outcome, Err(DriveError::ReaderStopped)));
}

#[test]
fn a_writer_panic_returns_writer_stopped() {
    let (wake, waiting) = channel();
    let (session, state) = FakeSession::new(None);
    lock(&state).output = vec![1, 2, 3];
    let (_commander, commands) = command_channel();
    let driver = Driver::new(
        PendingReader(waiting),
        PanickingWriter,
        capacity(),
        move || wake.send(()).map_err(io::Error::other),
    );

    let outcome = driver.run(session, FixedClock(Duration::ZERO), commands, |_| {});

    assert!(matches!(outcome, Err(DriveError::WriterStopped)));
}

struct BlockedWriter {
    started: Option<std::sync::mpsc::Sender<()>>,
    release: Receiver<()>,
}

impl Write for BlockedWriter {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        if let Some(started) = self.started.take() {
            started.send(()).unwrap_or_else(|error| panic!("{error}"));
            match self.release.recv() {
                Ok(()) | Err(_) => return Err(io::Error::from(io::ErrorKind::BrokenPipe)),
            }
        }
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn shutdown_cancels_a_blocked_write_and_ends_the_session() {
    let (write_started, writing) = channel();
    let (release_write, write_release) = channel();
    let (wake_reader, reader_waiting) = channel();
    let writer = BlockedWriter {
        started: Some(write_started),
        release: write_release,
    };
    let (session, _state) = FakeSession::new(None);
    lock(&_state).output = vec![4, 5, 6];
    let (commander, commands) = command_channel();
    let driver = Driver::new(
        PendingReader(reader_waiting),
        writer,
        capacity(),
        move || {
            match release_write.send(()) {
                Ok(()) | Err(_) => {}
            }
            match wake_reader.send(()) {
                Ok(()) | Err(_) => {}
            }
            Ok(())
        },
    );

    thread::scope(|scope| {
        let running =
            scope.spawn(|| driver.run(session, FixedClock(Duration::ZERO), commands, |_| {}));
        writing.recv().unwrap_or_else(|error| panic!("{error}"));
        assert!(commander.shutdown().is_ok());
        match running.join() {
            Ok(Ok(Outcome::SessionEnded(SessionEnd::LocalRequest))) => {}
            _ => panic!("shutdown did not finish the session"),
        }
    });
}

struct EndlessReader {
    third_read: Option<std::sync::mpsc::Sender<()>>,
    reads: usize,
}

impl Read for EndlessReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reads += 1;
        if self.reads == 3
            && let Some(signal) = self.third_read.take()
        {
            signal.send(()).unwrap_or_else(|error| panic!("{error}"));
        }
        buffer[0] = 1;
        Ok(1)
    }
}

struct BlockingSession {
    inner: FakeSession,
    entered: Option<std::sync::mpsc::Sender<()>>,
    release: Receiver<()>,
}

impl SessionPort for BlockingSession {
    type Error = VehicleServiceError;

    fn receive(&mut self, bytes: &[u8], now: Duration) -> Result<(), Failure> {
        if let Some(entered) = self.entered.take() {
            entered.send(()).unwrap_or_else(|error| panic!("{error}"));
            match self.release.recv() {
                Ok(()) | Err(_) => {}
            }
        }
        self.inner.receive(bytes, now)
    }

    fn advance(&mut self, now: Duration) -> Result<(), Failure> {
        self.inner.advance(now)
    }

    fn command(&mut self, command: Command, now: Duration) -> Result<CommandReply, CommandError> {
        self.inner.command(command, now)
    }

    fn shutdown(&mut self, now: Duration) -> Result<(), CommandError> {
        self.inner.shutdown(now)
    }

    fn next_deadline(&self) -> Option<Duration> {
        self.inner.next_deadline()
    }

    fn take_output(&mut self) -> Vec<u8> {
        self.inner.take_output()
    }

    fn take_events(&mut self) -> Vec<Event> {
        self.inner.take_events()
    }

    fn video_codec(&self) -> Option<VideoCodec> {
        self.inner.video_codec()
    }
}

#[test]
fn a_blocked_session_applies_backpressure_to_the_reader() {
    let (third_read, reading) = channel();
    let reader = EndlessReader {
        third_read: Some(third_read),
        reads: 0,
    };
    let (entered, receiving) = channel();
    let (release, released) = channel();
    let (inner, _state) = FakeSession::new(None);
    let session = BlockingSession {
        inner,
        entered: Some(entered),
        release: released,
    };
    let (commander, commands) = command_channel();
    let driver = Driver::new(reader, RecordingWriter::default(), capacity(), || Ok(()));

    thread::scope(|scope| {
        let running =
            scope.spawn(|| driver.run(session, FixedClock(Duration::ZERO), commands, |_| {}));
        receiving.recv().unwrap_or_else(|error| panic!("{error}"));
        reading.recv().unwrap_or_else(|error| panic!("{error}"));
        let stopping = scope.spawn(|| commander.shutdown());
        release.send(()).unwrap_or_else(|error| panic!("{error}"));
        match stopping.join() {
            Ok(Ok(())) => {}
            _ => panic!("shutdown was not answered"),
        }
        match running.join() {
            Ok(Ok(Outcome::SessionEnded(SessionEnd::LocalRequest))) => {}
            _ => panic!("session did not finish"),
        }
    });
}

struct StoppingSession {
    shutdown_bytes: Vec<u8>,
    deadline_after_shutdown: Option<Duration>,
    deadline: Option<Duration>,
    output: Vec<u8>,
    events: Vec<Event>,
}

impl SessionPort for StoppingSession {
    type Error = VehicleServiceError;

    fn receive(&mut self, bytes: &[u8], _now: Duration) -> Result<(), Failure> {
        if bytes == b"ack" {
            self.deadline = None;
            self.events.push(Event::new(SessionEnd::ShutdownResponse));
        }
        Ok(())
    }

    fn advance(&mut self, _now: Duration) -> Result<(), Failure> {
        Err(errors::failure())
    }

    fn command(&mut self, _command: Command, _now: Duration) -> Result<CommandReply, CommandError> {
        Ok(CommandReply {
            video: Writability::Stopped,
        })
    }

    fn shutdown(&mut self, now: Duration) -> Result<(), CommandError> {
        self.output.extend_from_slice(&self.shutdown_bytes);
        self.deadline = self
            .deadline_after_shutdown
            .map(|wait| now.saturating_add(wait));
        Ok(())
    }

    fn next_deadline(&self) -> Option<Duration> {
        self.deadline
    }

    fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.output)
    }

    fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn video_codec(&self) -> Option<VideoCodec> {
        None
    }
}

struct ChannelReader(Receiver<Vec<u8>>);

impl Read for ChannelReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.0.recv() {
            Ok(chunk) => {
                let count = chunk.len().min(buffer.len());
                buffer[..count].copy_from_slice(&chunk[..count]);
                Ok(count)
            }
            Err(_) => Ok(0),
        }
    }
}

struct ObservingWriter {
    cancelled: Arc<AtomicBool>,
    observed: std::sync::mpsc::Sender<(Vec<u8>, bool)>,
}

impl Write for ObservingWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let was_cancelled = self.cancelled.load(Ordering::Acquire);
        self.observed
            .send((buffer.to_vec(), was_cancelled))
            .unwrap_or_else(|error| panic!("{error}"));
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn shutdown_writes_shutdown_request_before_cancelling_transport() {
    let cancelled = Arc::new(AtomicBool::new(false));
    let (feed_reader, reader_rx) = channel();
    let (write_tx, write_rx) = channel();
    let writer = ObservingWriter {
        cancelled: Arc::clone(&cancelled),
        observed: write_tx,
    };
    let session = StoppingSession {
        shutdown_bytes: b"req".to_vec(),
        deadline_after_shutdown: Some(Duration::from_secs(5)),
        deadline: None,
        output: Vec::new(),
        events: Vec::new(),
    };
    let (commander, commands) = command_channel();
    let cancel_flag = Arc::clone(&cancelled);
    let wake_reader = feed_reader.clone();
    let driver = Driver::new(ChannelReader(reader_rx), writer, capacity(), move || {
        cancel_flag.store(true, Ordering::Release);
        drop(wake_reader.send(Vec::new()));
        Ok(())
    });

    thread::scope(|scope| {
        let running = scope.spawn(|| driver.run(session, MonotonicClock::new(), commands, |_| {}));
        assert!(commander.shutdown().is_ok());
        let (written, was_cancelled) = write_rx.recv().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(written, b"req");
        assert!(!was_cancelled);
        feed_reader
            .send(b"ack".to_vec())
            .unwrap_or_else(|error| panic!("{error}"));
        match running.join() {
            Ok(Ok(Outcome::SessionEnded(SessionEnd::ShutdownResponse))) => {}
            other => panic!("expected clean shutdown response, got {other:?}"),
        }
    });
    assert!(cancelled.load(Ordering::Acquire));
}

#[test]
fn shutdown_cancels_transport_when_post_shutdown_deadline_fails_with_blocked_write() {
    let (write_started, writing) = channel();
    let (release_write, write_release) = channel();
    let (wake_reader, reader_waiting) = channel();
    let writer = BlockedWriter {
        started: Some(write_started),
        release: write_release,
    };
    let session = StoppingSession {
        shutdown_bytes: b"req".to_vec(),
        deadline_after_shutdown: Some(Duration::from_millis(10)),
        deadline: None,
        output: vec![4, 5, 6],
        events: Vec::new(),
    };
    let (commander, commands) = command_channel();
    let driver = Driver::new(
        PendingReader(reader_waiting),
        writer,
        capacity(),
        move || {
            match release_write.send(()) {
                Ok(()) | Err(_) => {}
            }
            match wake_reader.send(()) {
                Ok(()) | Err(_) => {}
            }
            Ok(())
        },
    );

    thread::scope(|scope| {
        let running = scope.spawn(|| driver.run(session, MonotonicClock::new(), commands, |_| {}));
        writing.recv().unwrap_or_else(|error| panic!("{error}"));
        assert!(commander.shutdown().is_ok());
        match running.join() {
            Ok(Err(DriveError::Session(_))) => {}
            other => panic!("expected post-shutdown deadline failure, got {other:?}"),
        }
    });
}

struct GatedWriter {
    started: Option<std::sync::mpsc::Sender<Vec<u8>>>,
    release: Receiver<()>,
    cancelled: Arc<AtomicBool>,
    completed: std::sync::mpsc::Sender<(Vec<u8>, bool)>,
}

impl Write for GatedWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if let Some(started) = self.started.take() {
            started
                .send(buffer.to_vec())
                .unwrap_or_else(|error| panic!("{error}"));
            match self.release.recv() {
                Ok(()) | Err(_) => {}
            }
        }
        let was_cancelled = self.cancelled.load(Ordering::Acquire);
        self.completed
            .send((buffer.to_vec(), was_cancelled))
            .unwrap_or_else(|error| panic!("{error}"));
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct VehicleShutdownSession {
    ended: bool,
    output: Vec<u8>,
    events: Vec<Event>,
}

impl SessionPort for VehicleShutdownSession {
    type Error = VehicleServiceError;

    fn receive(&mut self, bytes: &[u8], _now: Duration) -> Result<(), Failure> {
        if bytes == b"bye" {
            self.ended = true;
            self.output.extend_from_slice(b"rsp");
            self.events.push(Event::new(SessionEnd::VehicleRequest {
                reason: librehup_aap_control::ShutdownReason::UserSelection,
            }));
        }
        Ok(())
    }

    fn advance(&mut self, _now: Duration) -> Result<(), Failure> {
        Ok(())
    }

    fn command(&mut self, _command: Command, _now: Duration) -> Result<CommandReply, CommandError> {
        Ok(CommandReply {
            video: Writability::Stopped,
        })
    }

    fn shutdown(&mut self, _now: Duration) -> Result<(), CommandError> {
        if self.ended {
            Err(CommandError::SessionEnded)
        } else {
            Ok(())
        }
    }

    fn next_deadline(&self) -> Option<Duration> {
        None
    }

    fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.output)
    }

    fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn video_codec(&self) -> Option<VideoCodec> {
        None
    }
}

#[test]
fn repeated_shutdown_does_not_cut_pending_final_output() {
    let cancelled = Arc::new(AtomicBool::new(false));
    let (feed_reader, reader_rx) = channel();
    let (write_started, writing) = channel();
    let (release_write, write_release) = channel();
    let (write_done, completed) = channel();
    let writer = GatedWriter {
        started: Some(write_started),
        release: write_release,
        cancelled: Arc::clone(&cancelled),
        completed: write_done,
    };
    let session = VehicleShutdownSession {
        ended: false,
        output: Vec::new(),
        events: Vec::new(),
    };
    let (commander, commands) = command_channel();
    let cancel_flag = Arc::clone(&cancelled);
    let wake_reader = feed_reader.clone();
    let driver = Driver::new(ChannelReader(reader_rx), writer, capacity(), move || {
        cancel_flag.store(true, Ordering::Release);
        drop(wake_reader.send(Vec::new()));
        Ok(())
    });

    thread::scope(|scope| {
        let running =
            scope.spawn(|| driver.run(session, FixedClock(Duration::ZERO), commands, |_| {}));
        feed_reader
            .send(b"bye".to_vec())
            .unwrap_or_else(|error| panic!("{error}"));
        let in_flight = writing.recv().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(in_flight, b"rsp");

        assert!(matches!(
            commander.shutdown(),
            Err(crate::CommandFailure::Session(CommandError::SessionEnded))
        ));
        assert!(matches!(
            commander.shutdown(),
            Err(crate::CommandFailure::Session(CommandError::SessionEnded))
        ));
        assert!(!cancelled.load(Ordering::Acquire));

        release_write
            .send(())
            .unwrap_or_else(|error| panic!("{error}"));
        let (written, was_cancelled) = completed.recv().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(written, b"rsp");
        assert!(!was_cancelled);
        match running.join() {
            Ok(Ok(Outcome::SessionEnded(SessionEnd::VehicleRequest { .. }))) => {}
            other => panic!("expected vehicle shutdown outcome, got {other:?}"),
        }
    });
}

struct SaturatedPanicWriter {
    started: Option<std::sync::mpsc::Sender<()>>,
    release: Receiver<()>,
}

impl Write for SaturatedPanicWriter {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        if let Some(started) = self.started.take() {
            started.send(()).unwrap_or_else(|error| panic!("{error}"));
            match self.release.recv() {
                Ok(()) | Err(_) => {}
            }
        }
        panic!("writer exited while saturated")
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn writer_disconnect_while_output_is_saturated_returns_writer_stopped() {
    let (write_started, writing) = channel();
    let (release_write, write_release) = channel();
    let (feed_reader, reader_rx) = channel();
    let writer = SaturatedPanicWriter {
        started: Some(write_started),
        release: write_release,
    };
    let (session, state) = FakeSession::new(None);
    lock(&state).output = vec![1, 2, 3];
    let (_commander, commands) = command_channel();
    let wake_reader = feed_reader.clone();
    let driver = Driver::new(ChannelReader(reader_rx), writer, capacity(), move || {
        drop(wake_reader.send(Vec::new()));
        Ok(())
    });

    thread::scope(|scope| {
        let running =
            scope.spawn(|| driver.run(session, FixedClock(Duration::ZERO), commands, |_| {}));
        writing.recv().unwrap_or_else(|error| panic!("{error}"));
        feed_reader
            .send(b"abc".to_vec())
            .unwrap_or_else(|error| panic!("{error}"));
        release_write
            .send(())
            .unwrap_or_else(|error| panic!("{error}"));
        match running.join() {
            Ok(Err(DriveError::WriterStopped)) => {}
            other => panic!("expected WriterStopped when writer disconnects, got {other:?}"),
        }
    });
}
