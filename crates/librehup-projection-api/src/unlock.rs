// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum UnlockKey {
    Previous,
    Next,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum UnlockPromptState {
    #[default]
    Inactive,
    Active,
}
