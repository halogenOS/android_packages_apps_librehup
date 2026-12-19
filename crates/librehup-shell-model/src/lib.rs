// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod card;
mod home_app;
mod home_apps;
mod hosted_app;
mod windows;

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::mem;

pub use card::{CardId, CardName, CardNames, ProviderId};
pub use home_app::{HomeApp, IncludedAppKey};
pub use home_apps::{HomeApps, HomeAppsChange, RememberedHomeApps};
pub use hosted_app::{ActivityName, HostedApp};
pub use windows::{
    AppStack, BackAction, CardWindow, Cover, HomeWindow, MAX_PAGES, PageName, PageNumber,
    PageWindow, ShellWindow, WindowError, WindowRequest, WindowState,
};

#[derive(Clone, Debug, Eq, PartialEq)]
struct Card {
    id: CardId,
    content_present: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Shell {
    placements: Vec<Card>,
    removed: Vec<Card>,
}

impl Shell {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// # Errors
    /// Returns an error for a duplicate card or a placement beyond the current order.
    pub fn register_card(
        &mut self,
        id: CardId,
        placement: usize,
        content_present: bool,
    ) -> Result<(), CardError> {
        if self.card(&id).is_some() {
            return Err(CardError::DuplicateCard(id));
        }
        if placement > self.placements.len() {
            return Err(CardError::InvalidPlacement {
                placement,
                placement_count: self.placements.len(),
            });
        }
        self.placements.insert(
            placement,
            Card {
                id,
                content_present,
            },
        );
        Ok(())
    }

    /// # Errors
    /// Returns an error when the card is not registered.
    pub fn set_card_content_present(
        &mut self,
        id: &CardId,
        content_present: bool,
    ) -> Result<(), CardError> {
        let Some(card) = self.card_mut(id) else {
            return Err(CardError::UnknownCard(id.clone()));
        };
        card.content_present = content_present;
        Ok(())
    }

    /// # Errors
    /// Returns an error when the card is unknown or already removed.
    pub fn remove_card(&mut self, id: &CardId) -> Result<(), CardError> {
        let Some(placement) = self.placements.iter().position(|card| &card.id == id) else {
            return if self.removed.iter().any(|card| &card.id == id) {
                Err(CardError::CardAlreadyRemoved(id.clone()))
            } else {
                Err(CardError::UnknownCard(id.clone()))
            };
        };
        let card = self.placements.remove(placement);
        self.removed.push(card);
        Ok(())
    }

    /// # Errors
    /// Returns an error when the card is unknown, not removed, or the placement is invalid.
    pub fn restore_card(&mut self, id: &CardId, placement: usize) -> Result<(), CardError> {
        let Some(removed) = self.removed.iter().position(|card| &card.id == id) else {
            return if self.placements.iter().any(|card| &card.id == id) {
                Err(CardError::CardNotRemoved(id.clone()))
            } else {
                Err(CardError::UnknownCard(id.clone()))
            };
        };
        if placement > self.placements.len() {
            return Err(CardError::InvalidPlacement {
                placement,
                placement_count: self.placements.len(),
            });
        }
        let card = self.removed.remove(removed);
        self.placements.insert(placement, card);
        Ok(())
    }

    pub fn set_cards(&mut self, provider: &ProviderId, names: &CardNames) {
        let of_provider = |card: &Card| card.id.provider() == provider;
        let listed: BTreeSet<&CardName> = names.iter().collect();
        self.removed
            .retain(|card| !of_provider(card) || listed.contains(card.id.name()));
        let removed: BTreeSet<&CardName> = (self.removed.iter())
            .filter(|card| of_provider(card))
            .map(|card| card.id.name())
            .collect();
        let at = (self.placements.iter())
            .position(of_provider)
            .unwrap_or(self.placements.len());
        let (mut kept, mut others): (Vec<Card>, Vec<Card>) = mem::take(&mut self.placements)
            .into_iter()
            .partition(of_provider);
        let cards: Vec<Card> = (names.iter())
            .filter(|name| !removed.contains(name))
            .map(
                |name| match kept.iter().position(|card| card.id.name() == name) {
                    Some(index) => kept.swap_remove(index),
                    None => Card {
                        id: CardId::new(provider.clone(), name.clone()),
                        content_present: true,
                    },
                },
            )
            .collect();
        let after = others.split_off(at);
        self.placements = others.into_iter().chain(cards).chain(after).collect();
    }

    #[must_use]
    pub fn providers(&self) -> BTreeSet<&ProviderId> {
        (self.placements.iter().chain(&self.removed))
            .map(|card| card.id.provider())
            .collect()
    }

    pub fn visible_cards(&self) -> impl Iterator<Item = &CardId> {
        self.placements
            .iter()
            .filter(|card| card.content_present)
            .map(|card| &card.id)
    }

    fn card(&self, id: &CardId) -> Option<&Card> {
        self.placements
            .iter()
            .chain(&self.removed)
            .find(|card| &card.id == id)
    }

    fn card_mut(&mut self, id: &CardId) -> Option<&mut Card> {
        self.placements
            .iter_mut()
            .chain(&mut self.removed)
            .find(|card| &card.id == id)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CardError {
    DuplicateCard(CardId),
    UnknownCard(CardId),
    CardAlreadyRemoved(CardId),
    CardNotRemoved(CardId),
    InvalidPlacement {
        placement: usize,
        placement_count: usize,
    },
    RepeatedName(CardName),
}

impl Display for CardError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateCard(id) => write!(formatter, "card {id} is already registered"),
            Self::UnknownCard(id) => write!(formatter, "card {id} is not registered"),
            Self::CardAlreadyRemoved(id) => write!(formatter, "card {id} is already removed"),
            Self::CardNotRemoved(id) => write!(formatter, "card {id} is not removed"),
            Self::RepeatedName(name) => write!(formatter, "the card name {name} is listed twice"),
            Self::InvalidPlacement {
                placement,
                placement_count,
            } => write!(
                formatter,
                "card placement {placement} is outside 0..={placement_count}"
            ),
        }
    }
}

impl Error for CardError {}
