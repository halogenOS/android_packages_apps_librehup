// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_screens_test_support::{encloses, nearly_equal};
use librehup_templated_apps::{
    ChipId, GridItemId, ItemList, KeypadKey, ListContent, Loadable, RowId, TabContentId, Template,
    TemplateKind, TemplatedAppInteraction,
};

use super::fixtures::{
    action, action_id, keypad, list_of, message, place_list_map, place_list_navigation, rows,
    sections, settings_rows, tabs, template_of,
};
use super::{Shown, TestResult, dark_theme};
use crate::Part;
use crate::metrics::BUTTON;

fn content_part(kind: TemplateKind) -> Part {
    match kind {
        TemplateKind::Navigation => Part::TurnPanel,
        TemplateKind::MapWithContent | TemplateKind::Map => Part::Panel,
        TemplateKind::PlaceListNavigation
        | TemplateKind::RoutePreviewNavigation
        | TemplateKind::PlaceListMap
        | TemplateKind::Pane => Part::Row(RowId::new(0)),
        TemplateKind::List => Part::Toggle(RowId::new(1)),
        TemplateKind::Grid => Part::GridItem(GridItemId::new(0)),
        TemplateKind::Message => Part::Action(action_id(10)),
        TemplateKind::LongMessage => Part::Action(action_id(54)),
        TemplateKind::Search => Part::SearchField,
        TemplateKind::SignIn => Part::SignInField,
        TemplateKind::Tab => Part::Tab(TabContentId::new("saved")),
        TemplateKind::SectionedItem => Part::Chip(ChipId::new(5)),
        TemplateKind::MediaPlayback => Part::Header,
        TemplateKind::InCall => Part::Action(action_id(55)),
        TemplateKind::TelephoneKeypad => Part::Key(KeypadKey::Five),
    }
}

#[test]
fn every_kind_of_template_shows_its_content_on_the_screen_of_the_app() -> TestResult {
    for kind in TemplateKind::ALL {
        let shown = Shown::of(template_of(kind))?;
        let screen = shown.bounds(&Part::Template(kind))?;
        let content = shown.bounds(&content_part(kind))?;
        assert!(
            encloses(screen, content),
            "{kind:?}: {content:?} {screen:?}"
        );
        assert_eq!(kind.shows_map(), shown.shows(&Part::MapSurface), "{kind:?}");
    }
    Ok(())
}

#[test]
fn an_app_without_a_screen_yet_shows_that_it_loads() -> TestResult {
    let mut app = super::fixtures::app_showing(template_of(TemplateKind::List));
    app.screen = None;
    let shown = Shown::new(app)?;
    assert!(shown.shows(&Part::Loading));
    Ok(())
}

#[test]
fn a_tap_on_a_row_a_switch_or_an_action_tells_the_app() -> TestResult {
    let mut shown = Shown::of(list_of(settings_rows()))?;
    shown.tap(&Part::Toggle(RowId::new(1)))?;
    shown.tap(&Part::Row(RowId::new(2)))?;
    shown.tap(&Part::Row(RowId::new(3)))?;
    shown.tap(&Part::Action(action_id(91)))?;
    shown.tap(&Part::Action(action_id(90)))?;
    assert_eq!(
        shown.take_sent(),
        [
            TemplatedAppInteraction::ToggleRow {
                id: RowId::new(1),
                checked: true,
            },
            TemplatedAppInteraction::SelectRow(RowId::new(2)),
            TemplatedAppInteraction::TapAction(action_id(91)),
            TemplatedAppInteraction::Back,
        ]
    );
    Ok(())
}

#[test]
fn a_list_holds_every_row() -> TestResult {
    let shown = Shown::of(list_of(rows(10)))?;
    assert_eq!(shown.list_lengths(), [10]);
    Ok(())
}

