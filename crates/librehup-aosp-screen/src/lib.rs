// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

mod bounded_join;
#[cfg(target_os = "android")]
mod clock;
#[cfg(target_os = "android")]
mod constants;
#[cfg(any(target_os = "android", test))]
mod every_frame;
#[cfg(target_os = "android")]
mod facts;
#[cfg(any(target_os = "android", test))]
mod measurement;
#[cfg(any(target_os = "android", test))]
mod screen_cache;
#[cfg(any(target_os = "android", test))]
mod screen_messages;
#[cfg(any(target_os = "android", test))]
mod screen_name;
#[cfg(target_os = "android")]
mod screen_run;
#[cfg(target_os = "android")]
mod system_colors;
#[cfg(target_os = "android")]
mod system_look;
#[cfg(target_os = "android")]
mod window;

pub use bounded_join::{BoundedThread, JoinOutcome, spawn_bounded};
#[cfg(target_os = "android")]
pub use clock::{ClockError, ClockReading, local_clock, local_time_of_day};
#[cfg(target_os = "android")]
pub use every_frame::draw_every_frame;
#[cfg(target_os = "android")]
pub use facts::{ContextFacts, FactsError, FontScale, read_context_facts, read_language};
#[cfg(target_os = "android")]
pub use screen_messages::{MessagesHandoff, ScreenMessages, SendError as ScreenSendError};
#[cfg(target_os = "android")]
pub use screen_name::ScreenName;
#[cfg(target_os = "android")]
pub use screen_run::{ScreenFinish, ScreenRun, ScreenRunError};
#[cfg(target_os = "android")]
pub use system_colors::{read_dark_roles, read_system_palettes};
#[cfg(target_os = "android")]
pub use system_look::{
    SystemLookChange, SystemLookWatch, ThemedIconsReadError, observe as observe_system_look,
};
#[cfg(target_os = "android")]
pub use window::{WindowRunError, remove_stale_screen_cache, run_in_window};
