// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::Sender;

use librehup_permissions::Grant;

use crate::model::{
    AnswerError, Permission, PermissionResponse, PromptAnswer, Rationale, RequestId, StoredRefusal,
};

pub(crate) type AnswerSender = Sender<Result<PermissionResponse, AnswerError>>;

pub(crate) struct Pending<H> {
    pub(crate) host: H,
    pub(crate) expected: BTreeSet<Permission>,
    pub(crate) rationale_before: BTreeSet<Permission>,
    pub(crate) no_longer_asked: BTreeSet<Permission>,
    pub(crate) answers: Option<AnswerSender>,
}

impl<H> Pending<H> {
    pub(crate) fn grant(&self, permission: Permission, answer: PromptAnswer) -> Grant {
        let rationale_before = if self.rationale_before.contains(&permission) {
            Rationale::Shown
        } else {
            Rationale::Hidden
        };
        let stored = if self.no_longer_asked.contains(&permission) {
            StoredRefusal::NoLongerAsked
        } else {
            StoredRefusal::Unknown
        };
        answer.grant(rationale_before, stored)
    }

    pub(crate) fn answer(self, response: Result<PermissionResponse, AnswerError>) {
        if let Some(answers) = self.answers
            && answers.send(response).is_err()
        {
            log::debug!("the asker of a permission request stopped waiting for its answer");
        }
    }
}

pub(crate) struct Tracker<H> {
    pub(crate) next: RequestId,
    pub(crate) pending: BTreeMap<RequestId, Pending<H>>,
}

impl<H> Default for Tracker<H> {
    fn default() -> Self {
        Self {
            next: RequestId::default(),
            pending: BTreeMap::new(),
        }
    }
}

impl<H> Tracker<H> {
    pub(crate) fn insert(
        &mut self,
        pending: Pending<H>,
    ) -> Result<(RequestId, &Pending<H>), TrackError> {
        if pending.expected.is_empty() {
            return Err(TrackError::EmptyRequest);
        }
        for _ in 0..=u16::MAX {
            let id = self.next;
            self.next = self.next.next();
            if self.pending.contains_key(&id) {
                continue;
            }
            return Ok((id, self.pending.entry(id).or_insert(pending)));
        }
        Err(TrackError::RequestIdsExhausted)
    }

    pub(crate) fn remove(&mut self, id: RequestId) -> Option<Pending<H>> {
        self.pending.remove(&id)
    }

    pub(crate) fn forget(&mut self, id: RequestId) {
        self.pending.retain(|pending, _| *pending != id);
    }

    pub(crate) fn fail_shown_on<E>(
        &mut self,
        error: &AnswerError,
        mut is_lost_host: impl FnMut(&H) -> Result<bool, E>,
    ) -> Result<(), E> {
        let mut lost = Vec::new();
        for (id, pending) in &self.pending {
            if is_lost_host(&pending.host)? {
                lost.push(*id);
            }
        }
        for pending in lost.into_iter().filter_map(|id| self.pending.remove(&id)) {
            pending.answer(Err(error.clone()));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TrackError {
    EmptyRequest,
    RequestIdsExhausted,
}
