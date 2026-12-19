// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use lavashell_core::prelude::{
    Animation, AnimationError, BoundsMotion, Color, Deferred, Dp, FinitePoint, Modifier, Motion,
    NumberError, Point, Presence, Size, Transition,
};
use librehup_screens_controls::motion::PAGE_SLIDE;
use librehup_shell_model::PageNumber;

use crate::ShellApp;

const SINK: f64 = 0.08;
const SHADE: Color = Color::rgb(0x00_0000).with_alpha(0.4);

const SUNK: f64 = 1.0;
const RISEN: f64 = 0.0;

#[derive(Default)]
pub(crate) struct PageSlides {
    app: Option<ShellApp>,
    sinks: BTreeMap<PageNumber, Animation<f64>>,
}

pub(crate) struct SlidingPage {
    pub page: PageNumber,
    pub sink: Animation<f64>,
    pub place: PagePlace,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PagePlace {
    Top { slides_in: bool },
    Behind,
}

impl PageSlides {
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn follow(
        &mut self,
        motion: &Motion,
        app: &ShellApp,
        pages: &[PageNumber],
    ) -> Result<Vec<SlidingPage>, AnimationError> {
        if self.app.as_ref() != Some(app) {
            self.app = Some(app.clone());
            self.sinks.clear();
        }
        let shown_before = !self.sinks.is_empty();
        self.sinks.retain(|page, _| pages.contains(page));
        let top = pages.last().copied();
        let mut shown = Vec::new();
        for &page in pages {
            let is_top = Some(page) == top;
            let target = if is_top { RISEN } else { SUNK };
            let (sink, opened) = match self.sinks.entry(page) {
                Entry::Occupied(sinking) => (sinking.get().clone(), false),
                Entry::Vacant(opened) => (opened.insert(motion.animation(target)?).clone(), true),
            };
            sink.animate_to(target, PAGE_SLIDE)?;
            let place = if is_top {
                PagePlace::Top {
                    slides_in: opened && shown_before,
                }
            } else if sink.is_running() {
                PagePlace::Behind
            } else {
                continue;
            };
            shown.push(SlidingPage { page, sink, place });
        }
        Ok(shown)
    }
}

impl SlidingPage {
    pub(crate) fn modifier(&self, area: Size) -> Result<Modifier, NumberError> {
        let sink = Deferred::<f64>::from(&self.sink);
        let lost = move |length: Dp| sink.map(move |sunk| length * SINK * sunk);
        let (lost_width, lost_height) = (lost(area.width), lost(area.height));
        let shrunk = Modifier::new()
            .size(
                lost_width.map(move |lost| area.width - lost),
                lost_height.map(move |lost| area.height - lost),
            )
            .offset(
                lost_width.map(|lost| lost / 2.0),
                lost_height.map(|lost| lost / 2.0),
            );
        let still = Transition {
            bounds: BoundsMotion::Instant,
            ..Transition::new(PAGE_SLIDE).bounds_only()
        };
        let transition = match self.place {
            PagePlace::Top { slides_in } => {
                let out = Presence::default()
                    .slide(FinitePoint::try_new(Point::new(area.width, Dp::ZERO))?);
                let sliding = still.exit(out);
                if slides_in {
                    sliding.enter(out)
                } else {
                    sliding
                }
            }
            PagePlace::Behind => still,
        };
        Ok(shrunk.transition(transition))
    }

    pub(crate) fn shade(&self) -> Option<Modifier> {
        let moving = self.place == PagePlace::Behind || self.sink.is_running();
        moving.then(|| {
            Modifier::new()
                .fill_max_width()
                .fill_max_height()
                .background(SHADE)
                .animated_opacity(self.sink.clone())
        })
    }
}
