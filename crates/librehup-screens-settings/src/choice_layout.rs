// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;

use lavashell_core::prelude::{Deferred, Dp, LayoutDirection, NodeRef, Rect, Size};

use crate::metrics::{CHOICE, CHOICE_INSET, LABEL_CONTROL_GAP, OPTION, ROW};

#[cfg(test)]
mod tests;

#[derive(PartialEq)]
struct Measures {
    row_width: Dp,
    label_width: Dp,
    natural_widths: Vec<Dp>,
    direction: LayoutDirection,
}

#[derive(Debug)]
pub(crate) struct ChoiceLayout {
    well: Rect,
    options: Vec<Rect>,
    room_under_label: Dp,
}

impl ChoiceLayout {
    pub(crate) fn measure<'a>(
        line: &NodeRef,
        label: &NodeRef,
        pills: impl IntoIterator<Item = &'a NodeRef>,
        direction: LayoutDirection,
    ) -> Deferred<Rc<Self>> {
        let no_widths = Deferred::from(Vec::new());
        let natural_widths = pills.into_iter().fold(no_widths, |widths, pill| {
            widths
                .zip(&pill.natural_width())
                .map(|(mut widths, width)| {
                    widths.push(width);
                    widths
                })
        });
        let last = RefCell::new(None);
        (line.width().zip(&label.natural_width()))
            .zip(&natural_widths)
            .map(move |((row_width, label_width), natural_widths)| {
                let measures = Measures {
                    row_width,
                    label_width,
                    natural_widths,
                    direction,
                };
                Self::reuse_or_build(&last, measures)
            })
    }

    fn reuse_or_build(
        last: &RefCell<Option<(Measures, Rc<Self>)>>,
        measures: Measures,
    ) -> Rc<Self> {
        let mut last = last.borrow_mut();
        if let Some((built_from, layout)) = &*last
            && *built_from == measures
        {
            return Rc::clone(layout);
        }
        let layout = Rc::new(Self::new(&measures));
        *last = Some((measures, Rc::clone(&layout)));
        layout
    }

    fn new(measures: &Measures) -> Self {
        let row_width = measures.row_width;
        let side_by_side = side_by_side(&measures.natural_widths);
        let mut options = if size_of_well(&side_by_side).width <= row_width {
            side_by_side
        } else {
            let width = row_width - CHOICE_INSET * 2.0;
            one_under_the_other(measures.natural_widths.len(), width)
        };
        let size = size_of_well(&options);
        let margin = (ROW - CHOICE) / 2.0;
        let beside = measures.label_width + LABEL_CONTROL_GAP + size.width <= row_width;
        let (top, room_under_label) = if beside {
            (margin, Dp::ZERO)
        } else {
            (ROW - margin, size.height)
        };
        let well_x = match measures.direction {
            LayoutDirection::LeftToRight => row_width - size.width,
            LayoutDirection::RightToLeft => {
                for option in &mut options {
                    option.x = size.width - option.x - option.width;
                }
                Dp::ZERO
            }
        };
        Self {
            well: Rect::new(well_x, top, size.width, size.height),
            options,
            room_under_label,
        }
    }

    pub(crate) fn well(&self) -> Rect {
        self.well
    }

    pub(crate) fn room_under_label(&self) -> Dp {
        self.room_under_label
    }

    pub(crate) fn option(&self, index: usize) -> Rect {
        self.options[index]
    }
}

fn side_by_side(natural_widths: &[Dp]) -> Vec<Rect> {
    let start = Rect::new(CHOICE_INSET, CHOICE_INSET, Dp::ZERO, OPTION);
    (natural_widths.iter())
        .scan(start, |before, &width| {
            *before = Rect::new(before.x + before.width, before.y, width, OPTION);
            Some(*before)
        })
        .collect()
}

fn one_under_the_other(count: usize, width: Dp) -> Vec<Rect> {
    let start = Rect::new(CHOICE_INSET, CHOICE_INSET, width, Dp::ZERO);
    (0..count)
        .scan(start, |before, _| {
            *before = Rect::new(before.x, before.y + before.height, width, OPTION);
            Some(*before)
        })
        .collect()
}

fn size_of_well(options: &[Rect]) -> Size {
    let inner = Rect::new(CHOICE_INSET, CHOICE_INSET, Dp::ZERO, Dp::ZERO);
    let inner = options
        .iter()
        .fold(inner, |inner, &option| inner.union(option));
    inner.outset(CHOICE_INSET).size()
}
