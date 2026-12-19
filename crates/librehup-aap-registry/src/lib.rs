// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod discovery;
mod error;
mod follow;
mod payload;
mod registration;
mod routes;

pub use discovery::Discovery;
pub use error::Error;
pub use follow::{FollowContext, Follower, OpenServices};
pub use payload::{Command, CommandKind, Event, ServiceCommand, ServiceEvent, adapt};
pub use registration::{Registration, Registrations};
pub use routes::{Route, Routes};