#[test]
fn a_list_still_loading_or_without_rows_says_so() -> TestResult {
    let mut shown = Shown::of(list_of(Vec::new()))?;
    assert!(shown.shows(&Part::NoItems));
    assert!(shown.shows_text("No items"));
    shown.change_app(|app| {
        if let Some(Template::List(list)) = app.screen.as_mut().map(|screen| &mut screen.template) {
            list.content = Loadable::Loading;
        }
    })?;
    assert!(shown.shows(&Part::Loading) && !shown.shows(&Part::NoItems));
    shown.change_app(|app| {
        if let Some(Template::List(list)) = app.screen.as_mut().map(|screen| &mut screen.template) {
            list.content = Loadable::Loaded(ListContent::Single(ItemList {
                no_items_message: Some("No parking nearby".to_owned()),
                ..ItemList::of(Vec::new())
            }));
        }
    })?;
    assert!(shown.shows_text("No parking nearby"));
    Ok(())
}

#[test]
fn a_tap_on_a_tab_asks_the_app_for_its_content() -> TestResult {
    let mut shown = Shown::of(Template::Tab(tabs()))?;
    assert!(shown.shows(&Part::Row(RowId::new(1))));
    shown.tap(&Part::Tab(TabContentId::new("saved")))?;
    assert_eq!(
        shown.take_sent(),
        [TemplatedAppInteraction::SelectTab(TabContentId::new(
            "saved"
        ))]
    );
    Ok(())
}

#[test]
fn sections_show_chips_grids_and_the_message_of_an_empty_section() -> TestResult {
    let mut shown = Shown::of(Template::SectionedItem(sections()))?;
    assert!(shown.shows_text("No favourites yet"));
    shown.tap(&Part::Chip(ChipId::new(5)))?;
    shown.tap(&Part::GridItem(GridItemId::new(2)))?;
    assert_eq!(
        shown.take_sent(),
        [
            TemplatedAppInteraction::TapChip(ChipId::new(5)),
            TemplatedAppInteraction::SelectGridItem(GridItemId::new(2)),
        ]
    );
    Ok(())
}

#[test]
fn a_long_message_shows_its_text() -> TestResult {
    let text = "These terms apply to every trip.";
    let shown = Shown::of(template_of(TemplateKind::LongMessage))?;
    assert!(shown.shows_text(text));
    Ok(())
}

#[test]
fn a_key_dials_its_digit_and_delete_takes_the_last_one_off() -> TestResult {
    let mut shown = Shown::of(Template::TelephoneKeypad(keypad("123")))?;
    assert!(
        shown.shows_text("123") && shown.shows_text("2 ABC") && shown.shows_text("Call"),
        "{:?}",
        shown.texts()
    );
    shown.tap(&Part::Key(KeypadKey::Five))?;
    shown.tap(&Part::DeleteDigit)?;
    shown.tap(&Part::Action(action_id(20)))?;
    assert_eq!(
        shown.take_sent(),
        [
            TemplatedAppInteraction::DialDigit(KeypadKey::Five),
            TemplatedAppInteraction::PhoneNumberChanged("1235".to_owned()),
            TemplatedAppInteraction::PhoneNumberChanged("123".to_owned()),
            TemplatedAppInteraction::TapAction(action_id(20)),
        ]
    );
    Ok(())
}

#[test]
fn an_empty_number_has_nothing_to_delete() -> TestResult {
    let mut shown = Shown::of(Template::TelephoneKeypad(keypad("")))?;
    shown.tap(&Part::DeleteDigit)?;
    assert_eq!(shown.take_sent(), []);
    Ok(())
}

#[test]
fn keys_pressed_quickly_dial_on_from_the_number_on_the_keypad() -> TestResult {
    let mut shown = Shown::of(Template::TelephoneKeypad(keypad("1")))?;
    shown.tap(&Part::Key(KeypadKey::Two))?;
    shown.tap(&Part::Key(KeypadKey::Three))?;
    assert!(shown.shows_text("123"), "{:?}", shown.texts());
    assert_eq!(
        shown.take_sent(),
        [
            TemplatedAppInteraction::DialDigit(KeypadKey::Two),
            TemplatedAppInteraction::PhoneNumberChanged("12".to_owned()),
            TemplatedAppInteraction::DialDigit(KeypadKey::Three),
            TemplatedAppInteraction::PhoneNumberChanged("123".to_owned()),
        ]
    );
    shown.change_app(|app| {
        if let Some(Template::TelephoneKeypad(keypad)) =
            app.screen.as_mut().map(|screen| &mut screen.template)
        {
            keypad.phone_number = "0800".to_owned();
        }
    })?;
    assert!(shown.shows_text("0800"), "{:?}", shown.texts());
    Ok(())
}

