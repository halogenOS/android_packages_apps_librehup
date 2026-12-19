// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Dp, FONT_ROLES, Icon, IconStyle, Image, ImageFit, Modifier, Size, TextAlignment,
    TextStyle, Ui,
};
use librehup_screens_controls::{compose_centered, compose_icon, icon_options, pill, state_layer};

use crate::Page;
use crate::action::SettingsAction;
use crate::metrics::{
    BUTTON, BUTTON_GLYPH, BUTTON_HORIZONTAL, DIVIDER, HEADING, LEADING, LEADING_GLYPH, ROW,
    ROW_GAP, SWITCH_HEIGHT, SWITCH_THUMB, SWITCH_WIDTH,
};

#[derive(Clone, Copy)]
pub(crate) enum Leading<'a> {
    Glyph(&'static Icon),
    Picture(&'a Image),
    Blank,
}

pub(crate) enum Trailing {
    Glyph {
        icon: &'static Icon,
        name: String,
        tag: String,
        action: SettingsAction,
    },
    Text {
        label: &'static str,
        tag: String,
        action: SettingsAction,
    },
    Hint {
        label: &'static str,
        tag: String,
    },
}

pub(crate) struct Item<'a> {
    pub mark: Option<bool>,
    pub leading: Option<Leading<'a>>,
    pub label: &'a str,
    pub status: Option<&'a str>,
    pub tag: String,
    pub tap: Option<SettingsAction>,
    pub selected: bool,
    pub trailing: Option<Trailing>,
}

pub(crate) struct RowList<'p, 'a> {
    page: &'p Page<'a>,
    rows: usize,
}

impl<'p, 'a> RowList<'p, 'a> {
    pub(crate) const fn new(page: &'p Page<'a>) -> Self {
        Self { page, rows: 0 }
    }

    pub(crate) fn row(&mut self, ui: &mut Ui, row: impl FnOnce(&Page<'a>, &mut Ui)) {
        if self.rows > 0 {
            self.page.compose_divider(ui);
        }
        self.rows += 1;
        row(self.page, ui);
    }

    pub(crate) fn heading(&mut self, ui: &mut Ui, text: &str) {
        self.page.compose_heading(ui, text);
        self.rows = 0;
    }
}

impl Page<'_> {
    fn compose_divider(&self, ui: &mut Ui) {
        let line = Modifier::new()
            .fill_max_width()
            .background(self.theme.colors.divider);
        ui.spacer(Dp::ZERO, DIVIDER, line);
    }

    fn compose_heading(&self, ui: &mut Ui, text: &str) {
        let colors = self.theme.colors;
        let line = Modifier::new()
            .fill_max_width()
            .height(HEADING)
            .align_items(Align::End);
        ui.row(line, |ui| {
            let fonts = ui.local(&FONT_ROLES);
            let style = self
                .theme
                .typography
                .control
                .selected()
                .style(colors.primary, &fonts);
            ui.text(text, Modifier::new().text_style(style));
        });
    }

    pub(crate) fn compose_switch_row(
        &self,
        ui: &mut Ui,
        label: &str,
        on: bool,
        tag: String,
        action: impl Fn(bool) -> SettingsAction + 'static,
    ) {
        let colors = self.theme.colors;
        let taps = self.taps.wrapping(action);
        let toggle = Modifier::new()
            .fill_max_width()
            .height(ROW)
            .tag(tag)
            .then(state_layer(colors.on_surface, Dp::ZERO));
        ui.toggle(
            on,
            toggle,
            move |on| taps.send(on),
            |ui, on| {
                let line = Modifier::new()
                    .fill_max_width()
                    .height(ROW)
                    .gap(ROW_GAP)
                    .align_items(Align::Center);
                ui.row(line, |ui| {
                    let fonts = ui.local(&FONT_ROLES);
                    let name = Modifier::new().weight(1.0).text_style(
                        self.theme
                            .typography
                            .setting
                            .style(colors.on_surface, &fonts),
                    );
                    ui.text(label, name);
                    self.compose_switch(ui, on);
                });
            },
        );
    }

    fn compose_switch(&self, ui: &mut Ui, on: bool) {
        let colors = self.theme.colors;
        let (track, thumb) = if on {
            (colors.primary, colors.on_primary)
        } else {
            (colors.neutral_container, colors.on_surface_variant)
        };
        let inset = (SWITCH_HEIGHT - SWITCH_THUMB) / 2.0;
        let well = Modifier::new()
            .size(SWITCH_WIDTH, SWITCH_HEIGHT)
            .clip(pill(SWITCH_HEIGHT))
            .background(track)
            .padding(inset)
            .align_items(Align::Center);
        ui.row(well, |ui| {
            if on {
                ui.space(Modifier::new());
            }
            let knob = Modifier::new().clip(pill(SWITCH_THUMB)).background(thumb);
            ui.spacer(SWITCH_THUMB, SWITCH_THUMB, knob);
        });
    }

