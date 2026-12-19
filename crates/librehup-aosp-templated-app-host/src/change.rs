// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_media_core::Picture;
use librehup_templated_apps::{
    Alert, AlertId, ImageKey, ScreenUpdate, Suggestion, TemplatedAppApiLevel, TemplatedAppId,
    TemplatedAppKind, Toast, Trip,
};

use crate::WireError;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SessionToken(i64);

impl SessionToken {
    #[must_use]
    pub const fn new(token: i64) -> Self {
        Self(token)
    }

    #[must_use]
    pub const fn get(self) -> i64 {
        self.0
    }
}

#[derive(Debug, Default)]
pub(crate) struct SessionTokens(i64);

impl SessionTokens {
    pub(crate) fn take(&mut self) -> SessionToken {
        self.0 = self.0.wrapping_add(1);
        SessionToken(self.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct StartRequestId(i64);

impl StartRequestId {
    #[must_use]
    pub const fn new(request: i64) -> Self {
        Self(request)
    }

    #[must_use]
    pub const fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListedTemplatedApp {
    pub id: TemplatedAppId,
    pub label: String,
    pub icon: Option<ImageKey>,
    pub kinds: Vec<TemplatedAppKind>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionEnd {
    BindingDied,
    NoBinder,
    BindRefused,
    Finished,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartKind {
    Navigate,
    Call,
    OpenSelf,
}

#[derive(Debug)]
pub enum TemplatedAppChange<E> {
    Listed(Vec<ListedTemplatedApp>),
    ListingUnreadable(WireError),
    PackageChanged(String),
    Image {
        key: ImageKey,
        picture: Picture,
    },
    ImagesDropped(Vec<ImageKey>),
    Handshook {
        session: SessionToken,
        api_level: TemplatedAppApiLevel,
    },
    Refused(SessionToken),
    Disconnected(SessionToken),
    Ended {
        session: SessionToken,
        end: SessionEnd,
    },
    Screen {
        session: SessionToken,
        update: Box<ScreenUpdate>,
    },
    NavigationStarted(SessionToken),
    NavigationEnded(SessionToken),
    Trip {
        session: SessionToken,
        trip: Box<Trip>,
    },
    Alert {
        session: SessionToken,
        alert: Alert,
    },
    AlertDismissed {
        session: SessionToken,
        alert: AlertId,
    },
    Toast {
        session: SessionToken,
        toast: Toast,
    },
    ToastEnded(SessionToken),
    Suggestions {
        session: SessionToken,
        suggestions: Vec<Suggestion>,
    },
    MapWanted(SessionToken),
    MapDropped(SessionToken),
    StartRequested {
        session: SessionToken,
        request: StartRequestId,
        kind: StartKind,
    },
    CallFailed {
        session: SessionToken,
        error: E,
    },
    Unreadable {
        session: SessionToken,
        error: WireError,
    },
}
