// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, LayoutDirection, Rect};

use super::{ChoiceLayout, Measures};
use crate::metrics::{CHOICE_INSET, LABEL_CONTROL_GAP, ROW};

const LABEL: Dp = Dp::new(100.0);
const NATURAL_WIDTHS: [Dp; 3] = [Dp::new(60.0), Dp::new(70.0), Dp::new(80.0)];
const ROOMY: Dp = Dp::new(1000.0);
const ONE_DP: Dp = Dp::new(1.0);

fn laid_out_in(row_width: Dp, direction: LayoutDirection) -> ChoiceLayout {
    ChoiceLayout::new(&Measures {
        row_width,
        label_width: LABEL,
        natural_widths: NATURAL_WIDTHS.to_vec(),
        direction,
    })
}

fn laid_out(row_width: Dp) -> ChoiceLayout {
    laid_out_in(row_width, LayoutDirection::LeftToRight)
}

fn side_by_side_width() -> Dp {
    laid_out(ROOMY).well.width
}

fn right(rect: Rect) -> Dp {
    rect.x + rect.width
}

fn bottom(rect: Rect) -> Dp {
    rect.y + rect.height
}

fn lie_side_by_side(layout: &ChoiceLayout) -> bool {
    (layout.options.iter().zip(NATURAL_WIDTHS)).all(|(option, width)| option.width == width)
        && (layout.options.windows(2))
            .all(|pair| pair[1].x == right(pair[0]) && pair[1].y == pair[0].y)
}

fn lie_one_under_the_other(layout: &ChoiceLayout) -> bool {
    (layout.options.windows(2)).all(|pair| pair[1].y == bottom(pair[0]) && pair[1].x == pair[0].x)
}

fn assert_at_end_of_row(layout: &ChoiceLayout, row_width: Dp) {
    assert_eq!(right(layout.well), row_width, "{layout:?}");
}

#[test]
fn options_with_room_beside_the_label_lie_side_by_side_centred_in_its_line() {
    let layout = laid_out(ROOMY);

    assert!(lie_side_by_side(&layout), "{layout:?}");
    assert_at_end_of_row(&layout, ROOMY);
    assert_eq!(layout.well.y * 2.0 + layout.well.height, ROW);
    assert_eq!(layout.room_under_label, Dp::ZERO);
}

#[test]
fn options_that_just_fit_beside_the_label_lie_beside_it() {
    let row_width = LABEL + LABEL_CONTROL_GAP + side_by_side_width();
    let layout = laid_out(row_width);

    assert_eq!(layout.well.x - LABEL, LABEL_CONTROL_GAP);
    assert!(lie_side_by_side(&layout), "{layout:?}");
    assert_eq!(layout.room_under_label, Dp::ZERO);
}

#[test]
fn options_without_room_beside_the_label_lie_side_by_side_under_it() {
    let beside = laid_out(ROOMY);
    let row_width = LABEL + LABEL_CONTROL_GAP + side_by_side_width() - ONE_DP;
    let layout = laid_out(row_width);

    assert!(lie_side_by_side(&layout), "{layout:?}");
    assert_at_end_of_row(&layout, row_width);
    assert!(layout.well.y > beside.well.y, "{layout:?}");
    assert_eq!(layout.room_under_label, layout.well.height);
}

#[test]
fn options_that_just_fit_across_the_row_lie_side_by_side() {
    let row_width = side_by_side_width();
    let layout = laid_out(row_width);

    assert!(lie_side_by_side(&layout), "{layout:?}");
    assert_eq!(layout.well.x, Dp::ZERO);
}

#[test]
fn options_too_wide_for_the_row_lie_one_under_the_other_under_the_label() {
    let row_width = side_by_side_width() - ONE_DP;
    let layout = laid_out(row_width);

    assert!(lie_one_under_the_other(&layout), "{layout:?}");
    assert_eq!(layout.well.width, row_width);
    assert_eq!(layout.room_under_label, layout.well.height);
}

#[test]
fn an_option_lying_under_another_spans_the_inner_width_of_the_well() {
    let layout = laid_out(side_by_side_width() - ONE_DP);
    let [first, .., last] = layout.options[..] else {
        panic!("fewer than two options in {layout:?}");
    };
    let inset = first.y;

    assert_eq!(layout.well.height - bottom(last), inset, "{layout:?}");
    for option in &layout.options {
        assert_eq!(option.x, inset, "{layout:?}");
        assert_eq!(layout.well.width - right(*option), inset, "{layout:?}");
    }
}

#[test]
fn right_to_left_places_the_well_at_the_left_and_orders_options_inside_it_right_to_left() {
    let layout = laid_out_in(ROOMY, LayoutDirection::RightToLeft);

    assert_eq!(layout.well.x, Dp::ZERO, "{layout:?}");
    assert!(
        right(layout.well) <= ROOMY - LABEL - LABEL_CONTROL_GAP,
        "{layout:?}"
    );
    assert!(
        (layout.options.iter().zip(NATURAL_WIDTHS)).all(|(option, width)| option.width == width),
        "{layout:?}"
    );
    assert!(
        (layout.options.windows(2))
            .all(|pair| pair[0].x == right(pair[1]) && pair[0].y == pair[1].y),
        "{layout:?}"
    );
    for option in &layout.options {
        assert!(option.x >= CHOICE_INSET, "{option:?} in {:?}", layout.well);
        assert!(
            right(*option) <= layout.well.width - CHOICE_INSET,
            "{option:?} in {:?}",
            layout.well
        );
    }
}

#[test]
fn right_to_left_narrow_rows_stack_the_well_under_the_label_with_options_inside_it() {
    let beside = laid_out_in(ROOMY, LayoutDirection::RightToLeft);

    let under_side_by_side = laid_out_in(
        LABEL + LABEL_CONTROL_GAP + side_by_side_width() - ONE_DP,
        LayoutDirection::RightToLeft,
    );
    assert_eq!(
        under_side_by_side.well.x,
        Dp::ZERO,
        "{under_side_by_side:?}"
    );
    assert!(
        under_side_by_side.well.y > beside.well.y,
        "{under_side_by_side:?}"
    );
    assert_eq!(
        under_side_by_side.room_under_label,
        under_side_by_side.well.height
    );
    assert!(
        (under_side_by_side.options.windows(2))
            .all(|pair| pair[0].x == right(pair[1]) && pair[0].y == pair[1].y),
        "{under_side_by_side:?}"
    );

    let stacked_width = side_by_side_width() - ONE_DP;
    let stacked = laid_out_in(stacked_width, LayoutDirection::RightToLeft);
    assert_eq!(stacked.well.x, Dp::ZERO, "{stacked:?}");
    assert_eq!(stacked.well.width, stacked_width, "{stacked:?}");
    assert!(lie_one_under_the_other(&stacked), "{stacked:?}");
    assert_eq!(stacked.room_under_label, stacked.well.height);
    for option in &stacked.options {
        assert_eq!(option.x, CHOICE_INSET, "{option:?} in {:?}", stacked.well);
        assert_eq!(
            stacked.well.width - right(*option),
            CHOICE_INSET,
            "{option:?} in {:?}",
            stacked.well
        );
    }
}
