// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod app;
mod binder;
mod cards;
mod change;
mod manifest;
mod pending;
mod record;
mod track;

pub use app::{
    BindingId, Contract, ListedService, NotAServiceName, PartDeclaration, ServiceName, Version,
};
pub use binder::AppBinder;
pub use cards::{AppCards, CardSizeError, CardWindow, HostedWindow, RequestedSize, WindowId};
pub use change::{BackTaken, CallFailure, Change, TrackOffer};
pub use manifest::{AppPart, DeclaredParts, StartTag, read_declared_parts};
pub use pending::{PendingTracks, TrackArrival};
pub use record::{
    AppTrack, HostedApps, HostedHome, HostingError, Link, OpenAppRefusal, Refusal, TrackFeed,
    WindowTextField,
};
pub use track::{HostedTrack, SentMedia, SentProgress, SentState, SentTrack};
