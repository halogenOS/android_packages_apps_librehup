// SPDX-License-Identifier: GPL-3.0-only
use crate::aosp::AccessoryOutcome;

#[derive(Default)]
pub(crate) struct AccessoryStore {
    outcome: Option<AccessoryOutcome>,
    observer: Option<Box<dyn FnMut(AccessoryOutcome) + Send>>,
}

impl AccessoryStore {
    pub(crate) fn replace(&mut self, outcome: AccessoryOutcome) {
        if let Some(observer) = &mut self.observer {
            observer(outcome);
        } else {
            self.outcome = Some(outcome);
        }
    }

    pub(crate) fn take(&mut self) -> Option<AccessoryOutcome> {
        self.outcome.take()
    }

    pub(crate) fn subscribe(&mut self, observer: Box<dyn FnMut(AccessoryOutcome) + Send>) {
        self.observer = Some(observer);
        if let Some(outcome) = self.outcome.take()
            && let Some(observer) = &mut self.observer
        {
            observer(outcome);
        }
    }
}
