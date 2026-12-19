// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Debug, Display, Formatter};
use std::time::Duration;

use librehup_aap_media::{VideoCommand, Writability};

use crate::key_frames::KeyFrames;
use crate::outbox::{Next, VideoOutbox};
use crate::schedule::{FrameSchedule, TimelineExhausted};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameDemand {
    Wanted,
    Idle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeyFrameReason {
    Resume,
    Periodic,
}

pub trait RunPort {
    type Error;

    /// # Errors
    /// Returns the platform failure to send.
    fn send(&mut self, command: VideoCommand) -> Result<Sent, Self::Error>;

    /// # Errors
    /// Returns the platform failure to draw.
    fn draw(&mut self, at: Duration) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the platform failure to ask.
    fn request_key_frame(&mut self, reason: KeyFrameReason) -> Result<(), Self::Error>;

    fn request_redraw(&mut self);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sent {
    Writability(Writability),
    SessionEnded,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Flow {
    Continue,
    Finish,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EncodedOutput {
    pub command: VideoCommand,
    pub key_frame: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EncoderState {
    Available,
    Lost,
}

pub struct RunLoop {
    schedule: FrameSchedule,
    outbox: VideoOutbox,
    key_frames: KeyFrames,
    codec_configuration: Option<Vec<u8>>,
    stopped: bool,
    encoder: EncoderState,
    resume_key_frame: bool,
    resume_draw: bool,
    frame_demand: FrameDemand,
}

impl RunLoop {
    #[must_use]
    pub const fn new(
        schedule: FrameSchedule,
        writability: Writability,
        key_frame_interval: Duration,
    ) -> Self {
        Self {
            schedule,
            outbox: VideoOutbox::new(writability),
            key_frames: KeyFrames::new(key_frame_interval),
            codec_configuration: None,
            stopped: matches!(writability, Writability::Stopped),
            encoder: EncoderState::Available,
            resume_key_frame: false,
            resume_draw: false,
            frame_demand: FrameDemand::Wanted,
        }
    }

    pub fn encoder_lost(&mut self) {
        self.encoder = EncoderState::Lost;
        self.outbox.clear();
        self.codec_configuration = None;
        self.resume_key_frame = false;
        self.resume_draw = false;
    }

    pub const fn encoder_restored(&mut self) {
        self.encoder = EncoderState::Available;
        if !self.stopped {
            self.resume_draw = true;
        }
    }

    pub const fn set_frame_demand(&mut self, demand: FrameDemand) {
        self.frame_demand = demand;
    }

    #[must_use]
    pub const fn frame_demand(&self) -> FrameDemand {
        self.frame_demand
    }

    pub fn seed_startup_output(&mut self, pending: Vec<EncodedOutput>) {
        if !self.stopped {
            for output in pending {
                self.outbox.push_encoded(output.command);
            }
        }
    }

    pub fn set_writability(&mut self, writability: Writability) {
        if matches!(writability, Writability::Stopped) {
            self.stopped = true;
            self.resume_key_frame = false;
            self.resume_draw = false;
            self.outbox.clear();
        } else if self.stopped {
            self.stopped = false;
            self.outbox.clear();
            if self.encoder == EncoderState::Available {
                self.resume_key_frame = true;
                self.resume_draw = true;
                if let Some(bytes) = self.codec_configuration.clone() {
                    self.outbox.push_front_if_missing_configuration(bytes);
                }
            }
        }
        self.outbox.set_writability(writability);
    }

    /// # Errors
    /// Returns an error when the timeline has run out of frames.
    pub fn next(&self, elapsed: Duration) -> Result<Next, TimelineExhausted> {
        if self.encoder != EncoderState::Available || self.frame_demand == FrameDemand::Idle {
            return Ok(Next::WaitForMessage);
        }
        if self.outbox.may_draw() && self.resume_draw {
            return Ok(Next::DrawNow);
        }
        Next::after(elapsed, &self.schedule, &self.outbox)
    }

    /// # Errors
    /// Returns the platform failure to ask for the key frame.
    pub fn encoded<P: RunPort>(
        &mut self,
        output: EncodedOutput,
        port: &mut P,
    ) -> Result<(), P::Error> {
        match &output.command {
            VideoCommand::CodecConfiguration { bytes } => {
                self.codec_configuration = Some(bytes.clone());
            }
            VideoCommand::Frame { timestamp, .. } => {
                if self.key_frames.request_after(*timestamp, output.key_frame) {
                    port.request_key_frame(KeyFrameReason::Periodic)?;
                }
                if self.stopped {
                    return Ok(());
                }
            }
        }
        self.outbox.push_encoded(output.command);
        Ok(())
    }

    /// # Errors
    /// Returns the platform failure to send.
    pub fn deliver<P: RunPort>(&mut self, port: &mut P) -> Result<Flow, P::Error> {
        if self.resume_key_frame && !self.stopped && self.encoder == EncoderState::Available {
            self.resume_key_frame = false;
            port.request_key_frame(KeyFrameReason::Resume)?;
            port.request_redraw();
        }
        while let Some(command) = self.outbox.pop_deliverable() {
            match port.send(command)? {
                Sent::Writability(writability) => self.set_writability(writability),
                Sent::SessionEnded => return Ok(Flow::Finish),
            }
        }
        Ok(Flow::Continue)
    }

    /// # Errors
    /// Returns an error when the timeline has run out of frames or the platform fails to draw.
    pub fn draw<P: RunPort>(
        &mut self,
        elapsed: Duration,
        port: &mut P,
    ) -> Result<(), DrawError<P::Error>> {
        let at = self
            .schedule
            .begin_frame(elapsed)
            .map_err(DrawError::Timeline)?;
        self.resume_draw = false;
        port.draw(at).map_err(DrawError::Port)
    }
}

#[derive(Debug)]
pub enum DrawError<E> {
    Timeline(TimelineExhausted),
    Port(E),
}

impl<E> Display for DrawError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timeline(_) => {
                formatter.write_str("cannot schedule a frame of the vehicle video")
            }
            Self::Port(_) => formatter.write_str("cannot draw a frame of the vehicle video"),
        }
    }
}

impl<E: StdError + 'static> StdError for DrawError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Timeline(error) => Some(error),
            Self::Port(error) => Some(error),
        }
    }
}
