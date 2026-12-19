// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Capitalization, Dp, FONT_ROLES, Modifier, State, TextAction, TextFieldOptions,
    TextHints, TextPurpose, Ui,
};
use librehup_screens_controls::{
    compose_centered, compose_icon, matching, pill, state_layer, whole,
};
use librehup_settings_core::{KeyboardChange, KeyboardLayout, Settings, SettingsChange};

use crate::Page;
use crate::action::SettingsAction;
use crate::choice::{ChoiceSetting, SwitchSetting};
use crate::layouts::{layout_name, layout_status};
use crate::metrics::ROW;
use crate::part::Part;
use crate::rows::{Item, Leading, RowList, Trailing};
use crate::tab::ShownPage;

impl Page<'_> {
    pub(crate) fn compose_keyboard(&self, ui: &mut Ui, settings: &Settings) {
        let keyboard = settings.keyboard();
        let mut rows = RowList::new(self);
        rows.heading(ui, self.words.keyboard_layouts);
        for layout in keyboard.added_layouts() {
            let preferred = layout == keyboard.preferred_layout();
            rows.row(ui, |page, ui| {
                page.compose_added_layout(ui, layout, preferred);
            });
        }
        let can_add = keyboard.offered_layouts().len() > keyboard.added_layouts().len();
        if can_add {
            rows.row(ui, |page, ui| {
                page.compose_item_row(
                    ui,
                    Item {
                        mark: None,
                        leading: Some(Leading::Glyph(page.icons.add)),
                        label: page.words.add_layout,
                        status: None,
                        tag: Part::AddLayout.tag(),
                        tap: Some(SettingsAction::Show(ShownPage::AddLayout)),
                        selected: false,
                        trailing: None,
                    },
                );
            });
        }
        rows.heading(ui, self.words.keyboard_tab);
        rows.row(ui, |page, ui| {
            page.compose_keyboard_switch(
                ui,
                SwitchSetting::AutomaticCapitals,
                keyboard.automatic_capitals(),
                KeyboardChange::AutomaticCapitals,
            );
        });
        rows.row(ui, |page, ui| {
            page.compose_keyboard_switch(
                ui,
                SwitchSetting::KeyPreview,
                keyboard.key_preview(),
                KeyboardChange::KeyPreview,
            );
        });
        rows.row(ui, |page, ui| {
            page.compose_choice_row(ui, ChoiceSetting::KeyboardPosition, settings);
        });
    }

    fn compose_keyboard_switch(
        &self,
        ui: &mut Ui,
        switch: SwitchSetting,
        on: bool,
        change: fn(bool) -> KeyboardChange,
    ) {
        self.compose_switch_row(
            ui,
            self.words.switch(switch),
            on,
            Part::Switch(switch).tag(),
            move |on| SettingsAction::Change(SettingsChange::Keyboard(change(on))),
        );
    }

    fn compose_added_layout(&self, ui: &mut Ui, layout: &KeyboardLayout, preferred: bool) {
        let name = layout_name(layout);
        let trailing = (!preferred).then(|| Trailing::Glyph {
            icon: self.icons.remove,
            name: self.words.remove_layout.with(name),
            tag: Part::RemoveLayout(layout.clone()).tag(),
            action: SettingsAction::Change(SettingsChange::Keyboard(KeyboardChange::RemoveLayout(
                layout.clone(),
            ))),
        });
        let prefer = SettingsChange::Keyboard(KeyboardChange::PreferLayout(layout.clone()));
        let status = layout_status(layout);
        self.compose_item_row(
            ui,
            Item {
                mark: Some(preferred),
                leading: None,
                label: name,
                status: status.as_deref(),
                tag: Part::Layout(layout.clone()).tag(),
                tap: (!preferred).then_some(SettingsAction::Change(prefer)),
                selected: preferred,
                trailing,
            },
        );
    }

    pub(crate) fn compose_addable_layouts(
        &self,
        ui: &mut Ui,
        settings: &Settings,
        search: &State<String>,
    ) {
        let keyboard = settings.keyboard();
        let typed = search.get();
        let mut rows = RowList::new(self);
        rows.row(ui, |page, ui| {
            page.compose_item_row(
                ui,
                Item {
                    mark: None,
                    leading: Some(Leading::Glyph(page.icons.back)),
                    label: page.words.add_layout,
                    status: None,
                    tag: Part::Back.tag(),
                    tap: (ShownPage::AddLayout.behind()).map(SettingsAction::Show),
                    selected: false,
                    trailing: None,
                },
            );
        });
        rows.row(ui, |page, ui| {
            page.compose_layout_search(ui, &typed, search);
        });
        let addable = (keyboard.offered_layouts().iter())
            .filter(|layout| !keyboard.added_layouts().contains(layout));
        let found = matching(addable, &typed, |layout| {
            let name = Cow::Borrowed(layout_name(layout));
            let status = layout_status(layout).map(Cow::Owned);
            [Some(name), status].into_iter().flatten().collect()
        });
        if found.is_empty() {
            rows.row(ui, |page, ui| {
                page.compose_item_row(
                    ui,
                    Item {
                        mark: None,
                        leading: None,
                        label: page.words.no_matching_layouts,
                        status: None,
                        tag: Part::NoMatchingLayouts.tag(),
                        tap: None,
                        selected: false,
                        trailing: None,
                    },
                );
            });
        }
        for layout in found {
            rows.row(ui, |page, ui| {
                let status = layout_status(layout);
                page.compose_item_row(
                    ui,
                    Item {
                        mark: None,
                        leading: Some(Leading::Glyph(page.icons.add)),
                        label: layout_name(layout),
                        status: status.as_deref(),
                        tag: Part::AddableLayout(layout.clone()).tag(),
                        tap: Some(SettingsAction::AddLayout(layout.clone())),
                        selected: false,
                        trailing: None,
                    },
                );
            });
        }
    }

    fn compose_layout_search(&self, ui: &mut Ui, typed: &str, search: &State<String>) {
        let (colors, spacing, words) = (self.theme.colors, self.theme.spacing, self.words);
        let touch = spacing.touch;
        let bar = Modifier::new()
            .fill_max_width()
            .height(ROW)
            .gap(spacing.gap)
            .align_items(Align::Center);
        ui.row(bar, |ui| {
            let field_row = Modifier::new()
                .weight(1.0)
                .height(touch)
                .clip(pill(touch))
                .background(colors.raised)
                .padding_xy(spacing.gap, Dp::ZERO)
                .gap(spacing.gap)
                .align_items(Align::Center);
            ui.row(field_row, |ui| {
                let ink = colors.on_surface_variant;
                compose_icon(ui, self.icons.search, spacing.icon, ink, Modifier::new());
                let fonts = ui.local(&FONT_ROLES);
                let style = self
                    .theme
                    .typography
                    .setting
                    .style(colors.on_surface, &fonts);
                let options = TextFieldOptions {
                    placeholder: words.layout_search.to_owned(),
                    hints: TextHints {
                        action: Some(TextAction::Search),
                        purpose: TextPurpose::Text,
                        capitalization: Capitalization::None,
                    },
                };
                let field = Modifier::new()
                    .tag(Part::LayoutSearch.tag())
                    .weight(1.0)
                    .accessible_name(words.layout_search)
                    .text_style(style);
                let typing = search.clone();
                ui.text_field(typed, options, field, move |text| typing.set(text));
            });
            if !typed.is_empty() {
                let clear = Modifier::new()
                    .tag(Part::LayoutSearchClear.tag())
                    .size(touch, touch)
                    .accessible_name(words.layout_search_clear)
                    .then(state_layer(colors.on_surface, pill(touch)));
                let emptying = search.clone();
                ui.button(
                    clear,
                    move || emptying.set(String::new()),
                    |ui| {
                        let ink = colors.on_surface_variant;
                        compose_centered(ui, whole(), |ui| {
                            compose_icon(ui, self.icons.remove, spacing.icon, ink, Modifier::new());
                        });
                    },
                );
            }
        });
    }
}
