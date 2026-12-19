// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;

use librehup_aap_driver::{DriverEvent, SessionEnd, SessionEvent};
use librehup_aap_input::{Event as InputEvent, Key, KeyEvent};
use librehup_aap_media::{VideoCodec, VideoEvent, Writability};
use librehup_projection_api::{PixelSize, ShellKey, VehicleTouch, VehicleVideo, VehicleVideoError};

use crate::display::VehicleDisplay;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RunId(u64);

impl RunId {
    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RunFormat {
    pub codec: VideoCodec,
    pub frame: PixelSize,
    pub frames_per_second: NonZeroU32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunStart {
    pub run: RunId,
    pub format: RunFormat,
    pub video: VehicleVideo,
    pub writability: Writability,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunInput {
    Video(VehicleVideo),
    Writability(Writability),
    Touch(VehicleTouch),
    Key(ShellKey),
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunChange {
    Start(RunStart),
    Stop,
    Forward(RunInput),
    CannotStart(Unstartable),
}

#[derive(Clone, Debug, PartialEq)]
struct Plan {
    format: RunFormat,
    video: VehicleVideo,
}

#[derive(Clone, Debug, PartialEq)]
enum Run {
    Idle,
    Running {
        run: RunId,
        format: RunFormat,
        video: VehicleVideo,
    },
    CannotStart(Unstartable),
}

pub struct RunPlanner {
    codec: Option<VideoCodec>,
    display: Option<Result<VehicleDisplay, VehicleVideoError>>,
    writability: Writability,
    session_ended: bool,
    run: Run,
    next_run: RunId,
}

impl RunPlanner {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            codec: None,
            display: None,
            writability: Writability::Stopped,
            session_ended: false,
            run: Run::Idle,
            next_run: RunId(0),
        }
    }

    pub fn follow(&mut self, event: &DriverEvent) -> Vec<RunChange> {
        match event {
            DriverEvent::VideoCodec(codec) => self.follow_codec(*codec),
            DriverEvent::Session(event) => self.follow_session(event),
        }
    }

    fn follow_session(&mut self, event: &SessionEvent) -> Vec<RunChange> {
        if let Some(event) = event.get::<VideoEvent>() {
            return self.follow_video(event);
        }
        if let Some(event) = event.get::<InputEvent>() {
            return self.follow_input(event);
        }
        if event.get::<SessionEnd>().is_some() {
            return self.follow_session_end();
        }
        Vec::new()
    }

    fn follow_video(&mut self, event: &VideoEvent) -> Vec<RunChange> {
        match event {
            VideoEvent::DisplayChanged(display) => {
                self.follow_display(VehicleDisplay::from_wire(display))
            }
            VideoEvent::WritabilityChanged(writability) => self.follow_writability(*writability),
            VideoEvent::OpenRefused
            | VideoEvent::FocusReported { .. }
            | VideoEvent::FramesAcknowledged(_)
            | VideoEvent::UiConfigUpdateRejected(_)
            | VideoEvent::PacketNotSent(_) => Vec::new(),
        }
    }

    fn follow_input(&mut self, event: &InputEvent) -> Vec<RunChange> {
        match event {
            InputEvent::Pointer(pointer) => {
                self.follow_touch(librehup_aap_input::vehicle_touch(*pointer))
            }
            InputEvent::Key(key) => self.follow_key(*key),
            InputEvent::Ready | InputEvent::Disabled(_) | InputEvent::TouchDropped(_) => Vec::new(),
        }
    }

    pub fn follow_codec(&mut self, codec: VideoCodec) -> Vec<RunChange> {
        if self.codec.replace(codec) == Some(codec) {
            return Vec::new();
        }
        self.reconcile()
    }

    pub fn follow_display(
        &mut self,
        display: Result<VehicleDisplay, VehicleVideoError>,
    ) -> Vec<RunChange> {
        self.display = Some(display);
        self.reconcile()
    }

    pub fn follow_writability(&mut self, writability: Writability) -> Vec<RunChange> {
        self.writability = writability;
        let changes = self.reconcile();
        if changes.is_empty() && matches!(self.run, Run::Running { .. }) {
            return vec![RunChange::Forward(RunInput::Writability(writability))];
        }
        changes
    }

    #[must_use]
    pub fn follow_touch(&self, touch: VehicleTouch) -> Vec<RunChange> {
        match self.run {
            Run::Running { .. } => vec![RunChange::Forward(RunInput::Touch(touch))],
            Run::Idle | Run::CannotStart(_) => Vec::new(),
        }
    }

    #[must_use]
    pub fn follow_key(&self, key: KeyEvent) -> Vec<RunChange> {
        let Some(key) = key.released_key().and_then(shell_key) else {
            return Vec::new();
        };
        match self.run {
            Run::Running { .. } => vec![RunChange::Forward(RunInput::Key(key))],
            Run::Idle | Run::CannotStart(_) => Vec::new(),
        }
    }

    pub fn follow_session_end(&mut self) -> Vec<RunChange> {
        self.session_ended = true;
        self.writability = Writability::Stopped;
        self.reconcile()
    }

    #[must_use]
    pub fn display(&self) -> Option<VehicleDisplay> {
        self.display.clone()?.ok()
    }

    pub fn run_failed(&mut self, run: RunId) -> bool {
        let current = matches!(self.run, Run::Running { run: running, .. } if running == run);
        if current {
            self.run = Run::Idle;
        }
        current
    }

    fn reconcile(&mut self) -> Vec<RunChange> {
        let keep_alive = !self.session_ended
            && (self.writability != Writability::Stopped
                || matches!(self.run, Run::Running { .. }));
        let wanted = keep_alive.then(|| self.plan());
        let mut changes = Vec::new();
        if let Run::Running { format, .. } = &self.run
            && !matches!(&wanted, Some(Ok(plan)) if plan.format == *format)
        {
            self.run = Run::Idle;
            changes.push(RunChange::Stop);
        }
        match wanted {
            None => self.run = Run::Idle,
            Some(Ok(plan)) => match &mut self.run {
                Run::Running { video, .. } => {
                    if *video != plan.video {
                        video.clone_from(&plan.video);
                        changes.push(RunChange::Forward(RunInput::Video(plan.video)));
                    }
                }
                Run::Idle | Run::CannotStart(_) if self.writability != Writability::Stopped => {
                    changes.push(self.start(plan));
                }
                Run::Idle | Run::CannotStart(_) => {}
            },
            Some(Err(reason)) => {
                if self.writability == Writability::Stopped {
                    self.run = Run::Idle;
                } else if self.run != Run::CannotStart(reason) {
                    self.run = Run::CannotStart(reason);
                    changes.push(RunChange::CannotStart(reason));
                }
            }
        }
        changes
    }

    fn start(&mut self, plan: Plan) -> RunChange {
        let run = self.next_run;
        self.next_run = run.next();
        self.run = Run::Running {
            run,
            format: plan.format,
            video: plan.video.clone(),
        };
        RunChange::Start(RunStart {
            run,
            format: plan.format,
            video: plan.video,
            writability: self.writability,
        })
    }

    fn plan(&self) -> Result<Plan, Unstartable> {
        let codec = self.codec.ok_or(Unstartable::NoCodec)?;
        let display = self
            .display
            .clone()
            .ok_or(Unstartable::NoDisplay)?
            .map_err(Unstartable::Display)?;
        Ok(Plan {
            format: RunFormat {
                codec,
                frame: display.video.frame(),
                frames_per_second: display.frames_per_second,
            },
            video: display.video,
        })
    }
}

impl Default for RunPlanner {
    fn default() -> Self {
        Self::new()
    }
}

const fn shell_key(key: Key) -> Option<ShellKey> {
    match key {
        Key::Back => Some(ShellKey::Back),
        Key::NowPlaying => Some(ShellKey::NowPlaying),
        Key::Media(_) | Key::Other(_) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unstartable {
    NoCodec,
    NoDisplay,
    Display(VehicleVideoError),
}

impl Display for Unstartable {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoCodec => {
                formatter.write_str("video can be sent to the vehicle before a codec is chosen")
            }
            Self::NoDisplay => formatter
                .write_str("video can be sent to the vehicle before it describes its display"),
            Self::Display(_) => {
                formatter.write_str("the display that the vehicle describes is unusable")
            }
        }
    }
}

impl StdError for Unstartable {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Display(error) => Some(error),
            Self::NoCodec | Self::NoDisplay => None,
        }
    }
}
