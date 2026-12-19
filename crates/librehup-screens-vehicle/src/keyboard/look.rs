// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, NonNegativeDp, NumberError};
use lavashell_keyboard::{
    KeyboardIcons, KeyboardSettings, KeyboardStyle, KeyboardText, Layout, ShippedLayouts,
};
use librehup_language::Language;
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::KeyboardSettings as ChosenKeyboard;

use crate::words::Words;

const SHARE_OF_SCREEN: f64 = 0.4;

const TALLEST_PANEL: Dp = Dp::new(350.0);

pub(super) fn keyboard_icons() -> Result<KeyboardIcons, lavashell_lucide::Error> {
    Ok(KeyboardIcons {
        search: lavashell_lucide::SEARCH.icon()?,
        done: lavashell_lucide::CHECK.icon()?,
        next: lavashell_lucide::ARROW_RIGHT_TO_LINE.icon()?,
        go: lavashell_lucide::ARROW_RIGHT.icon()?,
        send: lavashell_lucide::SEND.icon()?,
        enter: lavashell_lucide::CORNER_DOWN_LEFT.icon()?,
        shift: lavashell_lucide::ARROW_BIG_UP.icon()?,
        caps_lock: lavashell_lucide::ARROW_BIG_UP_DASH.icon()?,
        delete: lavashell_lucide::DELETE.icon()?,
        globe: lavashell_lucide::GLOBE.icon()?,
        hide: lavashell_lucide::KEYBOARD_OFF.icon()?,
        active_layout: lavashell_lucide::CHECK.icon()?,
    })
}

pub(super) fn keyboard_text(language: Language) -> KeyboardText {
    let words = Words::of(language);
    let word = |word: &str| word.to_owned();
    KeyboardText {
        keyboard: word(words.keyboard),
        layouts: word(words.keyboard_layouts),
        more_letters: word(words.more_letters),
        search: word(words.search),
        done: word(words.done),
        next: word(words.next),
        go: word(words.go),
        send: word(words.send),
        enter: word(words.enter),
        symbols_label: word(words.symbols_label),
        letters_label: word(words.letters_label),
        more_symbols_label: word(words.more_symbols_label),
        symbols: word(words.symbols),
        letters: word(words.letters),
        more_symbols: word(words.more_symbols),
        shift: word(words.shift),
        delete: word(words.delete),
        globe: word(words.switch_layout),
        hide: word(words.hide_keyboard),
        space: word(words.space),
    }
}

pub(super) fn panel_height(screen_height: Dp) -> Result<NonNegativeDp, NumberError> {
    NonNegativeDp::saturating((screen_height * SHARE_OF_SCREEN).min(TALLEST_PANEL))
}

pub(super) fn chosen_layouts(chosen: &ChosenKeyboard) -> Vec<&'static Layout> {
    (chosen.added_layouts().iter())
        .filter_map(|layout| ShippedLayouts::find(layout.as_str()))
        .collect()
}

pub(super) fn preferred_layout(chosen: &ChosenKeyboard) -> Option<&'static Layout> {
    ShippedLayouts::find(chosen.preferred_layout().as_str())
}

pub(super) fn initial_layout(chosen: &ChosenKeyboard) -> Option<&'static Layout> {
    preferred_layout(chosen)
        .or_else(|| chosen_layouts(chosen).into_iter().next())
        .or_else(|| ShippedLayouts::find("en-qwerty"))
        .or_else(|| ShippedLayouts::find("en-US-qwerty"))
        .or_else(|| ShippedLayouts::ALL.first().copied())
}

pub(super) fn shown_settings(
    chosen: &ChosenKeyboard,
    shown: &KeyboardSettings,
) -> KeyboardSettings {
    KeyboardSettings {
        layouts: chosen_layouts(chosen),
        ..shown.clone()
    }
}

pub(super) fn keyboard_style(theme: &VehicleTheme) -> KeyboardStyle {
    KeyboardStyle::of(theme.color_scheme()).accent(theme.colors.primary, theme.colors.on_primary)
}
