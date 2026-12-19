// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use librehup_shell_model::CardId;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CardsOnHome(BTreeSet<CardId>);

impl CardsOnHome {
    #[must_use]
    pub fn shows(&self, card: &CardId) -> bool {
        self.0.contains(card)
    }

    #[must_use]
    pub fn toggled(&self, card: &CardId) -> Self {
        let switched = BTreeSet::from([card.clone()]);
        Self(self.0.symmetric_difference(&switched).cloned().collect())
    }

    pub fn iter(&self) -> impl Iterator<Item = &CardId> {
        self.0.iter()
    }
}

impl FromIterator<CardId> for CardsOnHome {
    fn from_iter<I: IntoIterator<Item = CardId>>(cards: I) -> Self {
        Self(cards.into_iter().collect())
    }
}
