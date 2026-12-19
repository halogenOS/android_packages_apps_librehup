// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use lavashell_core::prelude::{Dp, Size, Ui};
use librehup_screens_theme::{PartLook, VehicleTheme};
use librehup_shell_model::{CardId, HostedApp, ShellWindow};

use crate::FixedFrame;

pub trait CardContent {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme);

    fn look(&self) -> PartLook {
        PartLook::Vehicle
    }

    fn preferred_width(&self) -> Option<Dp> {
        None
    }
}

pub trait FixedCardContent {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme, frame: &FixedFrame);
}

#[derive(Clone)]
pub enum ShownContent {
    AsLargeAsContent(Rc<dyn CardContent>),
    Fixed {
        requested: Option<Size>,
        content: Rc<dyn FixedCardContent>,
    },
}

#[derive(Clone, Default)]
pub struct CardContents(HashMap<CardId, ShownContent>);

impl CardContents {
    #[must_use]
    pub fn get(&self, card: &CardId) -> Option<&ShownContent> {
        self.0.get(card)
    }
}

impl FromIterator<(CardId, ShownContent)> for CardContents {
    fn from_iter<I: IntoIterator<Item = (CardId, ShownContent)>>(contents: I) -> Self {
        Self(contents.into_iter().collect())
    }
}

impl Extend<(CardId, ShownContent)> for CardContents {
    fn extend<I: IntoIterator<Item = (CardId, ShownContent)>>(&mut self, contents: I) {
        self.0.extend(contents);
    }
}

#[derive(Clone, Default)]
pub struct WindowContents(BTreeMap<ShellWindow<HostedApp>, Rc<dyn FixedCardContent>>);

impl WindowContents {
    #[must_use]
    pub fn get(&self, window: &ShellWindow<HostedApp>) -> Option<&Rc<dyn FixedCardContent>> {
        self.0.get(window)
    }
}

impl FromIterator<(ShellWindow<HostedApp>, Rc<dyn FixedCardContent>)> for WindowContents {
    fn from_iter<I: IntoIterator<Item = (ShellWindow<HostedApp>, Rc<dyn FixedCardContent>)>>(
        contents: I,
    ) -> Self {
        Self(contents.into_iter().collect())
    }
}
