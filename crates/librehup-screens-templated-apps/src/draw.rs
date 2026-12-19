// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::hash::Hash;
use std::rc::Rc;

use lavashell_components::{LazyItem, LazyItems, LazyLayout, LazyList, UiExt};
use lavashell_core::prelude::{
    Align, Color, ColorInterpolation, ColorScheme, Dp, Image, ImageFit, Modifier, NonNegativeDp,
    Point, Size, State, StreamImage, Ui,
};
use librehup_screens_controls::{
    Taps, compose_centered, compose_icon, compose_line, compose_text, pill, state_layer, whole,
};
use librehup_screens_theme::{VehicleColors, VehicleTheme};
use librehup_settings_core::HourCycle;
use librehup_templated_apps::{
    Action, ActionKind, ActionStrip, Grid, GridImageSize, GridItem, Header, IconImage, ImageShape,
    ItemList, Pane, Row, RowImage, RowImageSize, RowTap, Screen, StandardIcon, TemplateColor,
    TemplateIcon, TemplateKind, TemplatedAppId, TemplatedAppInteraction,
};

use crate::icons::TemplatedAppIcons;
use crate::images::TemplateImages;
use crate::metrics::{
    BUTTON, CORNERS, GRID_IMAGE, GRID_ITEM, LARGE_ROW_IMAGE, ROW_HEIGHT, ROW_IMAGE,
    SMALL_ROW_IMAGE, SPINNER, STRIP_BUTTON,
};
use crate::part::Part;
use crate::text::TemplatedAppsText;

const GREEN: u32 = 0x43_A0_47;
const BLUE: u32 = 0x1E_88_E5;
const YELLOW: u32 = 0xF9_A8_25;

#[derive(Clone, Copy)]
pub(crate) struct Draw<'a> {
    pub theme: &'a VehicleTheme,
    pub icons: &'a TemplatedAppIcons,
    pub text: &'a TemplatedAppsText,
    pub images: &'a TemplateImages,
    pub taps: &'a Taps<TemplatedAppInteraction>,
    pub hour_cycle: Option<HourCycle>,
    pub map_frame: Option<&'a StreamImage>,
    pub app_icon: Option<&'a Image>,
    pub scope: ScreenScope<'a>,
    pub panning: bool,
    pub map_origin: Point,
}

#[derive(Clone, Copy, Hash)]
pub(crate) struct ScreenScope<'a> {
    pub app: &'a TemplatedAppId,
    pub visit: Option<ScreenVisit>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct ScreenVisit(u64);

#[derive(Clone, Copy, PartialEq)]
struct ScreenPlace {
    step: u8,
    kind: TemplateKind,
}

impl ScreenVisit {
    pub(crate) fn of(ui: &mut Ui, app: &TemplatedAppId, screen: &Screen) -> Self {
        let place = ScreenPlace {
            step: screen.step,
            kind: screen.template.kind(),
        };
        let last = (ui.state((app, "screen-visit"), || {
            Rc::new(Cell::new((place, Self(0))))
        }))
        .get();
        let (last_place, visit) = last.get();
        let visit = if last_place == place {
            visit
        } else {
            Self(visit.0.wrapping_add(1))
        };
        last.set((place, visit));
        visit
    }
}