#[test]
fn the_number_dialled_on_the_keypad_outlives_a_refresh_of_its_screen() -> TestResult {
    let mut shown = Shown::of(Template::TelephoneKeypad(keypad("1")))?;
    shown.tap(&Part::Key(KeypadKey::Two))?;
    shown.refresh_in_place()?;
    assert!(shown.shows_text("12"), "{:?}", shown.texts());
    Ok(())
}

#[test]
fn another_screen_starts_with_the_number_of_its_own_keypad() -> TestResult {
    for leave in [Shown::open_next_screen, Shown::switch_app] {
        let mut shown = Shown::of(Template::TelephoneKeypad(keypad("1")))?;
        shown.tap(&Part::Key(KeypadKey::Two))?;
        leave(&mut shown)?;
        assert!(
            shown.shows_text("1") && !shown.shows_text("12"),
            "{:?}",
            shown.texts()
        );
    }
    Ok(())
}

#[test]
fn places_that_refresh_on_request_offer_a_button_that_asks_for_new_ones() -> TestResult {
    let listed = Template::PlaceListMap(place_list_map(false));
    assert!(!Shown::of(listed)?.shows(&Part::Refresh));
    let mut shown = Shown::of(Template::PlaceListMap(place_list_map(true)))?;
    shown.tap(&Part::Refresh)?;
    assert_eq!(shown.take_sent(), [TemplatedAppInteraction::RefreshContent]);
    let navigation = Template::PlaceListNavigation(place_list_navigation(true));
    let mut shown = Shown::of(navigation)?;
    shown.tap(&Part::Refresh)?;
    let sent = shown.take_sent();
    assert!(
        sent.contains(&TemplatedAppInteraction::RefreshContent),
        "{sent:?}"
    );
    Ok(())
}

#[test]
fn the_keypad_delete_icon_and_keys_are_centered_inside_their_buttons() -> TestResult {
    let shown = Shown::of(Template::TelephoneKeypad(keypad("555")))?;
    let delete = shown.bounds(&Part::DeleteDigit)?;
    let Some(icon) = shown.screen.path_bounds_inside(delete) else {
        panic!("no delete icon drawn inside {delete:?}");
    };
    assert!(
        (icon.center().x - delete.center().x).abs().get() < 1e-3
            && nearly_equal(icon.center().y, delete.center().y),
        "delete icon {icon:?} is not centered inside {delete:?}"
    );

    let five = shown.bounds(&Part::Key(KeypadKey::Five))?;
    let Some(digit) = shown.screen.text_bounds_inside("5", five) else {
        panic!("keypad digit not drawn inside {five:?}");
    };
    assert!(
        nearly_equal(digit.center().x, five.center().x)
            && nearly_equal(digit.center().y, five.center().y),
        "keypad digit {digit:?} is not centered inside {five:?}"
    );

    let key = shown.bounds(&Part::Key(KeypadKey::Two))?;
    let Some(symbol) = shown.screen.text_bounds_inside("2", key) else {
        panic!("keypad symbol not drawn inside {key:?}");
    };
    let Some(letters) = shown.screen.text_bounds_inside("ABC", key) else {
        panic!("keypad letters not drawn inside {key:?}");
    };
    let Some(line_height) = dark_theme()
        .typography
        .label_medium
        .line_height_under(&lavashell_core::prelude::TextScaling::default())
    else {
        panic!("label_medium has no line height");
    };
    let half_leading = (line_height - letters.height) / 2.0;
    let column_center_y = (symbol.y + (letters.y + letters.height + half_leading)) / 2.0;
    assert!(
        nearly_equal(symbol.center().x, key.center().x)
            && nearly_equal(letters.center().x, key.center().x)
            && symbol.y + symbol.height <= letters.y
            && nearly_equal(column_center_y, key.center().y),
        "keypad content {symbol:?} + {letters:?} is not centered inside {key:?}"
    );
    Ok(())
}

