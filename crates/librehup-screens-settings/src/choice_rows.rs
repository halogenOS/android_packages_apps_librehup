// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::platform::LAYOUT_DIRECTION;
use lavashell_core::prelude::{
    Align, Deferred, Dp, FONT_ROLES, Modifier, NodeRef, TextAlignment, TextStyle, Ui,
};
use librehup_screens_controls::state_layer;
use librehup_settings_core::Settings;

use crate::Page;
use crate::action::SettingsAction;
use crate::choice::{ChoiceOption, ChoiceSetting};
use crate::choice_layout::ChoiceLayout;
use crate::metrics::{CHOICE_CORNERS, OPTION_CORNERS, OPTION_HORIZONTAL, OPTION_NARROWEST, ROW};
use crate::part::Part;

impl Page<'_> {
    pub(crate) fn compose_choice_row(
        &self,
        ui: &mut Ui,
        setting: ChoiceSetting,
        settings: &Settings,
    ) {
        let colors = self.theme.colors;
        let options: Vec<(ChoiceOption, NodeRef)> = (setting.options().into_iter())
            .map(|option| (option, NodeRef::new()))
            .collect();
        let (head, label) = (NodeRef::new(), NodeRef::new());
        let direction = ui.local(&LAYOUT_DIRECTION);
        let pill_nodes = options.iter().map(|(_, pill_node)| pill_node);
        let layout = ChoiceLayout::measure(&head, &label, pill_nodes, direction);
        let row = Modifier::new()
            .fill_max_width()
            .tag(Part::Row(setting).tag());
        ui.column(row, |ui| {
            let line = Modifier::new()
                .fill_max_width()
                .height(ROW)
                .align_items(Align::Center)
                .node_ref(&head);
            ui.row(line, |ui| {
                let fonts = ui.local(&FONT_ROLES);
                let name = Modifier::new().node_ref(&label).text_style(
                    self.theme
                        .typography
                        .setting
                        .style(colors.on_surface, &fonts),
                );
                ui.text(self.words.choice(setting), name);
            });
            self.compose_choice(ui, setting, &options, setting.chosen(settings), &layout);
            let under = layout.map(|layout| layout.room_under_label());
            ui.spacer(Dp::ZERO, Dp::ZERO, Modifier::new().height(under));
        });
    }

    fn compose_choice(
        &self,
        ui: &mut Ui,
        setting: ChoiceSetting,
        options: &[(ChoiceOption, NodeRef)],
        current: ChoiceOption,
        layout: &Deferred<Rc<ChoiceLayout>>,
    ) {
        let colors = self.theme.colors;
        let bounds = layout.map(|layout| layout.well());
        let well = Modifier::new()
            .out_of_flow()
            .offset(bounds.map(|well| well.x), bounds.map(|well| well.y))
            .size(
                bounds.map(|well| well.width),
                bounds.map(|well| well.height),
            )
            .clip(CHOICE_CORNERS)
            .background(colors.surface)
            .tag(Part::Choice(setting).tag());
        let label_narrowest = OPTION_NARROWEST - OPTION_HORIZONTAL * 2.0;
        let control = self.theme.typography.control;
        ui.stack(well, |ui| {
            let fonts = ui.local(&FONT_ROLES);
            for (index, (option, pill_node)) in options.iter().enumerate() {
                let option = *option;
                let chosen = option == current;
                let (surface, ink, look) = if chosen {
                    let surface = Modifier::new()
                        .clip(OPTION_CORNERS)
                        .background(colors.primary);
                    let ink = colors.on_primary;
                    (surface, ink, control.selected().style(ink, &fonts))
                } else {
                    let ink = colors.on_surface_variant;
                    (Modifier::new(), ink, control.style(ink, &fonts))
                };
                let pill_style = Modifier::new()
                    .node_ref(pill_node)
                    .fill_max_width()
                    .fill_max_height()
                    .min_size(OPTION_NARROWEST, Dp::ZERO)
                    .padding_xy(OPTION_HORIZONTAL, Dp::ZERO)
                    .align_items(Align::Center);
                let label = Modifier::new()
                    .fill_max_width()
                    .min_size(label_narrowest, Dp::ZERO)
                    .text_style(TextStyle {
                        alignment: TextAlignment::Center,
                        ..look
                    });
                let bounds = layout.map(move |layout| layout.option(index));
                let button = Modifier::new()
                    .out_of_flow()
                    .offset(bounds.map(|at| at.x), bounds.map(|at| at.y))
                    .size(bounds.map(|at| at.width), bounds.map(|at| at.height))
                    .selected(chosen)
                    .tag(Part::Option(option).tag())
                    .then(surface)
                    .then(state_layer(ink, OPTION_CORNERS));
                let action = SettingsAction::Change(option.change());
                ui.button(button, self.taps.on(action), |ui| {
                    ui.row(pill_style, |ui| ui.text(self.words.option(option), label));
                });
            }
        });
    }
}
