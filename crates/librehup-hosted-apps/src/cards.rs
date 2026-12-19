// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::mem;

use std::num::TryFromIntError;

use librehup_shell_model::{CardName, CardNames, PageNumber};

use crate::BindingId;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WindowId(i32);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct HostedWindow {
    pub binding: BindingId,
    pub window: WindowId,
}

impl WindowId {
    #[must_use]
    pub const fn new(value: i32) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn as_i32(self) -> i32 {
        self.0
    }

    pub(crate) const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }

    /// # Errors
    /// Returns an error for a page that no window of a hosted app has as its number.
    pub fn of_page(page: PageNumber) -> Result<Self, TryFromIntError> {
        i32::try_from(page.get()).map(Self)
    }
}

impl From<WindowId> for PageNumber {
    fn from(window: WindowId) -> Self {
        Self::new(i64::from(window.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RequestedSize {
    width: f32,
    height: f32,
}

impl RequestedSize {
    /// # Errors
    /// Returns an error when `width` or `height` is not a finite number above zero.
    pub fn new(width: f32, height: f32) -> Result<Self, CardSizeError> {
        let valid = |side: f32| side.is_finite() && side > 0.0;
        if valid(width) && valid(height) {
            Ok(Self { width, height })
        } else {
            Err(CardSizeError { width, height })
        }
    }

    #[must_use]
    pub const fn width(self) -> f32 {
        self.width
    }

    #[must_use]
    pub const fn height(self) -> f32 {
        self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardSizeError {
    pub width: f32,
    pub height: f32,
}

impl Display for CardSizeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let Self { width, height } = self;
        write!(
            formatter,
            "the card size {width} x {height} dp is not valid"
        )
    }
}

impl Error for CardSizeError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardWindow {
    pub window: WindowId,
    pub size: Option<RequestedSize>,
}

#[derive(Debug, Default)]
pub struct AppCards {
    names: CardNames,
    windows: BTreeMap<CardName, CardWindow>,
}

impl AppCards {
    pub fn iter(&self) -> impl Iterator<Item = (&CardName, &CardWindow)> {
        (self.names.iter()).filter_map(|name| self.windows.get_key_value(name))
    }

    #[must_use]
    pub const fn names(&self) -> &CardNames {
        &self.names
    }

    pub(crate) fn list(&mut self, names: CardNames, last_window: &mut WindowId) {
        let mut earlier = mem::take(&mut self.windows);
        for name in names.iter() {
            let window = earlier.remove(name).unwrap_or_else(|| {
                *last_window = last_window.next();
                CardWindow {
                    window: *last_window,
                    size: None,
                }
            });
            let _names_are_listed_once = self.windows.insert(name.clone(), window);
        }
        self.names = names;
    }

    pub(crate) fn name_of(&self, window: WindowId) -> Option<&CardName> {
        (self.windows.iter())
            .find(|(_, card)| card.window == window)
            .map(|(name, _)| name)
    }

    pub(crate) fn request_size(&mut self, window: WindowId, size: RequestedSize) {
        let shown = self.windows.values_mut().find(|card| card.window == window);
        if let Some(card) = shown {
            card.size = Some(size);
        }
    }
}
