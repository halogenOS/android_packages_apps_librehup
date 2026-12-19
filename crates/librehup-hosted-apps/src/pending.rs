// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{BindingId, HostedTrack};

#[cfg(test)]
mod tests;

#[derive(Debug, Default)]
pub struct PendingTracks(Mutex<BTreeMap<BindingId, HostedTrack>>);

impl PendingTracks {
    #[must_use]
    pub fn replace(
        self: &Arc<Self>,
        binding: BindingId,
        track: HostedTrack,
    ) -> Option<TrackArrival> {
        let replaced = self.tracks().insert(binding, track);
        replaced.is_none().then(|| TrackArrival {
            binding,
            tracks: Some(Arc::clone(self)),
        })
    }

    fn remove(&self, binding: BindingId) -> Option<HostedTrack> {
        self.tracks().remove(&binding)
    }

    fn tracks(&self) -> MutexGuard<'_, BTreeMap<BindingId, HostedTrack>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug)]
pub struct TrackArrival {
    binding: BindingId,
    tracks: Option<Arc<PendingTracks>>,
}

impl TrackArrival {
    #[must_use]
    pub const fn binding(&self) -> BindingId {
        self.binding
    }

    #[must_use]
    pub fn take(mut self) -> Option<HostedTrack> {
        self.tracks
            .take()
            .and_then(|tracks| tracks.remove(self.binding))
    }
}

impl Drop for TrackArrival {
    fn drop(&mut self) {
        if let Some(tracks) = self.tracks.take() {
            drop(tracks.remove(self.binding));
        }
    }
}