    pub(crate) fn compose_item_row(&self, ui: &mut Ui, item: Item<'_>) {
        let Item {
            mark,
            leading,
            label,
            status,
            tag,
            tap,
            selected,
            trailing,
        } = item;
        let colors = self.theme.colors;
        let line = Modifier::new()
            .fill_max_width()
            .height(ROW)
            .gap(ROW_GAP)
            .align_items(Align::Center);
        let filled = Modifier::new()
            .fill_max_height()
            .gap(ROW_GAP)
            .align_items(Align::Center);
        let content = |ui: &mut Ui| {
            if let Some(chosen) = mark {
                let icon = if chosen {
                    self.icons.chosen
                } else {
                    self.icons.not_chosen
                };
                self.compose_leading(ui, Leading::Glyph(icon), chosen);
            }
            if let Some(leading) = leading {
                self.compose_leading(ui, leading, selected);
            }
            let fonts = ui.local(&FONT_ROLES);
            let name = Modifier::new().weight(1.0).text_style(
                self.theme
                    .typography
                    .setting
                    .style(colors.on_surface, &fonts),
            );
            ui.text(label, name);
            if let Some(status) = status {
                let style = self
                    .theme
                    .typography
                    .control
                    .style(colors.on_surface_variant, &fonts);
                ui.text(status, Modifier::new().text_style(style));
            }
        };
        ui.row(line.tag(tag.clone()), |ui| {
            match tap {
                Some(action) => {
                    let button = Modifier::new()
                        .weight(1.0)
                        .fill_max_height()
                        .tag(format!("{tag}-tap"))
                        .selected(selected)
                        .then(state_layer(colors.on_surface, Dp::ZERO));
                    ui.button(button, self.taps.on(action), |ui| {
                        ui.row(filled.fill_max_width(), content);
                    });
                }
                None => ui.row(filled.weight(1.0).selected(selected), content),
            }
            if let Some(trailing) = trailing {
                self.compose_trailing(ui, trailing);
            }
        });
    }

    fn compose_leading(&self, ui: &mut Ui, leading: Leading<'_>, selected: bool) {
        let colors = self.theme.colors;
        let ink = if selected {
            colors.primary
        } else {
            colors.on_surface_variant
        };
        let slot = Modifier::new().size(LEADING, LEADING);
        match leading {
            Leading::Glyph(icon) => compose_centered(ui, slot, |ui| {
                compose_icon(ui, icon, LEADING_GLYPH, ink, Modifier::new());
            }),
            Leading::Picture(picture) => {
                let disc = slot.clip(pill(LEADING));
                ui.image(
                    picture.clone(),
                    Size::new(LEADING, LEADING),
                    ImageFit::cover(),
                    disc,
                );
            }
            Leading::Blank => ui.spacer(LEADING, LEADING, Modifier::new()),
        }
    }

    fn compose_trailing(&self, ui: &mut Ui, trailing: Trailing) {
        let colors = self.theme.colors;
        match trailing {
            Trailing::Glyph {
                icon,
                name,
                tag,
                action,
            } => {
                let ink = colors.on_surface_variant;
                let button = Modifier::new()
                    .tag(tag)
                    .accessible_name(name)
                    .color(ink)
                    .clip(pill(BUTTON))
                    .padding((BUTTON - BUTTON_GLYPH) / 2.0)
                    .then(state_layer(ink, pill(BUTTON)));
                let options = icon_options(BUTTON_GLYPH, IconStyle::default());
                ui.icon_button(icon, options, button, self.taps.on(action));
            }
            Trailing::Hint { label, tag } => {
                let fonts = ui.local(&FONT_ROLES);
                let style = self.theme.typography.control.style(colors.primary, &fonts);
                ui.text(label, Modifier::new().tag(tag).text_style(style));
            }
            Trailing::Text { label, tag, action } => {
                let fonts = ui.local(&FONT_ROLES);
                let ink = colors.on_primary;
                let button = Modifier::new()
                    .tag(tag)
                    .height(BUTTON)
                    .clip(pill(BUTTON))
                    .background(colors.primary)
                    .padding_xy(BUTTON_HORIZONTAL, Dp::ZERO)
                    .then(state_layer(ink, pill(BUTTON)));
                let style = TextStyle {
                    alignment: TextAlignment::Center,
                    ..self.theme.typography.control.selected().style(ink, &fonts)
                };
                ui.button(button, self.taps.on(action), |ui| {
                    ui.row(
                        Modifier::new().fill_max_height().align_items(Align::Center),
                        |ui| {
                            ui.text(label, Modifier::new().text_style(style));
                        },
                    );
                });
            }
        }
    }
}
