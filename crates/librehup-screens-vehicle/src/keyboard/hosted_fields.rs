// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use lavashell_core::prelude::{SessionId, State, TextSession};
use lavashell_keyboard::{Keyboard, Target};
use librehup_hosted_windows::{FieldId, FieldRequest, ShownField};
use librehup_shell_model::{HostedApp, ShellWindow};

pub type FieldRequests = Box<dyn Fn(ShellWindow<HostedApp>, FieldId, FieldRequest)>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WindowPresence {
    Shown,
    Covered,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
struct TypedField {
    window: ShellWindow<HostedApp>,
    field: FieldId,
}

pub(super) struct HostedFields {
    shown_oldest_first: RefCell<Vec<(ShellWindow<HostedApp>, ShownField)>>,
    typed: Rc<RefCell<Option<TypedField>>>,
    session: State<Option<TextSession>>,
    last_session: Cell<SessionId>,
    opened_session: Cell<Option<SessionId>>,
    requests: Rc<FieldRequests>,
}

impl HostedFields {
    pub(super) fn new(requests: FieldRequests) -> Self {
        Self {
            shown_oldest_first: RefCell::default(),
            typed: Rc::default(),
            session: State::new(None),
            last_session: Cell::new(SessionId::default()),
            opened_session: Cell::new(None),
            requests: Rc::new(requests),
        }
    }

    pub(super) fn target(&self) -> Target {
        let (typed, requests) = (Rc::clone(&self.typed), Rc::clone(&self.requests));
        Target::Host {
            session: self.session.clone(),
            sink: Rc::new(move |command| {
                let typed = typed.borrow().clone();
                if let Some(TypedField { window, field }) = typed {
                    requests(window, field, FieldRequest::Edit(command));
                }
            }),
        }
    }

    pub(super) fn has_session(&self) -> bool {
        self.session.peek_with(Option::is_some)
    }

    pub(super) fn show(&self, window: ShellWindow<HostedApp>, field: Option<ShownField>) {
        let mut shown = self.shown_oldest_first.borrow_mut();
        shown.retain(|(listed, _)| *listed != window);
        shown.extend(field.map(|field| (window, field)));
    }

    pub(super) fn follow(
        &self,
        presence: impl Fn(&ShellWindow<HostedApp>) -> WindowPresence,
        suppressed: bool,
    ) {
        let typed = {
            let mut shown = self.shown_oldest_first.borrow_mut();
            shown.retain(|(window, _)| presence(window) != WindowPresence::Closed);
            let newest_shown = (shown.iter().rev())
                .find(|(window, _)| presence(window) == WindowPresence::Shown)
                .cloned();
            newest_shown.filter(|_| !suppressed)
        };
        let Some((window, field)) = typed else {
            drop(self.typed.take());
            self.session.set_if_changed(None);
            return;
        };
        let following = TypedField {
            window,
            field: field.id,
        };
        let kept = (self.session.peek())
            .filter(|_| self.typed.borrow().as_ref() == Some(&following))
            .map(|session| session.id);
        let id = kept.unwrap_or_else(|| {
            let id = self.last_session.get().next();
            self.last_session.set(id);
            id
        });
        drop(self.typed.replace(Some(following)));
        self.session.set_if_changed(Some(TextSession {
            id,
            presses: field.presses,
            hints: field.hints,
            multiline: field.multiline,
            text: field.text,
            caret_rect: None,
        }));
    }

    pub(super) fn follow_keyboard(&self, keyboard: &Keyboard) {
        let Some(typed) = self.session.peek().map(|session| session.id) else {
            self.opened_session.set(None);
            return;
        };
        if keyboard.session().is_some_and(|shown| shown.id == typed) {
            self.opened_session.set(Some(typed));
        } else if self.opened_session.get() == Some(typed) {
            self.opened_session.set(None);
            let field = self.typed.borrow().clone();
            if let Some(TypedField { window, field }) = field {
                (self.requests)(window, field, FieldRequest::Hide);
            }
        }
    }
}
