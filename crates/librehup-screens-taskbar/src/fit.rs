// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Axis, Deferred, Dp};

use crate::metrics::{
    HOME_SLOT, MEDIA_COMPACT, MEDIA_CONTROLS, MEDIA_RAIL, TITLE_LONGEST, TITLE_MIN,
};

#[derive(Clone, Copy)]
struct MiddleBudget {
    kept_slots: usize,
    show_media: bool,
    show_skips: bool,
    show_title: bool,
    title_room: Dp,
}

impl MiddleBudget {
    fn for_room(axis: Axis, available: Dp, slot_count: usize, has_media: bool) -> Self {
        match axis {
            Axis::Horizontal => Self::horizontal(available, slot_count, has_media),
            Axis::Vertical => Self::vertical(available, slot_count, has_media),
        }
    }

    fn horizontal(available: Dp, slot_count: usize, has_media: bool) -> Self {
        if !has_media {
            return Self {
                kept_slots: fitting_slots(available, slot_count),
                show_media: false,
                show_skips: false,
                show_title: false,
                title_room: Dp::ZERO,
            };
        }
        let all_slots = slots_span(slot_count);
        let full_fixed = all_slots + MEDIA_CONTROLS;
        if available >= full_fixed + TITLE_MIN {
            let mut title_room = (available - full_fixed).min(TITLE_LONGEST);
            while full_fixed + title_room > available {
                title_room = Dp::new(title_room.get().next_down());
            }
            Self {
                kept_slots: slot_count,
                show_media: true,
                show_skips: true,
                show_title: true,
                title_room,
            }
        } else if available >= full_fixed {
            Self {
                kept_slots: slot_count,
                show_media: true,
                show_skips: true,
                show_title: false,
                title_room: Dp::ZERO,
            }
        } else if available >= all_slots + MEDIA_COMPACT {
            Self {
                kept_slots: slot_count,
                show_media: true,
                show_skips: false,
                show_title: false,
                title_room: Dp::ZERO,
            }
        } else if available >= MEDIA_COMPACT {
            Self {
                kept_slots: fitting_slots(available - MEDIA_COMPACT, slot_count),
                show_media: true,
                show_skips: false,
                show_title: false,
                title_room: Dp::ZERO,
            }
        } else {
            Self {
                kept_slots: fitting_slots(available, slot_count),
                show_media: false,
                show_skips: false,
                show_title: false,
                title_room: Dp::ZERO,
            }
        }
    }

    fn vertical(available: Dp, slot_count: usize, has_media: bool) -> Self {
        let show_media = has_media && available >= MEDIA_RAIL;
        let slot_room = if show_media {
            available - MEDIA_RAIL
        } else {
            available
        };
        Self {
            kept_slots: fitting_slots(slot_room, slot_count),
            show_media,
            show_skips: false,
            show_title: false,
            title_room: Dp::ZERO,
        }
    }
}

#[derive(Clone)]
pub(crate) struct MiddleFit(Deferred<MiddleBudget>);

impl MiddleFit {
    pub(crate) fn new(
        axis: Axis,
        available: &Deferred<Dp>,
        slot_count: usize,
        has_media: bool,
    ) -> Self {
        Self(available.map(move |room| MiddleBudget::for_room(axis, room, slot_count, has_media)))
    }

    pub(crate) fn has_slots(&self) -> Deferred<bool> {
        self.0.map(|budget| budget.kept_slots > 0)
    }

    pub(crate) fn kept_slots(&self) -> Deferred<usize> {
        self.0.map(|budget| budget.kept_slots)
    }

    pub(crate) fn show_media(&self) -> Deferred<bool> {
        self.0.map(|budget| budget.show_media)
    }

    pub(crate) fn show_skips(&self) -> Deferred<bool> {
        self.0.map(|budget| budget.show_skips)
    }

    pub(crate) fn show_title(&self) -> Deferred<bool> {
        self.0.map(|budget| budget.show_title)
    }

    pub(crate) fn title_room(&self) -> Deferred<Dp> {
        self.0.map(|budget| budget.title_room)
    }
}

fn slots_span(count: usize) -> Dp {
    (0..count).fold(Dp::ZERO, |total, _| total + HOME_SLOT)
}

fn fitting_slots(room: Dp, total: usize) -> usize {
    (1..=total)
        .take_while(|&count| slots_span(count) <= room)
        .last()
        .unwrap_or(0)
}
