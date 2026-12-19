// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionAccess {
    MediaContentControl,
    NotificationListener,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SessionAccessChanged;
