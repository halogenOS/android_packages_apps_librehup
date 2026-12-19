// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_windows::ShownField;
use librehup_media_core::{FollowerId, MediaSessionId};
use librehup_shell_model::CardName;

use crate::{BindingId, ListedService, TrackArrival, Version, WindowId};

#[derive(Debug)]
pub enum Change<E> {
    Listed(Vec<ListedService<E>>),
    PackageChanged(String),
    Connected {
        binding: BindingId,
        version: Version,
    },
    Attached {
        binding: BindingId,
        track: TrackOffer,
    },
    Disconnected(BindingId),
    Died(BindingId),
    NoBinder(BindingId),
    BindDenied(BindingId),
    CallFailed {
        binding: BindingId,
        failure: CallFailure<E>,
    },
    Track(TrackArrival),
    SessionHanded {
        binding: BindingId,
        session: MediaSessionId,
    },
    SessionWithdrawn {
        binding: BindingId,
        follower: FollowerId,
    },
    Cards {
        binding: BindingId,
        names: Vec<CardName>,
    },
    CardSize {
        binding: BindingId,
        window: WindowId,
        width: f32,
        height: f32,
    },
    OpenApp {
        binding: BindingId,
        app: String,
    },
    OpenPage {
        binding: BindingId,
        window: WindowId,
        page: String,
    },
    ShowLauncher(BindingId),
    RequestClose {
        binding: BindingId,
        window: WindowId,
    },
    HandlesBack {
        binding: BindingId,
        window: WindowId,
        handles: bool,
    },
    Passthrough {
        binding: BindingId,
        window: WindowId,
        passthrough: bool,
    },
    BackAnswered {
        binding: BindingId,
        window: WindowId,
        taken: BackTaken,
    },
    TextField {
        binding: BindingId,
        window: WindowId,
        field: Option<ShownField>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackTaken {
    ByApp,
    Declined,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackOffer {
    Offered,
    NotOffered,
}

#[derive(Debug)]
pub enum CallFailure<E> {
    ProcessGone,
    Threw(E),
}
