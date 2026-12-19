// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_templated_apps::{InputKind, Template, TemplatedAppInteraction};

use super::fixtures::{search, sign_in};
use super::{Shown, TestError, TestResult};
use crate::Part;

#[test]
fn typing_in_the_search_field_tells_the_app_the_text_and_enter_searches_it() -> TestResult {
    let mut shown = Shown::of(Template::Search(search(false)))?;
    shown.tap(&Part::SearchField)?;
    shown.type_text("Calle San Mart")?;
    shown.press_enter()?;
    assert_eq!(
        shown.take_sent(),
        [
            TemplatedAppInteraction::SearchTextChanged("Calle San Mart".to_owned()),
            TemplatedAppInteraction::SearchSubmitted("Calle San Mart".to_owned()),
        ]
    );
    Ok(())
}

#[test]
fn a_search_that_shows_the_keyboard_first_takes_typing_at_once() -> TestResult {
    let mut shown = Shown::of(Template::Search(search(true)))?;
    shown.frame()?;
    shown.type_text("Retiro")?;
    assert_eq!(
        shown.take_sent(),
        [TemplatedAppInteraction::SearchTextChanged(
            "Retiro".to_owned()
        )]
    );
    Ok(())
}

#[test]
fn a_sign_in_sends_what_the_user_typed_on_enter() -> TestResult {
    for kind in [InputKind::Text, InputKind::Password] {
        let mut shown = Shown::of(Template::SignIn(sign_in(kind)))?;
        assert!(shown.shows_text("Unknown account"), "{kind:?}");
        shown.tap(&Part::SignInField)?;
        shown.type_text("ana@example.org")?;
        shown.press_enter()?;
        assert_eq!(
            shown.take_sent(),
            [TemplatedAppInteraction::SignInSubmitted(
                "ana@example.org".to_owned()
            )],
            "{kind:?}"
        );
    }
    Ok(())
}

fn searched(text: &str) -> TemplatedAppInteraction {
    TemplatedAppInteraction::SearchTextChanged(text.to_owned())
}

fn typed_and_submitted(
    shown: &mut Shown,
    field: &Part,
) -> Result<Vec<TemplatedAppInteraction>, TestError> {
    shown.tap(field)?;
    shown.press_enter()?;
    Ok(shown.take_sent())
}

#[test]
fn what_the_user_typed_in_a_search_outlives_a_refresh_of_its_screen() -> TestResult {
    let mut shown = Shown::of(Template::Search(search(false)))?;
    shown.tap(&Part::SearchField)?;
    shown.type_text("Retiro")?;
    assert_eq!(shown.take_sent(), [searched("Retiro")]);
    shown.refresh_in_place()?;
    assert_eq!(
        typed_and_submitted(&mut shown, &Part::SearchField)?,
        [TemplatedAppInteraction::SearchSubmitted(
            "Retiro".to_owned()
        )]
    );
    Ok(())
}

#[test]
fn what_the_user_typed_in_a_sign_in_outlives_a_refresh_of_its_screen() -> TestResult {
    let mut shown = Shown::of(Template::SignIn(sign_in(InputKind::Text)))?;
    shown.tap(&Part::SignInField)?;
    shown.type_text("ana")?;
    shown.refresh_in_place()?;
    assert_eq!(
        typed_and_submitted(&mut shown, &Part::SignInField)?,
        [TemplatedAppInteraction::SignInSubmitted("ana".to_owned())]
    );
    Ok(())
}

#[test]
fn a_password_outlives_a_refresh_of_its_screen() -> TestResult {
    let mut shown = Shown::of(Template::SignIn(sign_in(InputKind::Password)))?;
    shown.tap(&Part::SignInField)?;
    shown.type_text("secret")?;
    shown.refresh_in_place()?;
    assert_eq!(
        typed_and_submitted(&mut shown, &Part::SignInField)?,
        [TemplatedAppInteraction::SignInSubmitted(
            "secret".to_owned()
        )]
    );
    Ok(())
}

#[test]
fn the_next_screen_starts_with_an_empty_field() -> TestResult {
    let mut shown = Shown::of(Template::Search(search(false)))?;
    shown.tap(&Part::SearchField)?;
    shown.type_text("Retiro")?;
    assert_eq!(shown.take_sent(), [searched("Retiro")]);
    shown.open_next_screen()?;
    assert_eq!(
        typed_and_submitted(&mut shown, &Part::SearchField)?,
        [TemplatedAppInteraction::SearchSubmitted(String::new())]
    );
    let mut shown = Shown::of(Template::SignIn(sign_in(InputKind::Text)))?;
    shown.tap(&Part::SignInField)?;
    shown.type_text("ana")?;
    shown.open_next_screen()?;
    assert_eq!(
        typed_and_submitted(&mut shown, &Part::SignInField)?,
        [TemplatedAppInteraction::SignInSubmitted(String::new())]
    );
    Ok(())
}

#[test]
fn another_app_starts_with_an_empty_field() -> TestResult {
    let mut shown = Shown::of(Template::Search(search(false)))?;
    shown.tap(&Part::SearchField)?;
    shown.type_text("Retiro")?;
    assert_eq!(shown.take_sent(), [searched("Retiro")]);
    shown.switch_app()?;
    assert_eq!(
        typed_and_submitted(&mut shown, &Part::SearchField)?,
        [TemplatedAppInteraction::SearchSubmitted(String::new())]
    );
    Ok(())
}
