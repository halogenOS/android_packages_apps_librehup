// SPDX-License-Identifier: GPL-3.0-only
mod abilities;
#[cfg(target_os = "android")]
mod aosp;
#[cfg(target_os = "android")]
mod constants;
mod model;
mod no_longer_asked;
mod session_access;
#[cfg(test)]
mod tests;
#[cfg(any(target_os = "android", test))]
mod tracker;

pub use abilities::Abilities;
#[cfg(target_os = "android")]
pub use aosp::{
    AskError, AskOnError, RequestError, ask_on, ask_on_launcher, current_abilities,
    current_answers, current_grants, current_session_access, missing_grants, no_longer_asked,
    observe_session_access, show_permission_prompt,
};
pub use model::{AnswerError, Permission, PermissionResponse, RequestId};
pub use no_longer_asked::NoLongerAskedStore;
pub use session_access::{SessionAccess, SessionAccessChanged};
