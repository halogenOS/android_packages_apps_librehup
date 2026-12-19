// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_projection_api::UnlockKey;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum UnlockStage {
    #[default]
    WaitingForPrevious,
    OneNextPressed,
    WaitingForNext,
    Unlocked,
    Dismissed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UnlockDotState {
    Inactive,
    Active,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UnlockOutcome {
    Pending,
    Unlocked,
    Dismissed,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct AppUnlockGate {
    stage: UnlockStage,
}

impl AppUnlockGate {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            stage: UnlockStage::WaitingForPrevious,
        }
    }

    #[must_use]
    pub(crate) const fn stage(self) -> UnlockStage {
        self.stage
    }

    #[must_use]
    pub(crate) const fn dots(self) -> (UnlockDotState, UnlockDotState) {
        match self.stage {
            UnlockStage::WaitingForPrevious
            | UnlockStage::OneNextPressed
            | UnlockStage::Dismissed => (UnlockDotState::Inactive, UnlockDotState::Inactive),
            UnlockStage::WaitingForNext => (UnlockDotState::Active, UnlockDotState::Inactive),
            UnlockStage::Unlocked => (UnlockDotState::Active, UnlockDotState::Active),
        }
    }

    pub(crate) fn press(&mut self, key: UnlockKey) -> UnlockOutcome {
        self.stage = match (self.stage, key) {
            (
                UnlockStage::WaitingForPrevious
                | UnlockStage::OneNextPressed
                | UnlockStage::WaitingForNext,
                UnlockKey::Previous,
            ) => UnlockStage::WaitingForNext,
            (UnlockStage::WaitingForPrevious, UnlockKey::Next) => UnlockStage::OneNextPressed,
            (UnlockStage::OneNextPressed, UnlockKey::Next) | (UnlockStage::Dismissed, _) => {
                UnlockStage::Dismissed
            }
            (UnlockStage::WaitingForNext, UnlockKey::Next) | (UnlockStage::Unlocked, _) => {
                UnlockStage::Unlocked
            }
        };
        match self.stage {
            UnlockStage::Unlocked => UnlockOutcome::Unlocked,
            UnlockStage::Dismissed => UnlockOutcome::Dismissed,
            UnlockStage::WaitingForPrevious
            | UnlockStage::OneNextPressed
            | UnlockStage::WaitingForNext => UnlockOutcome::Pending,
        }
    }
}
