// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;

use librehup_shell_model::ActivityName;

#[derive(Clone)]
pub(crate) struct TrampolineCandidate {
    activity: Rc<RefCell<Option<ActivityName>>>,
    on_discard: Rc<dyn Fn(ActivityName)>,
}

impl TrampolineCandidate {
    pub(crate) fn new(on_discard: Box<dyn Fn(ActivityName)>) -> Self {
        Self {
            activity: Rc::new(RefCell::new(None)),
            on_discard: Rc::from(on_discard),
        }
    }

    pub(crate) fn arm(&self, activity: ActivityName) {
        let mut slot = self.activity.borrow_mut();
        if slot.as_ref() == Some(&activity) {
            return;
        }
        let previous = slot.replace(activity);
        drop(slot);
        if let Some(previous) = previous {
            (self.on_discard)(previous);
        }
    }

    pub(crate) fn is_candidate(&self, activity: &ActivityName) -> bool {
        self.activity.borrow().as_ref() == Some(activity)
    }

    pub(crate) fn consume(&self) {
        *self.activity.borrow_mut() = None;
    }

    pub(crate) fn discard(&self) {
        if let Some(activity) = self.activity.borrow_mut().take() {
            (self.on_discard)(activity);
        }
    }

    pub(crate) fn discard_if(&self, predicate: impl FnOnce(&ActivityName) -> bool) {
        let should_discard = self.activity.borrow().as_ref().is_some_and(predicate);
        if should_discard {
            self.discard();
        }
    }
}
