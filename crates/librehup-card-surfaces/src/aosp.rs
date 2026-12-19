// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::mem;
use std::os::fd::OwnedFd;
use std::sync::Arc;

use jni::objects::JObject;
use jni::refs::Global;
use lavashell_aosp::{
    AospHost, AospStreams, BufferSizes, BufferSizesError, JavaObjectError, RunEnded, StreamFormat,
    SurfaceStream, run_on_streams, surface_of_window,
};
use lavashell_core::prelude::{PixelSize, StreamId, StreamImage};
use lavashell_renderer::{Latch, Painter};
use librehup_aosp_host::java_vm;
use librehup_hosted_windows::WindowSurfaces;
use librehup_shell_model::{HostedApp, ShellWindow};
use ndk::native_window::NativeWindow;

use crate::fence_waiter::{FenceWaiter, FenceWaiterError};

type HostedWindowKey = ShellWindow<HostedApp>;

pub struct WindowStreams {
    host: AospHost,
    on_frame: Arc<dyn Fn(&HostedWindowKey) + Send + Sync>,
    fence_waiter: FenceWaiter<HostedWindowKey>,
    streams: BTreeMap<HostedWindowKey, WindowStream>,
    woken: BTreeSet<HostedWindowKey>,
    released: Vec<HostedWindowKey>,
}

struct WindowStream {
    id: StreamId,
    retired: Vec<NativeWindow>,
}

pub struct LatchedWindows {
    pub frames: Vec<(HostedWindowKey, Option<StreamImage>)>,
    pub failures: Vec<WindowStreamError>,
}

enum Latched {
    Frame(StreamImage),
    Pending {
        fence: OwnedFd,
        retired: Vec<NativeWindow>,
    },
    Unchanged(Vec<NativeWindow>),
    Failed {
        cause: WindowStreamCause,
        retired: Vec<NativeWindow>,
    },
}

enum LatchOutcome {
    Frame(StreamImage),
    Pending(OwnedFd),
    Unchanged,
}

impl WindowStreams {
    /// # Errors
    /// Returns an error when the background fence waiter cannot be started.
    pub fn new(
        host: AospHost,
        on_frame: impl Fn(&HostedWindowKey) + Send + Sync + 'static,
    ) -> Result<Self, FenceWaiterError> {
        let on_frame: Arc<dyn Fn(&HostedWindowKey) + Send + Sync> = Arc::new(on_frame);
        let on_fence_ready = Arc::clone(&on_frame);
        let fence_waiter = FenceWaiter::new(move |window| on_fence_ready(window))?;
        Ok(Self {
            host,
            on_frame,
            fence_waiter,
            streams: BTreeMap::new(),
            woken: BTreeSet::new(),
            released: Vec::new(),
        })
    }

    pub fn wake(&mut self, window: HostedWindowKey) {
        self.woken.extend([window]);
    }

    /// # Errors
    /// Returns an error when the run that has the streams has ended.
    pub fn latch(&mut self) -> Result<LatchedWindows, RunEnded> {
        let mut windows = LatchedWindows {
            frames: (self.released.drain(..))
                .map(|window| (window, None))
                .collect(),
            failures: Vec::new(),
        };
        let waiting: Vec<(HostedWindowKey, StreamId, Vec<NativeWindow>)> =
            (mem::take(&mut self.woken))
                .into_iter()
                .filter_map(|window| {
                    let stream = self.streams.get_mut(&window)?;
                    Some((window, stream.id.clone(), mem::take(&mut stream.retired)))
                })
                .collect();
        if waiting.is_empty() {
            return Ok(windows);
        }
        let latched = run_on_streams(&self.host, move |streams, painter| {
            (waiting.into_iter())
                .map(|(window, id, retired)| (window, latch_stream(streams, painter, &id, retired)))
                .collect::<Vec<_>>()
        })?;
        for (window, latched) in latched {
            match latched {
                Latched::Frame(image) => {
                    self.fence_waiter.cancel(&window);
                    windows.frames.push((window, Some(image)));
                }
                Latched::Pending { fence, retired } => {
                    self.keep_retired(&window, retired);
                    self.fence_waiter.watch(window, fence);
                }
                Latched::Unchanged(retired) => self.keep_retired(&window, retired),
                Latched::Failed { cause, retired } => {
                    self.keep_retired(&window, retired);
                    windows.failures.push(WindowStreamError { window, cause });
                }
            }
        }
        Ok(windows)
    }

    fn keep_retired(&mut self, window: &HostedWindowKey, retired: Vec<NativeWindow>) {
        if let Some(stream) = self.streams.get_mut(window) {
            stream.retired.extend(retired);
        }
    }
}

fn latch_stream(
    streams: &mut AospStreams,
    painter: &Painter,
    id: &StreamId,
    retired: Vec<NativeWindow>,
) -> Latched {
    let latched = streams
        .latch(painter, id)
        .map_err(WindowStreamCause::Stream)
        .and_then(|latch| match latch {
            Latch::Frame(image) => {
                let source = streams
                    .stream(id)
                    .map_err(WindowStreamCause::Stream)?
                    .source_mut();
                for window in &retired {
                    source.release_window(window);
                }
                Ok(LatchOutcome::Frame(image))
            }
            Latch::Unchanged | Latch::Rejected(_) => {
                let fence = streams
                    .stream(id)
                    .map_err(WindowStreamCause::Stream)?
                    .source()
                    .producer_fence()
                    .map(|fd| fd.try_clone_to_owned())
                    .transpose()
                    .map_err(WindowStreamCause::ProducerFence)?;
                Ok(match fence {
                    Some(fence) => LatchOutcome::Pending(fence),
                    None => LatchOutcome::Unchanged,
                })
            }
        });
    match latched {
        Ok(LatchOutcome::Frame(image)) => Latched::Frame(image),
        Ok(LatchOutcome::Pending(fence)) => Latched::Pending { fence, retired },
        Ok(LatchOutcome::Unchanged) => Latched::Unchanged(retired),
        Err(cause) => Latched::Failed { cause, retired },
    }
}

