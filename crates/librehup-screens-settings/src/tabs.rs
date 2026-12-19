// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Dp, FONT_ROLES, IconStyle, Modifier, NodeRef, Role, ScrollState, Ui,
};
use librehup_screens_controls::{icon_options, state_layer};

use crate::action::SettingsAction;
use crate::metrics::{
    INDICATOR, INDICATOR_CORNERS, INDICATOR_SHARE, TAB, TAB_HORIZONTAL, TAB_ICON, TAB_ICON_GAP,
};
use crate::part::Part;
use crate::tab::{SettingsTab, ShownPage};
use crate::{Page, role};

impl Page<'_> {
    pub(crate) fn compose_tabs(&self, ui: &mut Ui, open: SettingsTab) {
        let scroll = ui
            .state("tabs", || ScrollState::new(Axis::Horizontal))
            .peek();
        let tab_list = Modifier::new()
            .fill_max_width()
            .height(TAB)
            .tag(Part::Tabs.tag())
            .semantics(role(Role::TabList));
        ui.scroll(scroll, tab_list, |ui| {
            ui.row(Modifier::new(), |ui| {
                for tab in SettingsTab::ranked() {
                    self.compose_tab(ui, tab, tab == open);
                }
            });
        });
    }

    fn compose_tab(&self, ui: &mut Ui, tab: SettingsTab, open: bool) {
        let colors = self.theme.colors;
        let ink = if open {
            colors.primary
        } else {
            colors.on_surface_variant
        };
        let label = NodeRef::new();
        let button = Modifier::new()
            .align_items(Align::Center)
            .semantics(role(Role::Tab))
            .selected(open)
            .tag(Part::Tab(tab).tag())
            .then(state_layer(ink, INDICATOR_CORNERS));
        let action = SettingsAction::Show(ShownPage::Tab(tab));
        ui.button(button, self.taps.on(action), |ui| {
            ui.column(Modifier::new().align_items(Align::Center), |ui| {
                let content = Modifier::new()
                    .node_ref(&label)
                    .height(TAB - INDICATOR)
                    .padding_xy(TAB_HORIZONTAL, Dp::ZERO)
                    .gap(TAB_ICON_GAP)
                    .align_items(Align::Center);
                ui.row(content, |ui| {
                    let icon = icon_options(TAB_ICON, IconStyle::default());
                    ui.icon(self.icons.tab(tab), icon, Modifier::new().color(ink));
                    let fonts = ui.local(&FONT_ROLES);
                    let typography = self.theme.typography.control;
                    let name = if open {
                        typography.selected().style(ink, &fonts)
                    } else {
                        typography.style(ink, &fonts)
                    };
                    ui.text(self.words.tab(tab), Modifier::new().text_style(name));
                });
                let bar = if open {
                    Modifier::new()
                        .width(label.width().map(|width| width * INDICATOR_SHARE))
                        .clip(INDICATOR_CORNERS)
                        .background(colors.primary)
                } else {
                    Modifier::new()
                };
                ui.spacer(Dp::ZERO, INDICATOR, bar);
            });
        });
    }
}