#[derive(Clone, Copy)]
enum Glyph<'a> {
    Template(&'a TemplateIcon),
    Standard(&'static lavashell_core::prelude::Icon),
    AppIcon,
}

pub(crate) const MINIMUM_LIGHTNESS_GAP: f64 = 0.25;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ActionLook {
    Strip,
    Header,
    Body,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum IconRole {
    Glyph,
    Picture,
}

impl Draw<'_> {
    pub(crate) fn screen_state<T: 'static>(
        &self,
        ui: &mut Ui,
        name: impl Hash,
        init: impl FnOnce() -> T,
    ) -> State<T> {
        ui.state((self.scope, name), init)
    }

    pub(crate) fn scrolling<K: Clone + Eq + Hash + 'static>(
        &self,
        ui: &mut Ui,
        name: &'static str,
        items: LazyItems<'_, K>,
        gap: Dp,
        item: impl FnMut(&mut Ui, LazyItem<K>),
    ) {
        let gap = match NonNegativeDp::try_new(gap) {
            Ok(gap) => gap,
            Err(error) => return ui.fail(error),
        };
        let list = self.screen_state(ui, name, LazyList::new).get();
        let column = Modifier::new().fill_max_width().weight(1.0);
        ui.lazy_list(&list, LazyLayout::measured().gap(gap), items, column, item);
    }

    pub(crate) fn app_state<T: 'static>(
        &self,
        ui: &mut Ui,
        name: impl Hash,
        init: impl FnOnce() -> T,
    ) -> State<T> {
        ui.state((self.scope.app, name), init)
    }

    pub(crate) fn surface_color_or(&self, color: TemplateColor, default: Color) -> Color {
        match color {
            TemplateColor::Secondary => self.theme.colors.neutral_container,
            other => self.color_or(other, default),
        }
    }

    pub(crate) fn color_or(&self, color: TemplateColor, default: Color) -> Color {
        let colors = &self.theme.colors;
        match color {
            TemplateColor::Default => default,
            TemplateColor::Primary => colors.primary,
            TemplateColor::Secondary => colors.on_surface_variant,
            TemplateColor::Red => colors.danger,
            TemplateColor::Green => Color::rgb(GREEN),
            TemplateColor::Blue => Color::rgb(BLUE),
            TemplateColor::Yellow => Color::rgb(YELLOW),
            TemplateColor::Custom { light, dark } => {
                let argb = match self.theme.color_scheme() {
                    ColorScheme::Light => light,
                    ColorScheme::Dark => dark,
                };
                let [alpha, ..] = argb.to_be_bytes();
                Color::rgba(argb & 0x00FF_FFFF, alpha)
            }
        }
    }

    pub(crate) fn icon(
        &self,
        ui: &mut Ui,
        icon: &TemplateIcon,
        side: Dp,
        role: IconRole,
        background: Color,
        ink: Color,
    ) {
        let explicit_tint = icon.tint.map(|tint| {
            if tint == TemplateColor::Default {
                return ink;
            }
            let resolved =
                readable_or_ink(self.color_or(tint, ink), background, ink.with_alpha(1.0));
            resolved.with_alpha(resolved.alpha() * ink.alpha())
        });
        let glyph_ink = explicit_tint.unwrap_or(ink);
        match icon.image {
            IconImage::Standard(StandardIcon::AppIcon) => self.app_icon(ui, side, glyph_ink),
            IconImage::Standard(standard) => {
                compose_icon(
                    ui,
                    self.icons.standard(standard),
                    side,
                    glyph_ink,
                    Modifier::new(),
                );
            }
            IconImage::Picture(key) => {
                match self
                    .images
                    .resolve(key, role, explicit_tint, background, ink)
                {
                    Some(image) => picture(ui, &image, side),
                    None => ui.spacer(side, side, Modifier::new()),
                }
            }
        }
    }

    fn app_icon(&self, ui: &mut Ui, side: Dp, ink: Color) {
        match self.app_icon {
            Some(image) => picture(ui, image, side),
            None => compose_icon(ui, self.icons.app, side, ink, Modifier::new()),
        }
    }

    fn action_name(&self, action: &Action) -> String {
        let words = self.text.words;
        action.title.clone().unwrap_or_else(|| {
            match action.kind {
                ActionKind::Back => words.back,
                ActionKind::Pan => words.pan,
                ActionKind::ComposeMessage => words.compose_message,
                ActionKind::MediaPlayback => words.now_playing,
                ActionKind::Custom | ActionKind::AppIcon => "",
            }
            .to_owned()
        })
    }

    pub(crate) fn action(&self, ui: &mut Ui, action: &Action, look: ActionLook) {
        let colors = &self.theme.colors;
        let primary = action.flags.primary || look == ActionLook::Body && action.flags.default;
        let enabled = action.enabled;
        let (background, ink) = match (action.background, primary) {
            (Some(background), _) => {
                let fill = composite_over(
                    self.surface_color_or(background, colors.raised),
                    colors.raised,
                );
                (fill, readable_ink(fill, colors))
            }
            (None, true) => (colors.primary, colors.on_primary),
            (None, false) => (colors.raised, colors.on_surface),
        };
        let glyph = match (&action.icon, action.kind, self.icons.of_action(action.kind)) {
            (Some(icon), ..) => Some(Glyph::Template(icon)),
            (None, ActionKind::AppIcon, _) => Some(Glyph::AppIcon),
            (None, _, Some(icon)) => Some(Glyph::Standard(icon)),
            (None, _, None) => None,
        };
        let name = self.action_name(action);
        let side = match look {
            ActionLook::Strip | ActionLook::Header => STRIP_BUTTON,
            ActionLook::Body => BUTTON,
        };
        let title = (look == ActionLook::Body || glyph.is_none())
            .then(|| action.title.clone())
            .flatten();
        let (background, icon_background, ink) = match look {
            ActionLook::Header => (Color::TRANSPARENT, colors.surface, colors.on_surface),
            ActionLook::Strip | ActionLook::Body => (background, background, ink),
        };
        let (bounds, padding) = match title {
            Some(_) => (
                Modifier::new().min_size(side, side).height(side),
                Modifier::new().padding_xy(self.theme.spacing.gap, Dp::ZERO),
            ),
            None => (Modifier::new().size(side, side), Modifier::new()),
        };
        let button = (Modifier::new().tag(Part::Action(action.id).tag()))
            .clip(pill(side))
            .background(background)
            .accessible_name(name)
            .enabled(enabled)
            .then(state_layer(ink, pill(side)));
        let (typography, spacing) = (self.theme.typography, self.theme.spacing);
        let content_box = bounds.then(padding).align_items(Align::Center);
        let row = (Modifier::new().fill_max_height())
            .gap(spacing.gap / 2.0)
            .align_items(Align::Center);
        let icon_ink = if enabled { ink } else { ink.with_alpha(0.38) };
        ui.button(button, self.taps.on(self.tap_of(action)), |ui| {
            ui.column(content_box, |ui| {
                ui.row(row, |ui| {
                    match glyph {
                        Some(Glyph::Template(icon)) => {
                            self.icon(
                                ui,
                                icon,
                                spacing.icon,
                                IconRole::Glyph,
                                icon_background,
                                icon_ink,
                            );
                        }
                        Some(Glyph::Standard(icon)) => {
                            compose_icon(ui, icon, spacing.icon, icon_ink, Modifier::new());
                        }
                        Some(Glyph::AppIcon) => self.app_icon(ui, spacing.icon, icon_ink),
                        None => {}
                    }
                    if let Some(title) = title {
                        compose_line(ui, title, typography.label_large, icon_ink, Modifier::new());
                    }
                });
            });
        });
    }

    pub(crate) fn actions(&self, ui: &mut Ui, actions: &[Action], look: ActionLook) {
        let row = Modifier::new()
            .gap(self.theme.spacing.gap)
            .align_items(Align::Center);
        ui.row(row, |ui| {
            for action in actions {
                self.action(ui, action, look);
            }
        });
    }

    pub(crate) fn action_strip(&self, ui: &mut Ui, strip: &ActionStrip, part: &Part) {
        let row = (Modifier::new().tag(part.tag()))
            .gap(self.theme.spacing.gap / 2.0)
            .align_items(Align::Center);
        ui.row(row, |ui| {
            for action in &strip.actions {
                self.action(ui, action, ActionLook::Strip);
            }
        });
    }

    pub(crate) fn header(&self, ui: &mut Ui, header: &Header, strip: Option<&ActionStrip>) {
        self.refreshing_header(ui, header, strip, false);
    }

    pub(crate) fn refreshing_header(
        &self,
        ui: &mut Ui,
        header: &Header,
        strip: Option<&ActionStrip>,
        refreshes: bool,
    ) {
        let (typography, colors, spacing) =
            (self.theme.typography, self.theme.colors, self.theme.spacing);
        let row = (Modifier::new().tag(Part::Header.tag()))
            .fill_max_width()
            .min_size(Dp::ZERO, STRIP_BUTTON)
            .gap(spacing.gap)
            .align_items(Align::Center);
        ui.row(row, |ui| {
            if let Some(start) = &header.start {
                self.action(ui, start, ActionLook::Header);
            }
            let title = header.title.clone().unwrap_or_default();
            let style = typography.headline_small;
            compose_line(
                ui,
                title,
                style,
                colors.on_surface,
                Modifier::new().weight(1.0),
            );
            self.actions(ui, &header.end, ActionLook::Header);
            if refreshes {
                self.refresh(ui);
            }
            if let Some(strip) = strip {
                self.action_strip(ui, strip, &Part::ActionStrip);
            }
        });
    }

    fn refresh(&self, ui: &mut Ui) {
        let ink = self.theme.colors.on_surface;
        let button = (Modifier::new().tag(Part::Refresh.tag()))
            .accessible_name(self.text.words.refresh)
            .size(STRIP_BUTTON, STRIP_BUTTON)
            .clip(pill(STRIP_BUTTON))
            .then(state_layer(ink, pill(STRIP_BUTTON)));
        ui.button(
            button,
            self.taps.on(TemplatedAppInteraction::RefreshContent),
            |ui| {
                compose_centered(ui, whole(), |ui| {
                    let glyph = Modifier::new();
                    compose_icon(ui, self.icons.refresh, self.theme.spacing.icon, ink, glyph);
                });
            },
        );
    }

    pub(crate) fn loading(&self, ui: &mut Ui) {
        self.loading_with_ink(ui, self.theme.colors.primary);
    }

    pub(crate) fn loading_with_ink(&self, ui: &mut Ui, ink: Color) {
        let spinner =
            (Modifier::new().tag(Part::Loading.tag())).accessible_name(self.text.words.loading);
        compose_centered(ui, whole(), |ui| {
            compose_icon(ui, self.icons.loading, SPINNER, ink, spinner);
        });
    }

    pub(crate) fn no_items(&self, ui: &mut Ui, message: Option<&str>) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let message = message.unwrap_or(self.text.words.no_items).to_owned();
        compose_centered(ui, whole().tag(Part::NoItems.tag()), |ui| {
            compose_text(
                ui,
                message,
                typography.title_medium,
                colors.on_surface_variant,
                Modifier::new(),
            );
        });
    }

    pub(crate) fn rows(&self, ui: &mut Ui, rows: &ItemList<Row>) {
        if rows.items.is_empty() {
            return self.no_items(ui, rows.no_items_message.as_deref());
        }
        let gap = self.theme.spacing.gap / 2.0;
        self.scrolling(
            ui,
            "rows",
            LazyItems::rows(rows.items.len(), |place| place),
            gap,
            |ui, item| {
                self.row_at(ui, rows, item.index);
            },
        );
    }

    pub(crate) fn row_items(&self, ui: &mut Ui, rows: &ItemList<Row>) {
        let column = Modifier::new()
            .fill_max_width()
            .gap(self.theme.spacing.gap / 2.0);
        ui.column(column, |ui| {
            for place in 0..rows.items.len() {
                self.row_at(ui, rows, place);
            }
        });
    }

    fn row_at(&self, ui: &mut Ui, rows: &ItemList<Row>, place: usize) {
        if let Some(row) = rows.items.get(place) {
            let chosen = rows.selected.map(|selected| selected == place);
            self.row(ui, row, chosen);
        }
    }

    pub(crate) fn row(&self, ui: &mut Ui, row: &Row, chosen: Option<bool>) {
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        let enabled = row.enabled;
        let tappable = enabled && (row.tap != RowTap::None || chosen.is_some());
        let surface = (Modifier::new().tag(Part::Row(row.id).tag()))
            .fill_max_width()
            .clip(CORNERS)
            .background(colors.raised)
            .accessible_name(row.title.clone())
            .enabled(enabled);
        let content = |ui: &mut Ui| {
            let line = Modifier::new()
                .fill_max_width()
                .min_size(Dp::ZERO, ROW_HEIGHT)
                .padding_xy(spacing.gap, spacing.gap / 2.0)
                .gap(spacing.gap)
                .align_items(Align::Center);
            ui.row(line, |ui| {
                if let Some(chosen) = chosen {
                    let mark = if chosen {
                        self.icons.selected
                    } else {
                        self.icons.unselected
                    };
                    compose_icon(ui, mark, spacing.icon, colors.primary, Modifier::new());
                }
                if let Some(decoration) = row.numeric_decoration {
                    self.row_badge(ui, decoration);
                }
                if let Some(image) = &row.image {
                    self.icon(
                        ui,
                        &image.icon,
                        row_image_side(image),
                        row_image_role(image),
                        colors.raised,
                        colors.on_surface,
                    );
                }
                ui.column(Modifier::new().weight(1.0), |ui| {
                    compose_line(
                        ui,
                        row.title.clone(),
                        typography.title_medium,
                        colors.on_surface,
                        Modifier::new(),
                    );
                    for text in &row.texts {
                        compose_line(
                            ui,
                            text.clone(),
                            typography.body_medium,
                            colors.on_surface_variant,
                            Modifier::new(),
                        );
                    }
                });
                if let Some(image) = &row.end_image {
                    self.icon(
                        ui,
                        &image.icon,
                        row_image_side(image),
                        row_image_role(image),
                        colors.raised,
                        colors.on_surface,
                    );
                }
                self.actions(ui, &row.actions, ActionLook::Strip);
                if let Some(toggle) = row.toggle {
                    self.toggle(ui, row, toggle);
                }
                if row.tap == RowTap::Browses {
                    compose_icon(
                        ui,
                        self.icons.chevron,
                        spacing.icon,
                        colors.on_surface_variant,
                        Modifier::new(),
                    );
                }
            });
        };
        if tappable {
            let ink = colors.on_surface;
            ui.button(
                surface.then(state_layer(ink, CORNERS)),
                self.taps.on(TemplatedAppInteraction::SelectRow(row.id)),
                content,
            );
        } else {
            ui.stack(surface, content);
        }
    }

    fn row_badge(&self, ui: &mut Ui, decoration: u32) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let badge = Modifier::new()
            .size(ROW_IMAGE, ROW_IMAGE)
            .clip(pill(ROW_IMAGE));
        ui.stack(badge.background(colors.primary), |ui| {
            compose_centered(ui, whole(), |ui| {
                compose_line(
                    ui,
                    decoration.to_string(),
                    typography.label_large,
                    colors.on_primary,
                    Modifier::new(),
                );
            });
        });
    }

    fn toggle(&self, ui: &mut Ui, row: &Row, toggle: librehup_templated_apps::RowToggle) {
        let colors = self.theme.colors;
        let (glyph, ink) = if toggle.checked {
            (self.icons.checked, colors.primary)
        } else {
            (self.icons.unchecked, colors.on_surface_variant)
        };
        let side = STRIP_BUTTON;
        let switch = (Modifier::new().tag(Part::Toggle(row.id).tag()))
            .size(side, side)
            .clip(pill(side))
            .accessible_name(row.title.clone())
            .selected(toggle.checked)
            .enabled(row.enabled && toggle.enabled)
            .then(state_layer(ink, pill(side)));
        let flipped = TemplatedAppInteraction::ToggleRow {
            id: row.id,
            checked: !toggle.checked,
        };
        ui.button(switch, self.taps.on(flipped), |ui| {
            compose_centered(ui, whole(), |ui| {
                compose_icon(ui, glyph, side * 0.6, ink, Modifier::new());
            });
        });
    }

    pub(crate) fn grid(&self, ui: &mut Ui, grid: &Grid) {
        if grid.items.items.is_empty() {
            return self.no_items(ui, grid.items.no_items_message.as_deref());
        }
        let gap = self.theme.spacing.gap;
        let places: Vec<usize> = (0..grid.items.items.len().div_ceil(COLUMNS)).collect();
        self.scrolling(ui, "grid", LazyItems::sections(&places), gap, |ui, line| {
            if let Some(line) = grid.items.items.chunks(COLUMNS).nth(line.key) {
                self.grid_line(ui, line, grid.image_shape);
            }
        });
    }

    pub(crate) fn grid_items(&self, ui: &mut Ui, grid: &Grid) {
        let spacing = self.theme.spacing;
        ui.column(Modifier::new().fill_max_width().gap(spacing.gap), |ui| {
            for line in grid.items.items.chunks(COLUMNS) {
                self.grid_line(ui, line, grid.image_shape);
            }
        });
    }

    fn grid_line(&self, ui: &mut Ui, line: &[GridItem], shape: ImageShape) {
        let gap = self.theme.spacing.gap;
        ui.row(Modifier::new().fill_max_width().gap(gap), |ui| {
            for item in line {
                self.grid_item(ui, item, shape);
            }
        });
    }

    fn grid_item(&self, ui: &mut Ui, item: &GridItem, shape: ImageShape) {
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        let tappable = item.tappable;
        let tile = (Modifier::new().tag(Part::GridItem(item.id).tag()))
            .size(GRID_ITEM, GRID_ITEM)
            .clip(CORNERS)
            .padding(spacing.gap / 2.0)
            .accessible_name(item.title.clone().unwrap_or_default())
            .enabled(tappable);
        let content = |ui: &mut Ui| {
            let column = whole().align_items(Align::Center).gap(spacing.gap / 2.0);
            ui.column(column, |ui| {
                if item.loading {
                    let spinner = Modifier::new().tag(Part::Loading.tag());
                    compose_icon(ui, self.icons.loading, GRID_IMAGE, colors.primary, spinner);
                } else if let Some(image) = &item.image {
                    let (side, role) = match image.size {
                        GridImageSize::Icon => (GRID_IMAGE * 0.75, IconRole::Glyph),
                        GridImageSize::Large => (GRID_IMAGE, IconRole::Picture),
                    };
                    let corners = match shape {
                        ImageShape::Circle => pill(side),
                        ImageShape::Unset => Dp::ZERO,
                    };
                    ui.stack(Modifier::new().clip(corners), |ui| {
                        self.icon(
                            ui,
                            &image.icon,
                            side,
                            role,
                            colors.surface,
                            colors.on_surface,
                        );
                    });
                }
                let (title_style, text_style) = (typography.label_large, typography.label_medium);
                if let Some(line) = &item.title {
                    compose_line(
                        ui,
                        line.clone(),
                        title_style,
                        colors.on_surface,
                        Modifier::new(),
                    );
                }
                if let Some(line) = &item.text {
                    let ink = colors.on_surface_variant;
                    compose_line(ui, line.clone(), text_style, ink, Modifier::new());
                }
            });
        };
        if tappable {
            let tap = self
                .taps
                .on(TemplatedAppInteraction::SelectGridItem(item.id));
            ui.button(
                tile.then(state_layer(colors.on_surface, CORNERS)),
                tap,
                content,
            );
        } else {
            ui.stack(tile, content);
        }
    }

    pub(crate) fn pane(&self, ui: &mut Ui, pane: &Pane) {
        let spacing = self.theme.spacing;
        ui.row(
            Modifier::new()
                .fill_max_width()
                .weight(1.0)
                .gap(spacing.gap),
            |ui| {
                ui.column(Modifier::new().weight(1.0).gap(spacing.gap / 2.0), |ui| {
                    let rows = &pane.rows;
                    self.scrolling(
                        ui,
                        "pane-rows",
                        LazyItems::rows(rows.len(), |place| place),
                        spacing.gap / 2.0,
                        |ui, item| {
                            if let Some(row) = rows.get(item.index) {
                                self.row(ui, row, None);
                            }
                        },
                    );
                    self.actions(ui, &pane.actions, ActionLook::Body);
                });
                if let Some(image) = &pane.image {
                    self.icon(
                        ui,
                        image,
                        LARGE_ROW_IMAGE * 2.0,
                        IconRole::Picture,
                        self.theme.colors.surface,
                        self.theme.colors.on_surface,
                    );
                }
            },
        );
    }
}

