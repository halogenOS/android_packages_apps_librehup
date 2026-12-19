// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::HashMap;

use crate::{Action, Header, Loadable, TemplateIcon};

#[derive(Clone, Debug, PartialEq)]
pub struct MediaPlaybackTemplate {
    pub header: Option<Header>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InCallTemplate {
    pub header: Option<Header>,
    pub caller: Loadable<Caller>,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Caller {
    pub icon: Option<TemplateIcon>,
    pub title: Option<String>,
    pub texts: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum KeypadKey {
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Star,
    Zero,
    Pound,
}

impl KeypadKey {
    pub const ROWS: [[Self; 3]; 4] = [
        [Self::One, Self::Two, Self::Three],
        [Self::Four, Self::Five, Self::Six],
        [Self::Seven, Self::Eight, Self::Nine],
        [Self::Star, Self::Zero, Self::Pound],
    ];

    #[must_use]
    pub const fn symbol(self) -> char {
        match self {
            Self::One => '1',
            Self::Two => '2',
            Self::Three => '3',
            Self::Four => '4',
            Self::Five => '5',
            Self::Six => '6',
            Self::Seven => '7',
            Self::Eight => '8',
            Self::Nine => '9',
            Self::Star => '*',
            Self::Zero => '0',
            Self::Pound => '#',
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TelephoneKeypadTemplate {
    pub header: Option<Header>,
    pub phone_number: String,
    pub primary_action: Option<Action>,
    pub key_texts: HashMap<KeypadKey, String>,
}
