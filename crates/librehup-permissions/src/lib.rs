// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Grant {
    Granted,
    Denied,
    DeniedNoLongerAsked,
}

impl Grant {
    const fn rank(self) -> u8 {
        match self {
            Self::Granted => 2,
            Self::Denied => 1,
            Self::DeniedNoLongerAsked => 0,
        }
    }

    #[must_use]
    pub const fn weaker(self, other: Self) -> Self {
        if other.rank() < self.rank() {
            other
        } else {
            self
        }
    }

    #[must_use]
    pub fn combined(grants: impl IntoIterator<Item = Self>) -> Self {
        grants.into_iter().fold(Self::Granted, Self::weaker)
    }

    #[must_use]
    pub const fn refusal(self) -> Option<Refusal> {
        match self {
            Self::Granted => None,
            Self::Denied => Some(Refusal::Denied),
            Self::DeniedNoLongerAsked => Some(Refusal::NoLongerAsked),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Denied,
    NoLongerAsked,
}

impl From<Refusal> for Grant {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Denied => Self::Denied,
            Refusal::NoLongerAsked => Self::DeniedNoLongerAsked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Grant;

    #[test]
    fn grants_together_are_the_one_that_lets_the_app_do_least() {
        assert_eq!(
            Grant::combined([Grant::Granted, Grant::Denied]),
            Grant::Denied
        );
        assert_eq!(
            Grant::combined([Grant::Denied, Grant::DeniedNoLongerAsked, Grant::Granted]),
            Grant::DeniedNoLongerAsked
        );
        assert_eq!(
            Grant::combined([Grant::DeniedNoLongerAsked, Grant::Denied]),
            Grant::DeniedNoLongerAsked
        );
        assert_eq!(Grant::combined([]), Grant::Granted);
    }

    #[test]
    fn a_refusal_is_the_grant_it_was_read_from_and_a_granted_permission_has_none() {
        for grant in [Grant::Granted, Grant::Denied, Grant::DeniedNoLongerAsked] {
            assert_eq!(
                grant.refusal().map(Grant::from),
                (grant != Grant::Granted).then_some(grant)
            );
        }
    }
}