impl WindowSurfaces<HostedWindowKey> for WindowStreams {
    type Surface = Global<JObject<'static>>;
    type Error = WindowSurfaceError;

    fn surface(
        &mut self,
        window: &HostedWindowKey,
        size: PixelSize,
    ) -> Result<Self::Surface, Self::Error> {
        let sizes = BufferSizes::new(size, size).map_err(WindowSurfaceError::Sizes)?;
        if let Some(window_stream) = self.streams.get_mut(window) {
            let id = window_stream.id.clone();
            let (replaced, surface) = run_on_streams(&self.host, move |streams, _| {
                resize_stream(streams, &id, sizes)
            })
            .map_err(WindowSurfaceError::RunEnded)??;
            window_stream.retired.push(replaced);
            return Ok(surface);
        }
        let (on_frame, woken) = (Arc::clone(&self.on_frame), window.clone());
        let wake = move || on_frame(&woken);
        let (id, surface) = run_on_streams(&self.host, move |streams, _| {
            attach_stream(streams, sizes, wake)
        })
        .map_err(WindowSurfaceError::RunEnded)??;
        let stream = WindowStream {
            id,
            retired: Vec::new(),
        };
        self.streams.extend([(window.clone(), stream)]);
        Ok(surface)
    }

    fn release(&mut self, window: &HostedWindowKey) -> Result<(), Self::Error> {
        self.fence_waiter.cancel(window);
        let Some(released) = self.streams.remove(window) else {
            return Ok(());
        };
        self.released.push(window.clone());
        run_on_streams(&self.host, move |streams, _| {
            detach_stream(streams, released.id)
        })
        .map_err(WindowSurfaceError::RunEnded)?
    }
}

fn detach_stream(streams: &mut AospStreams, id: StreamId) -> Result<(), WindowSurfaceError> {
    (streams.detach(&id))
        .map(drop)
        .ok_or_else(|| WindowSurfaceError::Stream(lavashell_aosp::Error::FindStream(id)))
}

fn resize_stream(
    streams: &mut AospStreams,
    id: &StreamId,
    sizes: BufferSizes,
) -> Result<(NativeWindow, Global<JObject<'static>>), WindowSurfaceError> {
    let source = (streams.stream(id))
        .map_err(WindowSurfaceError::Stream)?
        .source_mut();
    let replaced = source.native_window().clone();
    source.resize(sizes).map_err(WindowSurfaceError::Stream)?;
    Ok((replaced, java_surface(source)?))
}

fn attach_stream(
    streams: &mut AospStreams,
    sizes: BufferSizes,
    wake: impl Fn() + Send + Sync + 'static,
) -> Result<(StreamId, Global<JObject<'static>>), WindowSurfaceError> {
    let mut source =
        SurfaceStream::new(sizes, StreamFormat::Private).map_err(WindowSurfaceError::Stream)?;
    source.on_frame(wake);
    let surface = java_surface(&source)?;
    Ok((streams.attach(source), surface))
}

fn java_surface(stream: &SurfaceStream) -> Result<Global<JObject<'static>>, WindowSurfaceError> {
    let vm = java_vm().ok_or(WindowSurfaceError::Unavailable)?;
    vm.attach_current_thread(|env| {
        let surface = surface_of_window(env, stream.native_window())
            .map_err(WindowSurfaceError::JavaSurface)?;
        Ok(env.new_global_ref(surface)?)
    })
}

#[derive(Debug)]
pub enum WindowSurfaceError {
    Unavailable,
    RunEnded(RunEnded),
    Sizes(BufferSizesError),
    Stream(lavashell_aosp::Error),
    JavaSurface(JavaObjectError),
    Java(jni::errors::Error),
}

impl From<jni::errors::Error> for WindowSurfaceError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Java(error)
    }
}

impl Display for WindowSurfaceError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the Java VM is not registered yet",
            Self::RunEnded(_) => "the vehicle screen that shows the window has ended",
            Self::Sizes(_) => "the size of a window does not fit the buffers of its stream",
            Self::Stream(_) => "cannot make the stream of a window",
            Self::JavaSurface(_) => "cannot make the Java Surface of the stream of a window",
            Self::Java(_) => "a Java call for the Surface of a window failed",
        })
    }
}

impl StdError for WindowSurfaceError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Unavailable => None,
            Self::RunEnded(error) => Some(error),
            Self::Sizes(error) => Some(error),
            Self::Stream(error) => Some(error),
            Self::JavaSurface(error) => Some(error),
            Self::Java(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub enum WindowStreamCause {
    Stream(lavashell_aosp::Error),
    ProducerFence(io::Error),
}

#[derive(Debug)]
pub struct WindowStreamError {
    pub window: HostedWindowKey,
    pub cause: WindowStreamCause,
}

impl Display for WindowStreamError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self.cause {
            WindowStreamCause::Stream(_) => {
                write!(formatter, "the stream of {} failed", self.window)
            }
            WindowStreamCause::ProducerFence(_) => {
                write!(
                    formatter,
                    "cannot watch the producer fence of {}",
                    self.window
                )
            }
        }
    }
}

impl StdError for WindowStreamError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match &self.cause {
            WindowStreamCause::Stream(error) => Some(error),
            WindowStreamCause::ProducerFence(error) => Some(error),
        }
    }
}
