// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::{LazyItems, UiExt};
use lavashell_core::prelude::{
    Align, Capitalization, Key, Modifier, ProtectedText, Shortcut, State, TextAction,
    TextFieldOptions, TextHints, TextPurpose, Ui,
};
use librehup_screens_controls::{Taps, compose_icon, compose_line, compose_text, pill};
use librehup_templated_apps::{
    InputKind, KeyboardKind, Loadable, SearchTemplate, SignInInput, SignInMethod, SignInTemplate,
    TemplatedAppInteraction,
};

use crate::draw::{ActionLook, Draw};
use crate::metrics::{FIELD_HEIGHT, PHONE_NUMBER};
use crate::part::Part;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SignInPart {
    Instructions,
    Method,
    AdditionalText,
    Actions,
}

impl Draw<'_> {
    pub(super) fn search_template(&self, ui: &mut Ui, search: &SearchTemplate) {
        let spacing = self.theme.spacing;
        let row = (Modifier::new().tag(Part::Header.tag()))
            .fill_max_width()
            .gap(spacing.gap)
            .align_items(Align::Center);
        ui.row(row, |ui| {
            if let Some(action) = &search.header_action {
                self.action(ui, action, ActionLook::Header);
            }
            let (glyph, ink) = (self.icons.search, self.theme.colors.on_surface_variant);
            compose_icon(ui, glyph, spacing.icon, ink, Modifier::new());
            self.search_field(ui, search);
            if let Some(strip) = &search.action_strip {
                self.action_strip(ui, strip, &Part::ActionStrip);
            }
        });
        match &search.results {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(rows) => self.rows(ui, rows),
        }
    }

    fn search_field(&self, ui: &mut Ui, search: &SearchTemplate) {
        let tag = Part::SearchField.tag();
        let text = self.screen_state(ui, "search-text", || search.initial_text.clone());
        if search.shows_keyboard_first {
            self.focus_once(ui, &tag);
        }
        let options = TextFieldOptions {
            placeholder: (search.hint.clone()).unwrap_or_else(|| self.text.words.search.to_owned()),
            hints: TextHints {
                action: Some(TextAction::Search),
                purpose: TextPurpose::Text,
                capitalization: Capitalization::None,
            },
        };
        let submitted = text.clone();
        let field = self
            .field(tag)
            .weight(1.0)
            .accessible_name(self.text.words.search)
            .on_key(on_enter(self.taps, move || {
                TemplatedAppInteraction::SearchSubmitted(submitted.get())
            }));
        let (changed, taps) = (
            text.clone(),
            self.taps
                .wrapping(TemplatedAppInteraction::SearchTextChanged),
        );
        ui.text_field(text.get(), options, field, move |typed| {
            changed.set(typed.clone());
            taps.send(typed);
        });
    }

    fn field(&self, tag: String) -> Modifier {
        let colors = self.theme.colors;
        (Modifier::new().tag(tag))
            .height(FIELD_HEIGHT)
            .clip(pill(FIELD_HEIGHT))
            .background(colors.raised)
            .padding_xy(self.theme.spacing.gap, lavashell_core::prelude::Dp::ZERO)
            .color(colors.on_surface)
    }

    pub(super) fn sign_in_template(&self, ui: &mut Ui, sign_in: &SignInTemplate) {
        self.header(ui, &sign_in.header, sign_in.action_strip.as_ref());
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        let parts = [
            sign_in
                .instructions
                .as_ref()
                .map(|_| SignInPart::Instructions),
            Some(SignInPart::Method),
            sign_in
                .additional_text
                .as_ref()
                .map(|_| SignInPart::AdditionalText),
            Some(SignInPart::Actions),
        ];
        let parts: Vec<SignInPart> = parts.into_iter().flatten().collect();
        let items = LazyItems::sections(&parts);
        self.scrolling(ui, "sign-in", items, spacing.gap, |ui, part| {
            match part.key {
                SignInPart::Instructions => {
                    if let Some(instructions) = &sign_in.instructions {
                        let (style, ink) = (typography.title_medium, colors.on_surface);
                        compose_text(ui, instructions.clone(), style, ink, Modifier::new());
                    }
                }
                SignInPart::Method => match &sign_in.method {
                    Loadable::Loading => self.loading(ui),
                    Loadable::Loaded(method) => self.sign_in_method(ui, method),
                },
                SignInPart::AdditionalText => {
                    if let Some(text) = &sign_in.additional_text {
                        let (style, ink) = (typography.body_medium, colors.on_surface_variant);
                        compose_text(ui, text.clone(), style, ink, Modifier::new());
                    }
                }
                SignInPart::Actions => self.actions(ui, &sign_in.actions, ActionLook::Body),
            }
        });
    }

    fn sign_in_method(&self, ui: &mut Ui, method: &SignInMethod) {
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        match method {
            SignInMethod::Input(input) => self.sign_in_input(ui, input),
            SignInMethod::Pin(pin) => {
                let (style, ink) = (typography.label_large, colors.on_surface_variant);
                compose_line(ui, self.text.words.pin, style, ink, Modifier::new());
                compose_line(
                    ui,
                    pin.clone(),
                    PHONE_NUMBER,
                    colors.on_surface,
                    Modifier::new(),
                );
            }
            SignInMethod::QrCode(link) => {
                let row = Modifier::new().gap(spacing.gap).align_items(Align::Center);
                ui.row(row, |ui| {
                    let (glyph, side) = (self.icons.qr_code, FIELD_HEIGHT * 2.0);
                    compose_icon(ui, glyph, side, colors.on_surface, Modifier::new());
                    ui.column(Modifier::new().weight(1.0), |ui| {
                        let style = typography.title_medium;
                        compose_text(
                            ui,
                            self.text.words.qr_code,
                            style,
                            colors.on_surface,
                            Modifier::new(),
                        );
                        let shown = self.text.words.qr_link.with(link);
                        let (style, muted) = (typography.body_medium, colors.on_surface_variant);
                        compose_text(ui, shown, style, muted, Modifier::new());
                    });
                });
            }
            SignInMethod::Provider(action) => self.action(ui, action, ActionLook::Body),
        }
    }

    fn sign_in_input(&self, ui: &mut Ui, input: &SignInInput) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let tag = Part::SignInField.tag();
        if input.shows_keyboard_first {
            self.focus_once(ui, &tag);
        }
        let options = TextFieldOptions {
            placeholder: (input.hint.clone()).unwrap_or_else(|| self.text.words.sign_in.to_owned()),
            hints: TextHints {
                action: Some(TextAction::Done),
                purpose: text_purpose(input),
                capitalization: Capitalization::None,
            },
        };
        let field = (self.field(tag).fill_max_width()).accessible_name(self.text.words.sign_in);
        match input.kind {
            InputKind::Text => {
                let text = self.screen_state(ui, "sign-in-text", || {
                    input.default_value.clone().unwrap_or_default()
                });
                let submitted = text.clone();
                let field = field.on_key(on_enter(self.taps, move || {
                    TemplatedAppInteraction::SignInSubmitted(submitted.get())
                }));
                let changed = text.clone();
                ui.text_field(text.get(), options, field, move |typed| changed.set(typed));
            }
            InputKind::Password => {
                let secret = (self.screen_state(ui, "sign-in-secret", ProtectedText::new)).get();
                let sent = secret.clone();
                let field = field.on_key(on_enter(self.taps, move || {
                    let password = sent.take();
                    TemplatedAppInteraction::SignInSubmitted(password.expose(str::to_owned))
                }));
                ui.protected_input(secret, options, field);
            }
        }
        if let Some(error) = &input.error_message {
            let style = typography.body_medium;
            compose_text(ui, error.clone(), style, colors.danger, Modifier::new());
        }
    }

    fn focus_once(&self, ui: &mut Ui, tag: &str) {
        let focused: State<bool> = self.screen_state(ui, ("focused", tag), || false);
        if !focused.get() {
            focused.set(true);
            ui.focus_requests().focus(tag.to_owned());
        }
    }
}

const fn text_purpose(input: &SignInInput) -> TextPurpose {
    match input.keyboard {
        KeyboardKind::Default => TextPurpose::Text,
        KeyboardKind::Email => TextPurpose::Email,
        KeyboardKind::Phone => TextPurpose::Phone,
        KeyboardKind::Number => TextPurpose::Number,
    }
}

fn on_enter(
    taps: &Taps<TemplatedAppInteraction>,
    interaction: impl Fn() -> TemplatedAppInteraction + 'static,
) -> impl FnMut(Shortcut) -> bool + 'static {
    let taps = taps.wrapping(|sent| sent);
    move |shortcut| {
        let entered = shortcut == Shortcut::key(Key::Enter);
        if entered {
            taps.send(interaction());
        }
        entered
    }
}
