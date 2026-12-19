// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::{Mutex, MutexGuard, PoisonError};

use librehup_hosted_audio::VehicleAudioChannel;

use crate::event::Registration;

#[cfg(test)]
mod tests;

pub(crate) struct LiveRegistrations {
    state: Mutex<State>,
}

struct State {
    next: i64,
    live: Vec<Registration>,
}

impl LiveRegistrations {
    pub(crate) const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                next: 1,
                live: Vec::new(),
            }),
        }
    }

    pub(crate) fn enter(&'static self, channel: VehicleAudioChannel) -> LiveRegistration {
        let mut state = self.state();
        let number = state.next;
        state.next += 1;
        let registration = Registration::new(number, channel);
        state.live.push(registration);
        LiveRegistration {
            registrations: self,
            registration,
            ended: false,
        }
    }

    pub(crate) fn find(&self, number: i64) -> Option<Registration> {
        self.state()
            .live
            .iter()
            .copied()
            .find(|registration| registration.number() == number)
    }

    fn remove(&self, registration: Registration) -> i64 {
        let mut state = self.state();
        state.live.retain(|live| *live != registration);
        state
            .live
            .first()
            .copied()
            .map_or(state.next, Registration::number)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) struct LiveRegistration {
    registrations: &'static LiveRegistrations,
    registration: Registration,
    ended: bool,
}

impl LiveRegistration {
    pub(crate) const fn registration(&self) -> Registration {
        self.registration
    }

    pub(crate) fn end(&mut self) -> i64 {
        self.ended = true;
        self.registrations.remove(self.registration)
    }
}

impl Drop for LiveRegistration {
    fn drop(&mut self) {
        if !self.ended {
            let ended_below = self.registrations.remove(self.registration);
            debug_assert!(ended_below >= 1);
        }
    }
}
