// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::num::{NonZeroUsize, TryFromIntError};
use std::thread::{self, JoinHandle};

use jni::JavaVM;
use jni::objects::JByteArray;
use jni::refs::Global;
use jni::sys::jint;
use librehup_aosp_host::{call_java, log_warning};
use librehup_hosted_audio::{Capture, CaptureEnded, CaptureWriter, PcmFormat, StreamId};

use crate::aosp::java::{AudioRecord, JavaGuard};

#[derive(Clone, Copy)]
pub struct ReadSize {
    java: jint,
    chunk: NonZeroUsize,
}

impl ReadSize {
    /// # Errors
    /// Returns an error when a packet of the format does not fit a Java read.
    pub fn packet(format: PcmFormat) -> Result<Self, TryFromIntError> {
        let bytes = format.packet_bytes();
        Ok(Self {
            java: jint::try_from(bytes)?,
            chunk: NonZeroUsize::try_from(usize::try_from(bytes)?)?,
        })
    }

    #[must_use]
    pub const fn chunk_bytes(self) -> NonZeroUsize {
        self.chunk
    }
}

pub struct RecordReading {
    _recording: JavaGuard<AudioRecord<'static>>,
    _thread: ReadThread,
}

struct ReadThread(Option<JoinHandle<()>>);

pub struct EndedCapture {
    pub stream: StreamId,
    pub end: CaptureEnd,
}

impl RecordReading {
    /// # Errors
    /// Returns the start step that failed.
    pub fn start(
        vm: &JavaVM,
        record: &JavaGuard<AudioRecord<'static>>,
        read_size: ReadSize,
        capture: Capture,
        ended: impl FnOnce(EndedCapture) + Send + 'static,
    ) -> Result<Self, ReadStartError> {
        let (buffer, reader, recording) = call_java(vm, |env| {
            let buffer = env.new_byte_array(read_size.chunk.get())?;
            Ok((
                env.new_global_ref(buffer)?,
                env.new_global_ref(record.object())?,
                env.new_global_ref(record.object())?,
            ))
        })
        .map_err(ReadStartError::Buffer)?;
        call_java(vm, |env| recording.start_recording(env)).map_err(ReadStartError::Recording)?;
        let recording = JavaGuard::new(
            vm,
            recording,
            |record, env| record.stop(env),
            "cannot stop recording the audio of other apps",
        );
        let reader_vm = vm.clone();
        let Capture { stream, writer } = capture;
        let thread = thread::Builder::new()
            .name("other apps audio".into())
            .spawn(move || {
                let end = read_into(&reader_vm, &reader, &buffer, read_size, writer);
                ended(EndedCapture { stream, end });
            })
            .map_err(ReadStartError::Thread)?;
        Ok(Self {
            _recording: recording,
            _thread: ReadThread(Some(thread)),
        })
    }
}

impl Drop for ReadThread {
    fn drop(&mut self) {
        if let Some(thread) = self.0.take()
            && thread.join().is_err()
        {
            log_warning(
                "cannot stop reading the audio of other apps",
                &ReadingPanicked,
            );
        }
    }
}

#[derive(Debug)]
struct ReadingPanicked;

impl Display for ReadingPanicked {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the thread that reads the audio of other apps panicked")
    }
}

impl StdError for ReadingPanicked {}

fn read_into(
    vm: &JavaVM,
    record: &Global<AudioRecord<'static>>,
    buffer: &Global<JByteArray<'static>>,
    read_size: ReadSize,
    mut writer: CaptureWriter,
) -> CaptureEnd {
    call_java(vm, |env| {
        loop {
            let count = record.read(env, buffer, 0, read_size.java)?;
            let Ok(count) = usize::try_from(count) else {
                return Ok(CaptureEnd::ReadFailed { code: count });
            };
            if count == 0 {
                return Ok(CaptureEnd::RecordingStopped);
            }
            let mut bytes = env.convert_byte_array(buffer)?;
            bytes.truncate(count);
            if let Err(ended) = writer.write(bytes) {
                return Ok(CaptureEnd::StreamEnded(ended));
            }
        }
    })
    .unwrap_or_else(CaptureEnd::Java)
}

#[derive(Debug)]
pub enum CaptureEnd {
    StreamEnded(CaptureEnded),
    RecordingStopped,
    ReadFailed { code: jint },
    Java(jni::errors::Error),
}

impl Display for CaptureEnd {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StreamEnded(_) => formatter.write_str("librehup ended the captured stream"),
            Self::RecordingStopped => formatter.write_str("the recording stopped"),
            Self::ReadFailed { code } => {
                write!(formatter, "reading the recording failed with code {code}")
            }
            Self::Java(_) => formatter.write_str("cannot read the recording"),
        }
    }
}

impl StdError for CaptureEnd {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::StreamEnded(ended) => Some(ended),
            Self::Java(error) => Some(error),
            Self::RecordingStopped | Self::ReadFailed { .. } => None,
        }
    }
}

#[derive(Debug)]
pub enum ReadStartError {
    Buffer(jni::errors::Error),
    Recording(jni::errors::Error),
    Thread(io::Error),
}

impl Display for ReadStartError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Buffer(_) => "cannot make the buffer for reading the recording",
            Self::Recording(_) => "cannot start the recording",
            Self::Thread(_) => "cannot start the thread that reads the recording",
        })
    }
}

impl StdError for ReadStartError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Buffer(error) | Self::Recording(error) => Some(error),
            Self::Thread(error) => Some(error),
        }
    }
}
