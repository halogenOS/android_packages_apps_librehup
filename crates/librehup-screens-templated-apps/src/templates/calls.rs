// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Modifier, State, Ui};
use librehup_screens_controls::{
    compose_centered, compose_icon, compose_line, pill, state_layer, whole,
};
use librehup_templated_apps::{
    Action, InCallTemplate, KeypadKey, Loadable, TelephoneKeypadTemplate, TemplatedAppInteraction,
};

use crate::draw::{ActionLook, Draw, IconRole};
use crate::metrics::{BUTTON, KEY, KEY_SYMBOL, LARGE_ROW_IMAGE, PHONE_NUMBER};
use crate::part::Part;

impl Draw<'_> {
    pub(super) fn in_call_template(&self, ui: &mut Ui, call: &InCallTemplate) {
        self.page_header(ui, call.header.as_ref(), None);
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        match &call.caller {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(caller) => {
                let column = (Modifier::new().fill_max_width().weight(1.0))
                    .gap(spacing.gap)
                    .align_items(Align::Center);
                ui.column(column, |ui| {
                    ui.space(Modifier::new());
                    if let Some(icon) = &caller.icon {
                        self.icon(
                            ui,
                            icon,
                            LARGE_ROW_IMAGE * 1.5,
                            IconRole::Picture,
                            colors.surface,
                            colors.on_surface,
                        );
                    }
                    if let Some(title) = &caller.title {
                        let style = typography.headline_small;
                        compose_line(ui, title.clone(), style, colors.on_surface, Modifier::new());
                    }
                    for text in &caller.texts {
                        let (style, ink) = (typography.body_large, colors.on_surface_variant);
                        compose_line(ui, text.clone(), style, ink, Modifier::new());
                    }
                    ui.space(Modifier::new());
                });
            }
        }
        let row = Modifier::new().fill_max_width().align_items(Align::Center);
        ui.row(row, |ui| {
            ui.space(Modifier::new());
            self.actions(ui, &call.actions, ActionLook::Body);
            ui.space(Modifier::new());
        });
    }

    pub(super) fn telephone_keypad_template(&self, ui: &mut Ui, keypad: &TelephoneKeypadTemplate) {
        self.page_header(ui, keypad.header.as_ref(), None);
        let (colors, spacing) = (self.theme.colors, self.theme.spacing);
        let number = self.screen_state(ui, "keypad-number", || DialledNumber::of(keypad));
        if number.peek_with(|number| number.of_app != keypad.phone_number) {
            number.set(DialledNumber::of(keypad));
        }
        let shown = number.with(|number| number.dialled.clone());
        let column = (Modifier::new().fill_max_width().weight(1.0))
            .gap(spacing.gap)
            .align_items(Align::Center);
        ui.column(column, |ui| {
            let line = Modifier::new().gap(spacing.gap).align_items(Align::Center);
            ui.row(line, |ui| {
                let tag = Modifier::new().tag(Part::PhoneNumber.tag());
                let deletes = !shown.is_empty();
                compose_line(ui, shown, PHONE_NUMBER, colors.on_surface, tag);
                self.delete_digit(ui, &number, deletes);
            });
            for keys in KeypadKey::ROWS {
                ui.row(Modifier::new().gap(spacing.gap), |ui| {
                    for key in keys {
                        self.keypad_key(ui, keypad, &number, key);
                    }
                });
            }
            if let Some(action) = &keypad.primary_action {
                self.call_action(ui, action);
            }
        });
    }

    fn keypad_key(
        &self,
        ui: &mut Ui,
        keypad: &TelephoneKeypadTemplate,
        number: &State<DialledNumber>,
        key: KeypadKey,
    ) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let button = (Modifier::new().tag(Part::Key(key).tag()))
            .size(KEY, KEY)
            .clip(pill(KEY))
            .background(colors.raised)
            .then(state_layer(colors.on_surface, pill(KEY)));
        let (taps, number) = (self.taps.wrapping(|sent| sent), number.clone());
        let press = move || {
            let dialled = number.update(|number| {
                number.dialled.push(key.symbol());
                number.dialled.clone()
            });
            taps.send(TemplatedAppInteraction::DialDigit(key));
            taps.send(TemplatedAppInteraction::PhoneNumberChanged(dialled));
        };
        ui.button(button, press, |ui| {
            compose_centered(ui, whole(), |ui| {
                ui.column(Modifier::new().align_items(Align::Center), |ui| {
                    let symbol = key.symbol().to_string();
                    compose_line(ui, symbol, KEY_SYMBOL, colors.on_surface, Modifier::new());
                    if let Some(text) = keypad.key_texts.get(&key) {
                        let (style, ink) = (typography.label_medium, colors.on_surface_variant);
                        compose_line(ui, text.clone(), style, ink, Modifier::new());
                    }
                });
            });
        });
    }

    fn delete_digit(&self, ui: &mut Ui, number: &State<DialledNumber>, deletes: bool) {
        let colors = self.theme.colors;
        let button = (Modifier::new().tag(Part::DeleteDigit.tag()))
            .size(BUTTON, BUTTON)
            .clip(pill(BUTTON))
            .accessible_name(self.text.words.delete_digit)
            .enabled(deletes)
            .then(state_layer(colors.on_surface, pill(BUTTON)));
        let (taps, number) = (self.taps.wrapping(|sent| sent), number.clone());
        let tap = move || {
            let shorter =
                number.update(|number| number.dialled.pop().map(|_| number.dialled.clone()));
            if let Some(shorter) = shorter {
                taps.send(TemplatedAppInteraction::PhoneNumberChanged(shorter));
            }
        };
        ui.button(button, tap, |ui| {
            compose_centered(ui, whole(), |ui| {
                let ink = colors.on_surface_variant;
                let glyph = Modifier::new();
                compose_icon(ui, self.icons.delete, self.theme.spacing.icon, ink, glyph);
            });
        });
    }

    fn call_action(&self, ui: &mut Ui, action: &Action) {
        let named = Action {
            title: (action.title.clone()).or_else(|| Some(self.text.words.call.to_owned())),
            ..action.clone()
        };
        self.action(ui, &named, ActionLook::Body);
    }
}

struct DialledNumber {
    of_app: String,
    dialled: String,
}

impl DialledNumber {
    fn of(keypad: &TelephoneKeypadTemplate) -> Self {
        Self {
            of_app: keypad.phone_number.clone(),
            dialled: keypad.phone_number.clone(),
        }
    }
}
