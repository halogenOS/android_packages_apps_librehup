// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod path;
mod status;
mod surroundings;
mod wait;

pub use path::{Hold, PathResult, WirelessPath};
pub use status::{
    AttemptOutcome, AttemptSnapshot, AudioProfile, ConnectedAudioProfiles, DisplayedAge,
    IdleReason, LastAttempt, LiveStatus, RadioState, RememberedVehicleStatus, VehiclePresence,
    WaitActivity, WaitSummary, WifiStatus,
};
pub use surroundings::{Audio, Link, Surroundings};
pub use wait::{
    ProjectionEnd, StopMode, VehicleWait, WaitAction, WaitEnd, WaitInput, WaitRefusal, WaitShown,
};
