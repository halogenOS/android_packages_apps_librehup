// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use lavashell_core::prelude::{
    Density, Dp, InputEvent, Key, Modifier, Point, Size, View, Viewport,
};
use lavashell_test_fixtures::LONG_PRESS;
use librehup_screens_test_support::{Screen, SupportError};

use crate::{PressActions, compose_holdable_button};

type TestResult = Result<(), SupportError>;

const BUTTON: &str = "button";

struct Counted {
    screen: Screen,
    taps: Rc<Cell<usize>>,
    holds: Rc<Cell<usize>>,
}

impl Counted {
    fn new() -> Result<Self, SupportError> {
        let (taps, holds) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (tapped, held) = (Rc::clone(&taps), Rc::clone(&holds));
        let size = Size::new(Dp::new(200.0), Dp::new(100.0));
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            let (tapped, held) = (Rc::clone(&tapped), Rc::clone(&held));
            let actions = PressActions {
                tap: move || tapped.set(tapped.get() + 1),
                hold: move || held.set(held.get() + 1),
            };
            let button = Modifier::new()
                .tag(BUTTON)
                .size(Dp::new(80.0), Dp::new(40.0));
            compose_holdable_button(ui, button, actions, |_, _| {});
        });
        let mut screen = Screen::new(view, Viewport::new(size, Density::ONE));
        screen.settle(Duration::ZERO)?;
        Ok(Self {
            screen,
            taps,
            holds,
        })
    }

    fn counts(&self) -> (usize, usize) {
        (self.taps.get(), self.holds.get())
    }

    fn frames_until_held(&mut self) -> Result<u128, SupportError> {
        let longest = Screen::frames_in(LONG_PRESS * 4);
        self.screen.touch_down(&BUTTON)?;
        for frames in 1..=longest {
            self.screen.frame()?;
            if self.holds.get() > 0 {
                return Ok(frames);
            }
        }
        panic!("a touch held for {longest} frames never held the button");
    }

    fn press_for_frames(&mut self, frames: u128) -> Result<(), SupportError> {
        self.screen.touch_down(&BUTTON)?;
        (0..frames).try_for_each(|_| self.screen.frame())
    }

    fn type_key(&mut self, key: Key, shift: bool) -> Result<(), SupportError> {
        self.screen.input(InputEvent::Key { key, shift });
        self.screen.settle(Duration::ZERO)
    }
}

fn frames_until_held() -> Result<u128, SupportError> {
    Counted::new()?.frames_until_held()
}

#[test]
fn a_tap_taps_the_button_and_a_press_held_past_the_long_press_time_holds_it_instead() -> TestResult
{
    let mut counted = Counted::new()?;

    counted.screen.tap(&BUTTON)?;
    counted.screen.settle(Duration::ZERO)?;
    assert_eq!(counted.counts(), (1, 0));

    counted.screen.long_press(&BUTTON, LONG_PRESS * 2)?;
    counted.screen.settle(Duration::ZERO)?;
    assert_eq!(counted.counts(), (1, 1));

    counted.screen.tap(&BUTTON)?;
    counted.screen.settle(Duration::ZERO)?;
    assert_eq!(counted.counts(), (2, 1));
    Ok(())
}

#[test]
fn a_press_lifted_before_the_long_press_time_taps_and_never_holds() -> TestResult {
    let mut counted = Counted::new()?;

    counted.screen.long_press(&BUTTON, LONG_PRESS / 2)?;
    counted.screen.advance(LONG_PRESS * 2)?;

    assert_eq!(counted.counts(), (1, 0));
    Ok(())
}

#[test]
fn a_secondary_click_holds_the_button() -> TestResult {
    let mut counted = Counted::new()?;
    let at = counted.screen.bounds(&BUTTON)?.center();

    counted.screen.input(InputEvent::Context(at));
    counted.screen.settle(Duration::ZERO)?;

    assert_eq!(counted.counts(), (0, 1));
    Ok(())
}

#[test]
fn a_press_lifted_in_the_last_frame_before_it_holds_taps_and_never_holds() -> TestResult {
    let held_after = frames_until_held()?;
    let mut counted = Counted::new()?;

    counted.press_for_frames(held_after - 1)?;
    counted.screen.touch_up(&BUTTON)?;
    counted.screen.advance(LONG_PRESS * 2)?;

    assert_eq!(counted.counts(), (1, 0));
    Ok(())
}

