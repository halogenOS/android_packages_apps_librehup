// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ConnectionSecuritySettings {
    pub require_unlock: bool,
    pub relock_when_set_down: bool,
}

impl Default for ConnectionSecuritySettings {
    fn default() -> Self {
        Self {
            require_unlock: false,
            relock_when_set_down: true,
        }
    }
}

impl ConnectionSecuritySettings {
    pub const FAIL_CLOSED: Self = Self {
        require_unlock: true,
        relock_when_set_down: false,
    };

    #[must_use]
    pub const fn new(require_unlock: bool, relock_when_set_down: bool) -> Self {
        Self {
            require_unlock,
            relock_when_set_down,
        }
    }

    #[must_use]
    pub const fn with_require_unlock(self, require_unlock: bool) -> Self {
        Self {
            require_unlock,
            ..self
        }
    }

    #[must_use]
    pub const fn with_relock_when_set_down(self, relock_when_set_down: bool) -> Self {
        Self {
            relock_when_set_down,
            ..self
        }
    }

    #[must_use]
    pub const fn effective_relock_when_set_down(self) -> bool {
        self.require_unlock && self.relock_when_set_down
    }

    #[must_use]
    pub const fn strictest(self, other: Self) -> Self {
        Self {
            require_unlock: self.require_unlock || other.require_unlock,
            relock_when_set_down: self.relock_when_set_down || other.relock_when_set_down,
        }
    }
}