#[test]
fn titled_action_buttons_paint_their_background_across_their_padding() -> TestResult {
    let gap = dark_theme().spacing.gap;

    let message = Shown::of(template_of(TemplateKind::Message))?;
    let button = message.bounds(&Part::Action(action_id(10)))?;
    let Some(label) = message.screen.text_bounds_inside("Dismiss", button) else {
        panic!("action label not drawn inside {button:?}");
    };
    let has_full_pill = message
        .screen
        .fill_bounds_inside(button)
        .into_iter()
        .any(|fill| fill.size() == button.size());
    assert!(
        has_full_pill,
        "action button {button:?} has no pill background matching its outer bounds"
    );
    assert!(
        label.x - button.x >= gap && (button.x + button.width) - (label.x + label.width) >= gap,
        "action label {label:?} lacks {gap:?} horizontal padding inside {button:?}"
    );
    Ok(())
}

#[test]
fn tabs_and_chips_center_their_labels_vertically() -> TestResult {
    let tabbed = Shown::of(Template::Tab(tabs()))?;
    let tab = tabbed.bounds(&Part::Tab(TabContentId::new("recent")))?;
    let Some(tab_label) = tabbed.screen.text_bounds_inside("Recent", tab) else {
        panic!("tab label not drawn inside {tab:?}");
    };
    assert!(
        nearly_equal(tab_label.center().y, tab.center().y),
        "tab label {tab_label:?} is not vertically centered inside {tab:?}"
    );

    let sectioned = Shown::of(Template::SectionedItem(sections()))?;
    let chip = sectioned.bounds(&Part::Chip(ChipId::new(5)))?;
    let Some(chip_label) = sectioned.screen.text_bounds_inside("CCS", chip) else {
        panic!("chip label not drawn inside {chip:?}");
    };
    assert!(
        nearly_equal(chip_label.center().y, chip.center().y),
        "chip label {chip_label:?} is not vertically centered inside {chip:?}"
    );
    Ok(())
}

#[test]
fn single_line_rows_center_their_content_vertically() -> TestResult {
    let shown = Shown::of(list_of(rows(2)))?;
    let row = shown.bounds(&Part::Row(RowId::new(0)))?;
    let Some(title) = shown.screen.text_bounds_inside("Parkhaus 0", row) else {
        panic!("row title not drawn inside {row:?}");
    };
    assert!(
        nearly_equal(title.center().y, row.center().y),
        "row title {title:?} is not vertically centered inside {row:?}"
    );
    Ok(())
}

#[test]
fn titled_action_buttons_center_short_titles_and_fit_long_titles() -> TestResult {
    let gap = dark_theme().spacing.gap;
    let mut msg = message();
    msg.actions = vec![action(10, "Go"), action(11, "Start navigation along route")];
    let shown = Shown::of(Template::Message(msg))?;

    let short = shown.bounds(&Part::Action(action_id(10)))?;
    let Some(short_label) = shown.screen.text_bounds_inside("Go", short) else {
        panic!("short title not drawn inside {short:?}");
    };
    assert_eq!(short.width, BUTTON);
    assert!(
        nearly_equal(short_label.center().x, short.center().x)
            && nearly_equal(short_label.center().y, short.center().y),
        "short label {short_label:?} is not centered inside {short:?}"
    );

    let long = shown.bounds(&Part::Action(action_id(11)))?;
    let Some(long_label) = shown
        .screen
        .text_bounds_inside("Start navigation along route", long)
    else {
        panic!("long title not drawn inside {long:?}");
    };
    assert!(long.width > BUTTON, "long button {long:?} did not expand");
    assert!(
        long_label.x - long.x >= gap
            && (long.x + long.width) - (long_label.x + long_label.width) >= gap,
        "long label {long_label:?} clipped inside {long:?}"
    );
    Ok(())
}
