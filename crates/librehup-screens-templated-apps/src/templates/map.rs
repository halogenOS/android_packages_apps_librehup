// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Dp, ImageFit, Insets, Modifier, Size, Ui};
use librehup_screens_controls::{
    Taps, compose_centered, compose_icon, compose_line, pill, state_layer, whole,
};
use librehup_templated_apps::{
    ActionStrip, Loadable, MapContent, MapControls, MapTemplate, MapTemplateContent,
    NavigationInfo, NavigationMessage, NavigationTemplate, Template, TemplatedAppInteraction,
    VisibleArea,
};
use num_traits::ToPrimitive;

use crate::draw::{ActionLook, Draw, IconRole, SurfaceInk, composite_over};
use crate::gestures::MapGestureReader;
use crate::metrics::{CORNERS, LARGE_ROW_IMAGE, PANEL_WIDTH, STRIP_BUTTON, TURN_PANEL_WIDTH};
use crate::part::Part;
use crate::turn::Turn;

struct MapOverlay<'a> {
    action_strip: Option<&'a ActionStrip>,
    map: &'a MapControls,
}

impl Draw<'_> {
    pub(super) fn map_template(&self, ui: &mut Ui, template: &Template) {
        let Some(overlay) = map_overlay(template) else {
            return;
        };
        let pan = self.app_state(ui, "pan", || false);
        let panning = pan.get();
        let (app, follows_pan_mode) = (
            self.taps.wrapping(|sent| sent),
            overlay.map.follows_pan_mode,
        );
        let taps = Taps::new(move |interaction| {
            if let TemplatedAppInteraction::PanModeChanged(on) = interaction {
                pan.set(on);
                if !follows_pan_mode {
                    return;
                }
            }
            app.send(interaction);
        });
        let draw = Draw {
            taps: &taps,
            panning,
            ..*self
        };
        let (spacing, density) = (self.theme.spacing, ui.viewport().density.get());
        ui.stack(whole(), |ui| {
            let row = whole().padding(spacing.page).gap(spacing.gap);
            ui.row(row, |ui| {
                let panel_width = if panning {
                    None
                } else {
                    draw.map_panel(ui, template)
                };
                let start = self.map_origin.x
                    + spacing.page
                    + panel_width.map_or(Dp::ZERO, |width| width + spacing.gap);
                let top = self.map_origin.y + spacing.page;
                draw.visible_area(ui, start, top, density);
                draw.map_buttons(ui, &overlay, panning);
            });
        });
    }

    pub(crate) fn map(&self, ui: &mut Ui) {
        let density = ui.viewport().density.get();
        ui.stack(whole().tag(Part::Map.tag()), |ui| {
            self.map_surface(ui, density);
        });
    }

    pub(crate) fn map_visible_area(&self, ui: &mut Ui, cover: Insets) {
        let (page, density) = (self.theme.spacing.page, ui.viewport().density.get());
        let uncovered = Insets {
            left: cover.left + page,
            top: cover.top + page,
            right: cover.right + page,
            bottom: cover.bottom + page,
        };
        ui.row(whole().insets(uncovered), |ui| {
            self.visible_area(
                ui,
                self.map_origin.x + page,
                self.map_origin.y + page,
                density,
            );
        });
    }

    fn map_surface(&self, ui: &mut Ui, density: f64) {
        let reader = self.app_state(ui, "map-gestures", || {
            Rc::new(RefCell::new(MapGestureReader::default()))
        });
        let reader = reader.get();
        let (touches, pinches) = (Rc::clone(&reader), reader);
        let (on_touch, on_pinch) = (
            self.taps.wrapping(TemplatedAppInteraction::MapGesture),
            self.taps.wrapping(TemplatedAppInteraction::MapGesture),
        );
        let surface = (whole().tag(Part::MapSurface.tag()))
            .on_pointer(move |input| {
                if let Some(gesture) = touches.borrow_mut().read(input, density) {
                    on_touch.send(gesture);
                }
            })
            .on_transform(move |input| {
                if let Some(gesture) = pinches.borrow_mut().transform(input, density) {
                    on_pinch.send(gesture);
                }
            });
        let (frame, empty) = (self.map_frame.cloned(), self.theme.colors.well);
        ui.stack(surface.background(empty), |ui| {
            if let Some(frame) = frame {
                ui.stream(frame, Size::ZERO, ImageFit::cover(), whole());
            }
        });
    }

    fn map_panel(&self, ui: &mut Ui, template: &Template) -> Option<Dp> {
        match template {
            Template::Navigation(navigation) => self.turn_panel(ui, navigation),
            Template::MapWithContent(map) => {
                self.content_panel(ui, |ui| match map.content.as_ref() {
                    MapContent::List(list) => self.list_template(ui, list),
                    MapContent::Grid(grid) => self.grid_template(ui, grid),
                    MapContent::Pane(pane) => self.pane_template(ui, pane),
                    MapContent::Message(message) => self.message_template(ui, message),
                    MapContent::SectionedItem(items) => self.sectioned_item_template(ui, items),
                });
                Some(PANEL_WIDTH)
            }
            Template::Map(map) => self.map_content_panel(ui, map),
            Template::PlaceListNavigation(places) => {
                self.content_panel(ui, |ui| {
                    let refreshes = places.refreshes_on_request;
                    self.refreshing_header(ui, &places.header, None, refreshes);
                    self.loadable_rows(ui, &places.items);
                });
                Some(PANEL_WIDTH)
            }
            Template::RoutePreviewNavigation(routes) => {
                self.content_panel(ui, |ui| {
                    self.header(ui, &routes.header, None);
                    self.loadable_rows(ui, &routes.items);
                    if let Some(navigate) = &routes.navigate {
                        self.action(ui, navigate, ActionLook::Body);
                    }
                });
                Some(PANEL_WIDTH)
            }
            Template::PlaceListMap(_)
            | Template::List(_)
            | Template::Grid(_)
            | Template::Pane(_)
            | Template::Message(_)
            | Template::LongMessage(_)
            | Template::Search(_)
            | Template::SignIn(_)
            | Template::Tab(_)
            | Template::SectionedItem(_)
            | Template::MediaPlayback(_)
            | Template::InCall(_)
            | Template::TelephoneKeypad(_) => None,
        }
    }

    fn map_content_panel(&self, ui: &mut Ui, map: &MapTemplate) -> Option<Dp> {
        if map.header.is_none() && map.content.is_none() {
            return None;
        }
        self.content_panel(ui, |ui| {
            self.page_header(ui, map.header.as_ref(), None);
            match &map.content {
                Some(MapTemplateContent::Pane(Loadable::Loading)) => self.loading(ui),
                Some(MapTemplateContent::Pane(Loadable::Loaded(pane))) => self.pane(ui, pane),
                Some(MapTemplateContent::Items(rows)) => self.rows(ui, rows),
                None => {}
            }
        });
        Some(PANEL_WIDTH)
    }

    fn loadable_rows(
        &self,
        ui: &mut Ui,
        rows: &Loadable<librehup_templated_apps::ItemList<librehup_templated_apps::Row>>,
    ) {
        match rows {
            Loadable::Loading => self.loading(ui),
            Loadable::Loaded(rows) => self.rows(ui, rows),
        }
    }

    fn content_panel(&self, ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
        let spacing = self.theme.spacing;
        let panel = (Modifier::new().tag(Part::Panel.tag()))
            .width(PANEL_WIDTH)
            .fill_max_height()
            .clip(CORNERS)
            .background(self.theme.colors.surface)
            .padding(spacing.gap)
            .gap(spacing.gap);
        ui.column(panel, content);
    }

    fn turn_panel(&self, ui: &mut Ui, navigation: &NavigationTemplate) -> Option<Dp> {
        if navigation.info.is_none() && navigation.destination_estimate.is_none() {
            return None;
        }
        let (colors, spacing) = (self.theme.colors, self.theme.spacing);
        let surface = colors.surface;
        let raw_background =
            (navigation.background).map_or(surface, |color| self.surface_color_or(color, surface));
        let background = composite_over(raw_background, surface);
        let surface_ink = SurfaceInk::of(background, &colors);
        let column = Modifier::new().width(TURN_PANEL_WIDTH).fill_max_height();
        ui.column(column, |ui| {
            let panel = (Modifier::new().tag(Part::TurnPanel.tag()))
                .width(TURN_PANEL_WIDTH)
                .clip(CORNERS)
                .background(background)
                .padding(spacing.gap)
                .gap(spacing.gap);
            ui.column(panel, |ui| {
                let arrival = navigation.destination_estimate.as_ref();
                match &navigation.info {
                    Some(NavigationInfo::Routing(Loadable::Loading)) => {
                        self.loading_with_ink(ui, surface_ink.readable_or_ink(colors.primary));
                    }
                    Some(NavigationInfo::Routing(Loadable::Loaded(routing))) => {
                        let turn = Turn {
                            step: &routing.current_step,
                            distance: Some(routing.current_distance),
                            next: routing.next_step.as_ref(),
                            arrival: None,
                        };
                        self.turn(ui, &turn, surface_ink);
                        if let Some(junction) = &routing.junction_image {
                            self.icon(
                                ui,
                                junction,
                                LARGE_ROW_IMAGE * 2.0,
                                IconRole::Picture,
                                surface_ink.background,
                                surface_ink.ink,
                            );
                        }
                    }
                    Some(NavigationInfo::Message(message)) => {
                        self.navigation_message(ui, message, surface_ink);
                    }
                    None => {}
                }
                if let Some(arrival) = arrival {
                    self.arrival(ui, arrival, surface_ink);
                }
            });
        });
        Some(TURN_PANEL_WIDTH)
    }

    fn navigation_message(&self, ui: &mut Ui, message: &NavigationMessage, surface: SurfaceInk) {
        let (spacing, typography) = (self.theme.spacing, self.theme.typography);
        let row = Modifier::new()
            .fill_max_width()
            .gap(spacing.gap)
            .align_items(Align::Center);
        ui.row(row, |ui| {
            if let Some(image) = &message.image {
                self.icon(
                    ui,
                    image,
                    LARGE_ROW_IMAGE,
                    IconRole::Picture,
                    surface.background,
                    surface.ink,
                );
            }
            ui.column(Modifier::new().weight(1.0), |ui| {
                let style = typography.title_medium;
                compose_line(
                    ui,
                    message.title.clone(),
                    style,
                    surface.ink,
                    Modifier::new(),
                );
                if let Some(text) = &message.text {
                    let style = typography.body_medium;
                    compose_line(ui, text.clone(), style, surface.muted, Modifier::new());
                }
            });
        });
    }

    fn visible_area(&self, ui: &mut Ui, start: Dp, top: Dp, density: f64) {
        let reported = (self.app_state(ui, "visible-area", || Rc::new(Cell::new(None)))).get();
        let taps = self
            .taps
            .wrapping(TemplatedAppInteraction::VisibleAreaChanged);
        let area = (Modifier::new().tag(Part::VisibleArea.tag()))
            .weight(1.0)
            .fill_max_height()
            .on_measure(move |size| {
                let Some(area) = visible_area(start, top, size, density) else {
                    return;
                };
                if reported.replace(Some(area)) != Some(area) {
                    taps.send(area);
                }
            });
        ui.spacer(Dp::ZERO, Dp::ZERO, area);
    }

    fn map_buttons(&self, ui: &mut Ui, overlay: &MapOverlay<'_>, panning: bool) {
        let spacing = self.theme.spacing;
        let column = (Modifier::new().fill_max_height())
            .gap(spacing.gap)
            .align_items(Align::End);
        ui.column(column, |ui| {
            if let Some(strip) = overlay.action_strip.filter(|_| !panning) {
                self.action_strip(ui, strip, &Part::ActionStrip);
            }
            ui.space(Modifier::new());
            if let Some(strip) = &overlay.map.action_strip {
                let column = (Modifier::new().tag(Part::MapActionStrip.tag()))
                    .gap(spacing.gap / 2.0)
                    .align_items(Align::End);
                ui.column(column, |ui| {
                    for action in &strip.actions {
                        self.action(ui, action, ActionLook::Strip);
                    }
                });
            }
            if panning {
                self.pan_switch(ui);
            }
        });
    }

    fn pan_switch(&self, ui: &mut Ui) {
        let colors = self.theme.colors;
        let button = (Modifier::new().tag(Part::PanSwitch.tag()))
            .size(STRIP_BUTTON, STRIP_BUTTON)
            .clip(pill(STRIP_BUTTON))
            .background(colors.primary)
            .accessible_name(self.text.words.end_pan)
            .then(state_layer(colors.on_primary, pill(STRIP_BUTTON)));
        ui.button(
            button,
            self.taps.on(TemplatedAppInteraction::PanModeChanged(false)),
            |ui| {
                compose_centered(ui, whole(), |ui| {
                    let ink = colors.on_primary;
                    compose_icon(
                        ui,
                        self.icons.dismiss,
                        self.theme.spacing.icon,
                        ink,
                        Modifier::new(),
                    );
                });
            },
        );
    }
}

