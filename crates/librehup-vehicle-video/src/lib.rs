// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod display;
mod key_frames;
mod outbox;
mod planner;
mod run_loop;
mod schedule;
mod startup_frame;
mod stream;

pub use display::VehicleDisplay;
pub use outbox::Next;
pub use planner::{RunChange, RunFormat, RunId, RunInput, RunPlanner, RunStart, Unstartable};
pub use run_loop::{
    DrawError, EncodedOutput, Flow, FrameDemand, KeyFrameReason, RunLoop, RunPort, Sent,
};
pub use schedule::{FrameSchedule, TimelineExhausted};
pub use startup_frame::{
    StartupFrameEncoder, StartupFrameOutcome, StartupFrameSink, emit_startup_frame,
};
pub use stream::{StreamError, StreamPlan};
