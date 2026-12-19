// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{NodeRef, State};

#[derive(Clone, PartialEq)]
pub(crate) struct OpenedSlot<A> {
    pub app: A,
    pub disc: NodeRef,
}

pub struct TaskbarMenu<A> {
    opened: State<Option<OpenedSlot<A>>>,
}

impl<A> Clone for TaskbarMenu<A> {
    fn clone(&self) -> Self {
        Self {
            opened: self.opened.clone(),
        }
    }
}

impl<A> Default for TaskbarMenu<A> {
    fn default() -> Self {
        Self {
            opened: State::new(None),
        }
    }
}

impl<A: Clone + Eq + 'static> TaskbarMenu<A> {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.opened.peek_with(Option::is_some)
    }

    #[must_use]
    pub fn opened(&self) -> Option<A> {
        self.opened
            .with(|slot| slot.as_ref().map(|slot| slot.app.clone()))
    }

    pub fn close(&self) {
        self.opened.set_if_changed(None);
    }

    pub(crate) fn open_for(&self, app: A, disc: NodeRef) {
        self.opened.set_if_changed(Some(OpenedSlot { app, disc }));
    }

    pub(crate) fn opened_slot(&self) -> Option<OpenedSlot<A>> {
        self.opened.get()
    }
}
