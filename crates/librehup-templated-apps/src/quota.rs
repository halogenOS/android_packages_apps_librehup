// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{Display, Formatter};

use crate::{ScreenId, Template, TemplateKind};

pub const TEMPLATES_PER_TASK: u8 = 5;

#[derive(Clone, Debug, PartialEq)]
struct TaskStep {
    id: ScreenId,
    kind: TemplateKind,
    counted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TemplateTask {
    steps: Vec<TaskStep>,
}

impl TemplateTask {
    #[must_use]
    pub const fn new() -> Self {
        Self { steps: Vec::new() }
    }

    pub fn restart(&mut self) {
        self.steps.clear();
    }

    #[must_use]
    pub fn step(&self) -> u8 {
        (self.steps.iter())
            .filter(|step| step.counted)
            .fold(0, |count: u8, _| count.saturating_add(1))
    }

    /// # Errors
    /// Returns an error when the task has no room for the template, or when the app went back to
    /// a screen with a template of another kind than that screen showed.
    pub fn take(
        &mut self,
        shown: Option<&Template>,
        id: &ScreenId,
        template: &Template,
    ) -> Result<u8, QuotaError> {
        let kind = template.kind();
        if let Some(earlier) = self.steps.iter().position(|step| step.id == *id) {
            let expected = self.steps[earlier].kind;
            if expected != kind {
                return Err(QuotaError::BackToOtherKind {
                    expected,
                    sent: kind,
                });
            }
            self.steps.truncate(earlier + 1);
            return Ok(self.step());
        }
        if let (Some(shown), Some(last)) = (shown, self.steps.last_mut())
            && template.is_refresh_of(shown)
        {
            last.id = id.clone();
            return Ok(self.step());
        }
        if kind.starts_task() {
            self.steps.clear();
        }
        let counted = kind.counts_against_quota();
        let step = self.step();
        if counted && step >= TEMPLATES_PER_TASK {
            return Err(QuotaError::Exhausted(kind));
        }
        if counted && step + 1 == TEMPLATES_PER_TASK && !kind.may_end_task() {
            return Err(QuotaError::LastStepOfWrongKind(kind));
        }
        self.steps.push(TaskStep {
            id: id.clone(),
            kind,
            counted,
        });
        Ok(self.step())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuotaError {
    Exhausted(TemplateKind),
    LastStepOfWrongKind(TemplateKind),
    BackToOtherKind {
        expected: TemplateKind,
        sent: TemplateKind,
    },
}

impl Display for QuotaError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exhausted(kind) => write!(
                formatter,
                "the app sent a {kind:?} template after the {TEMPLATES_PER_TASK} templates of its task"
            ),
            Self::LastStepOfWrongKind(kind) => write!(
                formatter,
                "the app sent a {kind:?} template as the last template of its task, which must be a navigation, pane or message template"
            ),
            Self::BackToOtherKind { expected, sent } => write!(
                formatter,
                "the app went back to a screen that showed a {expected:?} template with a {sent:?} template"
            ),
        }
    }
}

impl Error for QuotaError {}
