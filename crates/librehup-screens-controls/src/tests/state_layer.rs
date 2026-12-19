// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Affine, Brush, Color, Corners, Density, Dp, DrawCommand, InputEvent, Key, Modifier, Shape,
    Size, Ui, View, Viewport,
};
use librehup_screens_test_support::{InkLayer, Screen, SupportError};

use crate::{STATE_CHANGE, state_layer};

type TestResult = Result<(), SupportError>;

const BUTTON: &str = "button";
const CORNERS: Dp = Dp::new(12.0);
const WINDOW: Size = Size::new(Dp::new(240.0), Dp::new(120.0));

fn surface() -> Color {
    Color::rgb(0x0020_3040)
}

fn ink() -> Color {
    Color::rgb(0x00f0_e0d0)
}

fn placed() -> Modifier {
    Modifier::new()
        .offset(Dp::new(30.0), Dp::new(20.0))
        .size(Dp::new(120.0), Dp::new(48.0))
}

fn shown(compose: impl Fn(&mut Ui) + 'static) -> Result<Screen, SupportError> {
    let view = View::new(lavashell_test_fixtures::facts(), compose);
    let mut screen = Screen::new(view, Viewport::new(WINDOW, Density::ONE));
    screen.frame()?;
    Ok(screen)
}

fn button(enabled: bool) -> Result<Screen, SupportError> {
    shown(move |ui| {
        let shape = placed()
            .tag(BUTTON)
            .clip(CORNERS)
            .background(surface())
            .enabled(enabled)
            .then(state_layer(ink(), CORNERS));
        ui.button(shape, || {}, |ui| ui.text("label", Modifier::new()));
    })
}

fn layer(screen: &Screen) -> Result<Option<f64>, SupportError> {
    Ok(screen.ink_layer(&BUTTON, ink())?.map(|layer| layer.opacity))
}

fn hovered_layer(mut screen: Screen) -> Result<Option<InkLayer>, SupportError> {
    screen.hover(&BUTTON)?;
    screen.settle(STATE_CHANGE)?;
    screen.ink_layer(&BUTTON, ink())
}

fn hovered_opacity() -> Result<f64, SupportError> {
    let mut screen = button(true)?;
    screen.hover(&BUTTON)?;
    screen.settle(STATE_CHANGE)?;
    Ok(layer(&screen)?.unwrap_or_default())
}

fn scales(screen: &Screen) -> Vec<f64> {
    (screen.commands().into_iter())
        .filter_map(|command| match command {
            DrawCommand::Transform(Affine { xx, .. }) => Some(xx),
            _ => None,
        })
        .collect()
}

fn translucent(opacity: Option<f64>) -> bool {
    opacity.is_some_and(|opacity| 0.0 < opacity && opacity < 1.0)
}

#[test]
fn a_hovered_control_lies_under_a_translucent_layer_of_its_ink_until_the_pointer_leaves()
-> TestResult {
    let mut screen = button(true)?;
    assert_eq!(layer(&screen)?, None);

    screen.hover(&BUTTON)?;
    screen.settle(STATE_CHANGE)?;
    let hovered = layer(&screen)?;
    assert!(translucent(hovered), "{hovered:?}");

    screen.input(InputEvent::Leave);
    screen.settle(STATE_CHANGE)?;
    assert_eq!(layer(&screen)?, None);
    Ok(())
}

#[test]
fn halfway_through_the_state_change_the_layer_has_part_of_its_ink() -> TestResult {
    let mut screen = button(true)?;
    let settled = hovered_opacity()?;
    screen.hover(&BUTTON)?;
    screen.advance(STATE_CHANGE / 2)?;
    let halfway = layer(&screen)?.unwrap_or_default();
    assert!(0.0 < halfway && halfway < settled, "{halfway} of {settled}");
    Ok(())
}

#[test]
fn a_touched_control_lies_under_more_ink_than_a_hovered_one_and_shrinks_until_lifted() -> TestResult
{
    let hovered = hovered_opacity()?;
    let mut screen = button(true)?;

    screen.touch_down(&BUTTON)?;
    screen.settle(STATE_CHANGE)?;
    let pressed = layer(&screen)?.unwrap_or_default();
    assert!(
        hovered < pressed && pressed < 1.0,
        "{pressed} over {hovered}"
    );
    let shrunk = scales(&screen);
    assert!(
        matches!(shrunk.as_slice(), [scale] if *scale < 1.0),
        "{shrunk:?}"
    );

    screen.touch_up(&BUTTON)?;
    screen.settle(STATE_CHANGE)?;
    assert_eq!(layer(&screen)?, None);
    assert_eq!(scales(&screen), Vec::<f64>::new());
    Ok(())
}