const COLUMNS: usize = 4;

const fn row_image_side(image: &RowImage) -> Dp {
    match image.size {
        RowImageSize::ExtraSmall | RowImageSize::Icon => SMALL_ROW_IMAGE,
        RowImageSize::Small | RowImageSize::Medium => ROW_IMAGE,
        RowImageSize::Large => LARGE_ROW_IMAGE,
    }
}

const fn row_image_role(image: &RowImage) -> IconRole {
    match image.size {
        RowImageSize::ExtraSmall | RowImageSize::Icon => IconRole::Glyph,
        RowImageSize::Small | RowImageSize::Medium | RowImageSize::Large => IconRole::Picture,
    }
}

impl Draw<'_> {
    const fn tap_of(&self, action: &Action) -> TemplatedAppInteraction {
        match action.kind {
            ActionKind::Back => TemplatedAppInteraction::Back,
            ActionKind::Pan => TemplatedAppInteraction::PanModeChanged(!self.panning),
            ActionKind::Custom
            | ActionKind::AppIcon
            | ActionKind::ComposeMessage
            | ActionKind::MediaPlayback => TemplatedAppInteraction::TapAction(action.id),
        }
    }
}

fn picture(ui: &mut Ui, image: &Image, side: Dp) {
    let picture = Modifier::new().size(side, side);
    ui.image(
        image.clone(),
        Size::new(side, side),
        ImageFit::contain(),
        picture,
    );
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SurfaceInk {
    pub background: Color,
    pub ink: Color,
    pub muted: Color,
}

impl SurfaceInk {
    pub(crate) fn of(background: Color, colors: &VehicleColors) -> Self {
        let ink = readable_ink(background, colors);
        let soft = readable_or_ink(ink.with_alpha(0.76), background, ink);
        let muted = if ink == colors.on_surface {
            readable_or_ink(colors.on_surface_variant, background, soft)
        } else {
            soft
        };
        Self {
            background,
            ink,
            muted,
        }
    }

    pub(crate) fn readable_or_ink(&self, candidate: Color) -> Color {
        readable_or_ink(candidate, self.background, self.ink)
    }
}

pub(crate) fn readable_or_ink(candidate: Color, background: Color, fallback: Color) -> Color {
    if oklab_lightness_gap(composite_over(candidate, background), background)
        >= MINIMUM_LIGHTNESS_GAP
    {
        candidate
    } else {
        fallback
    }
}

pub(crate) fn composite_over(foreground: Color, backdrop: Color) -> Color {
    if foreground.alpha() >= 1.0 {
        foreground
    } else {
        backdrop.mix_in(
            foreground.with_alpha(1.0),
            foreground.alpha().clamp(0.0, 1.0),
            ColorInterpolation::LinearRgb,
        )
    }
}

pub(crate) fn oklab_lightness(color: Color) -> f64 {
    let [lightness, ..] = color.to_oklab();
    lightness
}

pub(crate) fn oklab_lightness_gap(first: Color, second: Color) -> f64 {
    (oklab_lightness(first) - oklab_lightness(second)).abs()
}

pub(crate) fn oklab_distance(first: Color, second: Color) -> f64 {
    let [l1, a1, b1] = first.to_oklab();
    let [l2, a2, b2] = second.to_oklab();
    let (dl, da, db) = (l1 - l2, a1 - a2, b1 - b2);
    (dl * dl + da * da + db * db).sqrt()
}

pub(crate) fn readable_ink(background: Color, colors: &VehicleColors) -> Color {
    if oklab_lightness_gap(colors.on_surface, background)
        >= oklab_lightness_gap(colors.surface, background)
    {
        colors.on_surface
    } else {
        colors.surface
    }
}
