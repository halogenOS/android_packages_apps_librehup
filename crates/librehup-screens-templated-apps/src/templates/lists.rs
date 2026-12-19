// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::{LazyItems, UiExt};
use lavashell_core::prelude::{Align, Axis, Dp, Modifier, Ui};
use librehup_screens_controls::{compose_line, pill, state_layer};
use librehup_templated_apps::{
    Chip, GridTemplate, ListContent, ListTemplate, Loadable, PlaceListMapTemplate, Section,
    SectionItems, SectionedItemTemplate, SectionedRows, Tab, TabTemplate, TemplatedAppInteraction,
};

use crate::draw::{ActionLook, Draw, IconRole};
use crate::metrics::{STRIP_BUTTON, TAB_HEIGHT};
use crate::part::Part;

impl Draw<'_> {
    pub(super) fn list_template(&self, ui: &mut Ui, list: &ListTemplate) {
        self.header(ui, &list.header, list.action_strip.as_ref());
        match &list.content {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(ListContent::Single(rows)) => self.rows(ui, rows),
            Loadable::Loaded(ListContent::Sections(sections)) => {
                self.sectioned_rows(ui, sections);
            }
        }
        self.floating_actions(ui, &list.floating_actions);
    }

    fn sectioned_rows(&self, ui: &mut Ui, sections: &[SectionedRows]) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let gap = self.theme.spacing.gap;
        let places: Vec<usize> = (0..sections.len()).collect();
        let items = LazyItems::sections(&places);
        self.scrolling(ui, "sectioned-rows", items, gap, |ui, item| {
            let Some(section) = sections.get(item.key) else {
                return;
            };
            ui.column(Modifier::new().fill_max_width().gap(gap), |ui| {
                let style = typography.label_large;
                let ink = colors.on_surface_variant;
                compose_line(ui, section.header.clone(), style, ink, Modifier::new());
                self.row_items(ui, &section.rows);
            });
        });
    }

    pub(super) fn grid_template(&self, ui: &mut Ui, grid: &GridTemplate) {
        self.header(ui, &grid.header, grid.action_strip.as_ref());
        match &grid.grid {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(items) => self.grid(ui, items),
        }
        self.floating_actions(ui, &grid.floating_actions);
    }

    pub(super) fn tab_template(&self, ui: &mut Ui, tabs: &TabTemplate) {
        let spacing = self.theme.spacing;
        let active = tabs.active.loaded().map(|(id, _)| id);
        let bar = (Modifier::new().tag(Part::Header.tag()))
            .fill_max_width()
            .gap(spacing.gap)
            .align_items(Align::Center);
        ui.row(bar, |ui| {
            if let Some(action) = &tabs.header_action {
                self.action(ui, action, ActionLook::Header);
            }
            for tab in &tabs.tabs {
                self.tab(ui, tab, active == Some(&tab.content_id));
            }
        });
        match &tabs.active {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded((_, content)) => self.page(ui, content),
        }
    }

    fn tab(&self, ui: &mut Ui, tab: &Tab, active: bool) {
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        let (background, ink) = if active {
            (colors.primary, colors.on_primary)
        } else {
            (colors.raised, colors.on_surface)
        };
        let button = (Modifier::new().tag(Part::Tab(tab.content_id.clone()).tag()))
            .height(TAB_HEIGHT)
            .clip(pill(TAB_HEIGHT))
            .background(background)
            .padding_xy(spacing.gap, Dp::ZERO)
            .accessible_name(tab.title.clone())
            .selected(active)
            .then(state_layer(ink, pill(TAB_HEIGHT)));
        let tap = self
            .taps
            .on(TemplatedAppInteraction::SelectTab(tab.content_id.clone()));
        ui.button(button, tap, |ui| {
            ui.row(
                Modifier::new()
                    .fill_max_height()
                    .gap(spacing.gap / 2.0)
                    .align_items(Align::Center),
                |ui| {
                    if let Some(icon) = &tab.icon {
                        self.icon(ui, icon, spacing.icon, IconRole::Glyph, background, ink);
                    }
                    let style = typography.label_large;
                    compose_line(ui, tab.title.clone(), style, ink, Modifier::new());
                },
            );
        });
    }

    pub(super) fn sectioned_item_template(&self, ui: &mut Ui, template: &SectionedItemTemplate) {
        self.page_header(ui, template.header.as_ref(), None);
        match &template.sections {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(sections) => {
                let gap = self.theme.spacing.gap;
                let places: Vec<usize> = (0..sections.len()).collect();
                let items = LazyItems::sections(&places);
                self.scrolling(ui, "sections", items, gap, |ui, item| {
                    if let Some(section) = sections.get(item.key) {
                        ui.column(Modifier::new().fill_max_width().gap(gap), |ui| {
                            self.section(ui, section);
                        });
                    }
                });
            }
        }
        self.floating_actions(ui, &template.actions);
    }

    fn section(&self, ui: &mut Ui, section: &Section) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        if let Some(title) = &section.title {
            let style = typography.label_large;
            compose_line(
                ui,
                title.clone(),
                style,
                colors.on_surface_variant,
                Modifier::new(),
            );
        }
        if section_count(section) == 0 {
            return self.no_items(ui, section.no_items_message.as_deref());
        }
        match &section.items {
            SectionItems::Rows(rows) => self.row_items(ui, rows),
            SectionItems::Grid(grid) => self.grid_items(ui, grid),
            SectionItems::Chips(chips) => {
                let row = Modifier::new().gap(self.theme.spacing.gap / 2.0);
                ui.scroll(Axis::Horizontal, Modifier::new().fill_max_width(), |ui| {
                    ui.row(row, |ui| {
                        for chip in chips {
                            self.chip(ui, chip);
                        }
                    });
                });
            }
        }
    }

    fn chip(&self, ui: &mut Ui, chip: &Chip) {
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        let (background, ink) = if chip.selected {
            (colors.primary, colors.on_primary)
        } else {
            (colors.raised, colors.on_surface)
        };
        let button = (Modifier::new().tag(Part::Chip(chip.id).tag()))
            .height(STRIP_BUTTON)
            .clip(pill(STRIP_BUTTON))
            .background(background)
            .padding_xy(spacing.gap, Dp::ZERO)
            .accessible_name(chip.title.clone())
            .selected(chip.selected)
            .then(state_layer(ink, pill(STRIP_BUTTON)));
        ui.button(
            button,
            self.taps.on(TemplatedAppInteraction::TapChip(chip.id)),
            |ui| {
                ui.row(
                    Modifier::new()
                        .fill_max_height()
                        .gap(spacing.gap / 2.0)
                        .align_items(Align::Center),
                    |ui| {
                        if let Some(icon) = &chip.start_icon {
                            self.icon(ui, icon, spacing.icon, IconRole::Glyph, background, ink);
                        }
                        let style = typography.label_large;
                        compose_line(ui, chip.title.clone(), style, ink, Modifier::new());
                        if let Some(icon) = &chip.end_icon {
                            self.icon(ui, icon, spacing.icon, IconRole::Glyph, background, ink);
                        }
                    },
                );
            },
        );
    }

    pub(super) fn place_list_map_template(&self, ui: &mut Ui, places: &PlaceListMapTemplate) {
        let (strip, refreshes) = (places.action_strip.as_ref(), places.refreshes_on_request);
        self.refreshing_header(ui, &places.header, strip, refreshes);
        match &places.items {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(rows) => self.rows(ui, rows),
        }
    }
}

fn section_count(section: &Section) -> usize {
    match &section.items {
        SectionItems::Rows(rows) => rows.items.len(),
        SectionItems::Grid(grid) => grid.items.items.len(),
        SectionItems::Chips(chips) => chips.len(),
    }
}
