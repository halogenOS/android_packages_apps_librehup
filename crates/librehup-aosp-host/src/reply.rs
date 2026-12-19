// SPDX-License-Identifier: GPL-3.0-only
use std::sync::mpsc::{self, RecvError, SyncSender};

pub struct Reply<T>(SyncSender<T>);

impl<T> Reply<T> {
    pub fn send(self, value: T) {
        let _gone_caller_reads_nothing = self.0.send(value);
    }
}

/// # Errors
/// Returns an error when the request is dropped without a reply.
pub fn ask<T, M>(
    post: impl FnOnce(M),
    request: impl FnOnce(Reply<T>) -> M,
) -> Result<T, RecvError> {
    let (reply, replied) = mpsc::sync_channel(1);
    post(request(Reply(reply)));
    replied.recv()
}