#[test]
fn the_layer_has_the_corners_of_the_control() -> TestResult {
    let mut screen = button(true)?;
    screen.hover(&BUTTON)?;
    screen.settle(STATE_CHANGE)?;
    let bounds = screen.bounds(&BUTTON)?;
    let layer_corners = (screen.commands().into_iter())
        .filter_map(|command| match command {
            DrawCommand::Fill {
                shape: Shape::Rounded(shape),
                ..
            } if shape.rect == bounds => Some(shape.corners),
            _ => None,
        })
        .next_back();
    assert_eq!(layer_corners, Some(Corners::all(CORNERS)));
    Ok(())
}

#[test]
fn a_control_focused_from_the_keyboard_is_ringed_in_its_ink_and_layered() -> TestResult {
    let mut screen = button(true)?;
    screen.input(InputEvent::Key {
        key: Key::Tab,
        shift: false,
    });
    screen.settle(STATE_CHANGE)?;
    let bounds = screen.bounds(&BUTTON)?;
    let opaque = |color: Color| color.to_argb8();
    let rings: Vec<_> = (screen.commands().into_iter())
        .filter_map(|command| match command {
            DrawCommand::Stroke { shape, stroke } if shape.bounds() == bounds => {
                Some(match stroke.brush {
                    Brush::Solid(color) => Some(opaque(color)),
                    Brush::Gradient(_) => None,
                })
            }
            _ => None,
        })
        .collect();
    assert_eq!(rings, [Some(opaque(ink()))]);
    let focused = layer(&screen)?;
    assert!(translucent(focused), "{focused:?}");
    Ok(())
}

#[test]
fn a_disabled_control_lays_no_ink_when_hovered_or_touched() -> TestResult {
    let mut screen = button(false)?;
    screen.hover(&BUTTON)?;
    screen.settle(STATE_CHANGE)?;
    assert_eq!(layer(&screen)?, None);
    screen.touch_down(&BUTTON)?;
    screen.settle(STATE_CHANGE)?;
    assert_eq!(layer(&screen)?, None);
    assert_eq!(scales(&screen), Vec::<f64>::new());
    Ok(())
}

#[test]
fn a_hovered_control_lies_under_its_layer_and_shrinks_under_it_while_touched() -> TestResult {
    let mut screen = button(true)?;
    let layers = screen.ink_layers(&BUTTON, ink(), STATE_CHANGE)?;
    assert!(layers.follow_the_pointer(), "{layers:?}");
    assert!(layers.lie_on_their_surface(), "{layers:?}");
    assert!(layers.shrink_their_surface_while_touched(), "{layers:?}");
    Ok(())
}

#[test]
fn an_opaque_child_painted_over_the_layer_hides_it() -> TestResult {
    let screen = shown(|ui| {
        let target = placed().tag(BUTTON).then(state_layer(ink(), CORNERS));
        let pill = Modifier::new()
            .size(Dp::new(96.0), Dp::new(40.0))
            .clip(CORNERS)
            .background(surface());
        ui.button(target, || {}, |ui| ui.stack(pill, |_| {}));
    })?;
    let hovered = hovered_layer(screen)?;
    let covering = hovered.and_then(|layer| layer.covered_by);
    assert!(
        covering.is_some_and(|fill| fill.color == surface()),
        "{hovered:?}"
    );
    assert!(
        !hovered.is_some_and(|layer| layer.is_visible()),
        "{hovered:?}"
    );
    Ok(())
}

#[test]
fn a_layer_on_an_unfilled_box_over_a_smaller_sibling_surface_does_not_lie_on_it() -> TestResult {
    let screen = shown(|ui| {
        ui.stack(Modifier::new(), |ui| {
            let disc = Modifier::new()
                .offset(Dp::new(66.0), Dp::new(20.0))
                .size(Dp::new(48.0), Dp::new(48.0))
                .clip(Dp::new(24.0))
                .background(surface());
            ui.stack(disc, |_| {});
            let target = placed().tag(BUTTON).then(state_layer(ink(), CORNERS));
            ui.button(target, || {}, |_| {});
        });
    })?;
    let hovered = hovered_layer(screen)?;
    assert!(
        hovered.is_some_and(|layer| layer.is_visible()),
        "{hovered:?}"
    );
    let beneath = hovered.and_then(|layer| layer.surface);
    assert!(
        beneath.is_some_and(|fill| fill.color == surface()),
        "{hovered:?}"
    );
    assert!(
        !hovered.is_some_and(|layer| layer.lies_on_its_surface()),
        "{hovered:?}"
    );
    Ok(())
}
