// SPDX-License-Identifier: GPL-3.0-only
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use librehup_aosp_host::worker_result;

use crate::inbox::Inbox;
use crate::latest::Latest;
use crate::now_playing::{CoverRequest, make};
use crate::platform_covers::PlatformCovers;
use crate::worker::WorkerMessage;
use crate::{InstallError, NowPlayingFailure};

pub(crate) struct CoverThread {
    requests: Arc<Latest<CoverRequest>>,
    _thread: JoinHandle<()>,
}

impl CoverThread {
    pub(crate) fn start(worker: Inbox<WorkerMessage>) -> Result<Self, InstallError> {
        let requests = Arc::new(Latest::new());
        let taken = Arc::clone(&requests);
        let thread = thread::Builder::new()
            .name("covers".to_owned())
            .spawn(move || {
                let made = worker_result(|| {
                    while let Some(request) = taken.take() {
                        worker.post(WorkerMessage::CoverMade(make(&mut PlatformCovers, request)));
                    }
                });
                if made.is_err() {
                    worker.post(WorkerMessage::NowPlayingFailed(
                        NowPlayingFailure::CoversStopped,
                    ));
                }
            })
            .map_err(InstallError::StartCovers)?;
        Ok(Self {
            requests,
            _thread: thread,
        })
    }

    pub(crate) fn request(&self, request: CoverRequest) {
        self.requests.post(request);
    }
}

impl Drop for CoverThread {
    fn drop(&mut self) {
        self.requests.close();
    }
}
