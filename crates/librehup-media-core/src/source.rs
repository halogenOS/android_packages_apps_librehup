// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::Picture;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PackageName(String);

impl PackageName {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceApp {
    pub package: PackageName,
    pub label: String,
    pub icon: Option<Picture>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FollowerId(i64);

impl FollowerId {
    #[must_use]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }

    #[must_use]
    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct MediaSessionId {
    follower: FollowerId,
    number: i64,
}

impl MediaSessionId {
    #[must_use]
    pub const fn new(follower: FollowerId, number: i64) -> Self {
        Self { follower, number }
    }

    #[must_use]
    pub const fn follower(self) -> FollowerId {
        self.follower
    }

    #[must_use]
    pub const fn number(self) -> i64 {
        self.number
    }
}
