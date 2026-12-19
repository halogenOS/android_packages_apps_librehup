// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{Display, Formatter};
use std::iter;

use crate::CardId;

pub const MAX_PAGES: usize = 8;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PageNumber(i64);

impl PageNumber {
    #[must_use]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PageName(String);

impl PageName {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ShellWindow<A> {
    Home(A),
    Card(CardId),
    Page { app: A, page: PageNumber },
}

impl<A> ShellWindow<A> {
    pub fn map_app<B>(self, map: impl FnOnce(A) -> B) -> ShellWindow<B> {
        match self {
            Self::Home(app) => ShellWindow::Home(map(app)),
            Self::Card(card) => ShellWindow::Card(card),
            Self::Page { app, page } => ShellWindow::Page {
                app: map(app),
                page,
            },
        }
    }
}

impl<A: Display> Display for ShellWindow<A> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Home(app) => write!(formatter, "the home window of {app}"),
            Self::Card(card) => write!(formatter, "the card {card}"),
            Self::Page { app, page } => write!(formatter, "page {} of {app}", page.get()),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HomeWindow<A> {
    pub(super) app: A,
    pub(super) handles_back: bool,
}

impl<A> HomeWindow<A> {
    #[must_use]
    pub const fn app(&self) -> &A {
        &self.app
    }

    #[must_use]
    pub const fn handles_back(&self) -> bool {
        self.handles_back
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CardWindow<A> {
    pub(super) app: A,
    pub(super) card: CardId,
    pub(super) handles_back: bool,
}

impl<A> CardWindow<A> {
    #[must_use]
    pub const fn app(&self) -> &A {
        &self.app
    }

    #[must_use]
    pub const fn card(&self) -> &CardId {
        &self.card
    }

    #[must_use]
    pub const fn handles_back(&self) -> bool {
        self.handles_back
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PageWindow<A> {
    pub(super) app: A,
    pub(super) page: PageNumber,
    pub(super) name: Option<PageName>,
    pub(super) handles_back: bool,
    pub(super) passthrough: bool,
}

impl<A: Clone> PageWindow<A> {
    pub(super) const fn new(app: A, page: PageNumber, name: Option<PageName>) -> Self {
        Self {
            app,
            page,
            name,
            handles_back: false,
            passthrough: false,
        }
    }

    #[must_use]
    pub fn window(&self) -> ShellWindow<A> {
        ShellWindow::Page {
            app: self.app.clone(),
            page: self.page,
        }
    }
}

impl<A> PageWindow<A> {
    #[must_use]
    pub const fn app(&self) -> &A {
        &self.app
    }

    #[must_use]
    pub const fn page(&self) -> PageNumber {
        self.page
    }

    #[must_use]
    pub const fn name(&self) -> Option<&PageName> {
        self.name.as_ref()
    }

    #[must_use]
    pub const fn handles_back(&self) -> bool {
        self.handles_back
    }

    #[must_use]
    pub const fn passthrough(&self) -> bool {
        self.passthrough
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StackAfterClose {
    Open,
    Closed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppStack<A> {
    bottom: PageWindow<A>,
    above: Vec<PageWindow<A>>,
}

impl<A> AppStack<A> {
    pub(super) const fn new(bottom: PageWindow<A>) -> Self {
        Self {
            bottom,
            above: Vec::new(),
        }
    }

    #[must_use]
    pub const fn app(&self) -> &A {
        &self.bottom.app
    }

    pub fn pages_from_bottom(&self) -> impl Iterator<Item = &PageWindow<A>> {
        iter::once(&self.bottom).chain(&self.above)
    }

    #[must_use]
    pub fn top(&self) -> &PageWindow<A> {
        self.above.last().unwrap_or(&self.bottom)
    }

    pub(super) fn page_count(&self) -> usize {
        self.above.len().saturating_add(1)
    }

    pub(super) fn page(&self, page: PageNumber) -> Option<&PageWindow<A>> {
        self.pages_from_bottom().find(|open| open.page == page)
    }

    pub(super) fn page_mut(&mut self, page: PageNumber) -> Option<&mut PageWindow<A>> {
        self.pages_mut().find(|open| open.page == page)
    }

    pub(super) fn pages_mut(&mut self) -> impl Iterator<Item = &mut PageWindow<A>> {
        iter::once(&mut self.bottom).chain(&mut self.above)
    }

    pub(super) fn has_page_behind(&self, page: PageNumber) -> bool {
        self.above.iter().any(|open| open.page == page)
    }

    pub(super) fn push(&mut self, page: PageWindow<A>) {
        self.above.push(page);
    }

    pub(super) fn close_from(&mut self, page: PageNumber) -> StackAfterClose {
        match self.above.iter().position(|open| open.page == page) {
            Some(place) => {
                self.above.truncate(place);
                StackAfterClose::Open
            }
            None => StackAfterClose::Closed,
        }
    }
}
