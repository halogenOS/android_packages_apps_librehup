// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod clock;
mod command;
mod driver;
mod error;
mod session;
mod wake;
mod worker;

pub use clock::{Clock, MonotonicClock};
pub use command::{CommandFailure, Commander, Commands, command_channel};
pub use driver::{Driver, DriverEvent, Outcome};
pub use error::{DriveError, IoOperation, IoWorker};
pub use librehup_aap_control::SessionEnd;
pub use librehup_aap_session::{
    Command, CommandError, CommandReply, Event as SessionEvent, Failure, VideoCodec,
};
pub use session::SessionPort;

#[cfg(test)]
mod tests;
