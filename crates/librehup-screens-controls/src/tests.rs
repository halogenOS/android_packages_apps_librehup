// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Density, Dp, Modifier, Rect, Size, Ui, View, Viewport};
use librehup_screens_test_support::{Screen, SupportError, encloses};

use crate::compose_centered;

type TestResult = Result<(), SupportError>;

const ROW: Size = Size::new(Dp::new(200.0), Dp::new(40.0));

fn centred(content: impl Fn(&mut Ui) + 'static) -> Result<Screen, SupportError> {
    let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
        let row = Modifier::new().tag("row").size(ROW.width, ROW.height);
        compose_centered(ui, row, &content);
    });
    let mut screen = Screen::new(view, Viewport::new(ROW, Density::ONE));
    screen.frame()?;
    Ok(screen)
}

#[test]
fn a_child_with_a_weight_is_limited_to_the_width_left_by_the_other_children() -> TestResult {
    let fixed = Size::new(Dp::new(30.0), Dp::new(10.0));
    let wider_than_the_row = ROW.width * 2.0;
    for weight in [
        Modifier::new().weight(1.0),
        Modifier::new().weight_up_to(1.0),
    ] {
        let screen = centred(move |ui| {
            ui.spacer(fixed.width, fixed.height, Modifier::new().tag("fixed"));
            let weighted = weight.clone().tag("weighted");
            ui.spacer(wider_than_the_row, fixed.height, weighted);
        })?;
        let row = screen.bounds(&"row")?;
        let first = screen.bounds(&"fixed")?;
        let weighted = screen.bounds(&"weighted")?;

        assert_eq!(weighted.x, first.x + first.width);
        assert_eq!(weighted.width, row.width - fixed.width);
        assert!(encloses(row, weighted), "{weighted:?} {row:?}");
    }
    Ok(())
}

#[test]
fn content_without_a_weight_lies_in_the_middle_of_the_row() -> TestResult {
    let first = Size::new(Dp::new(20.0), Dp::new(10.0));
    let second = Size::new(Dp::new(30.0), Dp::new(20.0));
    let screen = centred(move |ui| {
        ui.spacer(first.width, first.height, Modifier::new().tag("first"));
        ui.spacer(second.width, second.height, Modifier::new().tag("second"));
    })?;
    let start = (ROW.width - first.width - second.width) / 2.0;
    let middle =
        |size: Size, x: Dp| Rect::new(x, (ROW.height - size.height) / 2.0, size.width, size.height);

    assert_eq!(screen.bounds(&"first")?, middle(first, start));
    assert_eq!(
        screen.bounds(&"second")?,
        middle(second, start + first.width)
    );
    Ok(())
}

mod anchor_menu;
mod held_press;
mod search;
mod state_layer;