#[test]
fn a_press_right_after_a_lift_holds_only_after_the_whole_long_press_time() -> TestResult {
    let held_after = frames_until_held()?;
    let mut counted = Counted::new()?;
    counted.press_for_frames(held_after - 1)?;
    counted.screen.touch_up(&BUTTON)?;
    counted.screen.frame()?;

    let pressed_again = counted.frames_until_held()?;

    assert_eq!(pressed_again, held_after);
    assert_eq!(counted.counts(), (1, 1));
    Ok(())
}

#[test]
fn a_press_dragged_off_the_button_well_before_it_holds_neither_taps_nor_holds() -> TestResult {
    let mut counted = Counted::new()?;
    let button = counted.screen.bounds(&BUTTON)?;
    let away = Point::new(button.x + button.width * 2.0, button.center().y);

    counted
        .screen
        .drag_and_hold(button.center(), away, LONG_PRESS * 2)?;
    counted.screen.settle(Duration::ZERO)?;

    assert_eq!(counted.counts(), (0, 0));
    Ok(())
}

#[test]
fn a_press_starting_in_the_same_frame_as_a_lift_still_holds_after_the_long_press_time() -> TestResult
{
    let held_after = frames_until_held()?;
    let mut counted = Counted::new()?;
    counted.press_for_frames(held_after / 2)?;

    counted.screen.touch_up(&BUTTON)?;
    counted.screen.touch_down(&BUTTON)?;
    counted.screen.advance(LONG_PRESS * 2)?;

    assert_eq!(counted.counts(), (1, 1));
    Ok(())
}

#[test]
fn the_menu_key_and_shift_f10_hold_the_focused_button_and_enter_taps_it() -> TestResult {
    let mut counted = Counted::new()?;
    counted.type_key(Key::Tab, false)?;

    counted.type_key(Key::Menu, false)?;
    counted.type_key(Key::F10, false)?;
    counted.type_key(Key::F10, true)?;
    counted.type_key(Key::Enter, false)?;

    assert_eq!(counted.counts(), (1, 2));
    Ok(())
}

#[test]
fn press_feedback_tracks_active_press_only_before_long_press_fires() -> TestResult {
    let pressing = Rc::new(Cell::new(false));
    let compositions = Rc::new(Cell::new(0usize));
    let (recorded, counted) = (Rc::clone(&pressing), Rc::clone(&compositions));
    let size = Size::new(Dp::new(200.0), Dp::new(100.0));
    let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
        let (recorded, counted) = (Rc::clone(&recorded), Rc::clone(&counted));
        let actions = PressActions {
            tap: || {},
            hold: || {},
        };
        let button = Modifier::new()
            .tag(BUTTON)
            .size(Dp::new(80.0), Dp::new(40.0));
        compose_holdable_button(ui, button, actions, move |ui, feedback| {
            let (recorded, counted) = (Rc::clone(&recorded), Rc::clone(&counted));
            ui.scoped("feedback", Modifier::new(), move |_| {
                counted.set(counted.get() + 1);
                recorded.set(feedback.is_pressing());
            });
        });
    });
    let mut screen = Screen::new(view, Viewport::new(size, Density::ONE));
    screen.settle(Duration::ZERO)?;
    assert!(!pressing.get());
    let at_rest = compositions.get();

    screen.hover(&BUTTON)?;
    screen.settle(Duration::ZERO)?;
    screen.input(InputEvent::Key {
        key: Key::Tab,
        shift: false,
    });
    screen.settle(Duration::ZERO)?;
    assert!(!pressing.get());
    assert_eq!(compositions.get(), at_rest);

    screen.touch_down(&BUTTON)?;
    screen.settle(Duration::ZERO)?;
    assert!(pressing.get());

    screen.advance(LONG_PRESS * 2)?;
    screen.settle(Duration::ZERO)?;
    assert!(!pressing.get());

    screen.touch_up(&BUTTON)?;
    screen.settle(Duration::ZERO)?;
    assert!(!pressing.get());
    Ok(())
}
