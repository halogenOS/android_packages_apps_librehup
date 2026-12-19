// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;
#[cfg(target_os = "android")]
mod constants;
mod display_slots;
mod inset_strips;
mod touch_pointer;
mod window;

#[cfg(target_os = "android")]
pub use aosp::{
    ActivityCallError, ActivityIcon, ActivityWindows, ActivityWindowsError,
    DisplayActivityForegrounded, DisplayEmptied, FieldReport, ListedActivity, ListingError,
    launchable_activities, observe, observe_fields, observe_foregrounded,
};
pub use display_slots::{ActiveDisplay, ClosePlan, DisplaySlots, OpenPlan, ParkedDisplay};
pub use inset_strips::InsetStrips;
pub use touch_pointer::TouchPointer;
pub use window::ActivityWindow;
