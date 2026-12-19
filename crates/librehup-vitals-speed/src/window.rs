// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;
use std::time::Duration;

use crate::time::Moment;

pub(crate) trait AtMoment {
    fn at(&self) -> Moment;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Timed<T> {
    pub at: Moment,
    pub value: T,
}

impl<T> AtMoment for Timed<T> {
    fn at(&self) -> Moment {
        self.at
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Before {
    Dropped,
    Kept,
}

#[derive(Debug)]
pub(crate) struct TimedWindow<T> {
    span: Duration,
    before: Before,
    items: VecDeque<T>,
}

impl<T: AtMoment> TimedWindow<T> {
    pub(crate) const fn new(span: Duration, before: Before) -> Self {
        Self {
            span,
            before,
            items: VecDeque::new(),
        }
    }

    pub(crate) fn add(&mut self, item: T, mut left: impl FnMut(T)) {
        let start = item.at() - self.span;
        self.items.push_back(item);
        let oldest = match self.before {
            Before::Dropped => 0,
            Before::Kept => 1,
        };
        while self.items.get(oldest).is_some_and(|item| item.at() < start) {
            if let Some(gone) = self.items.pop_front() {
                left(gone);
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&T> {
        self.items.get(index)
    }

    pub(crate) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.items.get_mut(index)
    }

    pub(crate) fn first(&self) -> Option<&T> {
        self.items.front()
    }

    pub(crate) fn last(&self) -> Option<&T> {
        self.items.back()
    }

    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.items.iter()
    }

    pub(crate) fn index_at_or_before(&self, at: Moment) -> Option<usize> {
        self.items
            .partition_point(|item| item.at() <= at)
            .checked_sub(1)
    }
}