fn map_overlay(template: &Template) -> Option<MapOverlay<'_>> {
    let (action_strip, map) = match template {
        Template::Navigation(navigation) => (navigation.action_strip.as_ref(), &navigation.map),
        Template::MapWithContent(map) => (map.action_strip.as_ref(), &map.map),
        Template::Map(map) => (map.action_strip.as_ref(), &map.map),
        Template::PlaceListNavigation(places) => (places.action_strip.as_ref(), &places.map),
        Template::RoutePreviewNavigation(routes) => (routes.action_strip.as_ref(), &routes.map),
        Template::PlaceListMap(_)
        | Template::List(_)
        | Template::Grid(_)
        | Template::Pane(_)
        | Template::Message(_)
        | Template::LongMessage(_)
        | Template::Search(_)
        | Template::SignIn(_)
        | Template::Tab(_)
        | Template::SectionedItem(_)
        | Template::MediaPlayback(_)
        | Template::InCall(_)
        | Template::TelephoneKeypad(_) => return None,
    };
    Some(MapOverlay { action_strip, map })
}

fn visible_area(start: Dp, top: Dp, size: Size, density: f64) -> Option<VisibleArea> {
    let pixels = |dp: Dp| (dp.get() * density).round().to_i32();
    let (left, top) = (pixels(start)?, pixels(top)?);
    Some(VisibleArea {
        left,
        top,
        right: left.checked_add(pixels(size.width)?)?,
        bottom: top.checked_add(pixels(size.height)?)?,
    })
}
