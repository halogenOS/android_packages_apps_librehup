// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Dp, Modifier, Point, Ui};
use librehup_screens_controls::{Taps, compose_icon, compose_line, state_layer};
use librehup_screens_theme::VehicleTheme;
use librehup_screens_vehicle_home::CardContent;
use librehup_settings_core::HourCycle;
use librehup_templated_apps::{
    ImageKey, Suggestion, TemplatedAppCatalog, TemplatedAppId, TemplatedAppInteraction, Trip,
};

use crate::TemplatedAppScreens;
use crate::draw::{Draw, IconRole, ScreenScope, SurfaceInk};
use crate::images::TemplateImages;
use crate::metrics::{CARD_WIDTH, CORNERS, ROW_IMAGE};
use crate::part::Part;
use crate::turn::Turn;

#[derive(Clone, Debug, PartialEq)]
pub enum TemplatedAppCardTap {
    Open(TemplatedAppId),
    Interact {
        app: TemplatedAppId,
        interaction: TemplatedAppInteraction,
    },
}

pub struct TurnCard {
    screens: TemplatedAppScreens,
    app: TemplatedAppId,
    icon: Option<ImageKey>,
    trip: Trip,
    images: TemplateImages,
    hour_cycle: HourCycle,
    taps: Taps<TemplatedAppCardTap>,
}

pub struct SuggestionsCard {
    screens: TemplatedAppScreens,
    suggestions: Vec<SuggestionOfApp>,
    images: TemplateImages,
    taps: Taps<TemplatedAppCardTap>,
}

impl TemplatedAppScreens {
    #[must_use]
    pub fn turn_card(
        &self,
        catalog: &TemplatedAppCatalog,
        images: TemplateImages,
        hour_cycle: HourCycle,
        taps: Taps<TemplatedAppCardTap>,
    ) -> Option<TurnCard> {
        let navigating = catalog.navigating()?;
        Some(TurnCard {
            screens: self.clone(),
            app: navigating.id.clone(),
            icon: navigating.icon,
            trip: navigating.trip.clone()?,
            images,
            hour_cycle,
            taps,
        })
    }

    #[must_use]
    pub fn suggestions_card(
        &self,
        catalog: &TemplatedAppCatalog,
        include_app: impl Fn(&TemplatedAppId) -> bool,
        images: TemplateImages,
        taps: Taps<TemplatedAppCardTap>,
    ) -> Option<SuggestionsCard> {
        let suggestions: Vec<SuggestionOfApp> = (catalog.suggestions())
            .filter(|(app, _)| include_app(&app.id))
            .map(|(app, suggestion)| SuggestionOfApp {
                app: app.id.clone(),
                icon: app.icon,
                suggestion: suggestion.clone(),
            })
            .collect();
        (!suggestions.is_empty()).then(|| SuggestionsCard {
            screens: self.clone(),
            suggestions,
            images,
            taps,
        })
    }

    fn card_draw<'a>(
        &'a self,
        theme: &'a VehicleTheme,
        (app, icon): (&'a TemplatedAppId, Option<ImageKey>),
        images: &'a TemplateImages,
        hour_cycle: Option<HourCycle>,
        taps: &'a Taps<TemplatedAppInteraction>,
    ) -> Draw<'a> {
        Draw {
            theme,
            icons: &self.icons,
            text: &self.text,
            images,
            taps,
            hour_cycle,
            map_frame: None,
            app_icon: icon.and_then(|key| images.get(key)),
            scope: ScreenScope { app, visit: None },
            panning: false,
            map_origin: Point::new(Dp::ZERO, Dp::ZERO),
        }
    }
}

struct SuggestionOfApp {
    app: TemplatedAppId,
    icon: Option<ImageKey>,
    suggestion: Suggestion,
}

fn interacting(
    taps: &Taps<TemplatedAppCardTap>,
    app: &TemplatedAppId,
) -> Taps<TemplatedAppInteraction> {
    let app = app.clone();
    taps.wrapping(move |interaction| TemplatedAppCardTap::Interact {
        app: app.clone(),
        interaction,
    })
}

fn card(theme: &VehicleTheme, part: &Part) -> Modifier {
    (Modifier::new().tag(part.tag()))
        .min_size(CARD_WIDTH, Dp::ZERO)
        .fill_max_width()
        .padding(theme.spacing.gap)
}

impl CardContent for TurnCard {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme) {
        let taps = interacting(&self.taps, &self.app);
        let app = (&self.app, self.icon);
        let draw = (self.screens).card_draw(theme, app, &self.images, Some(self.hour_cycle), &taps);
        let surface_ink = SurfaceInk::of(theme.colors.surface, &theme.colors);
        let card = card(theme, &Part::TurnCard).then(state_layer(theme.colors.on_surface, CORNERS));
        let open = self.taps.on(TemplatedAppCardTap::Open(self.app.clone()));
        let trip = &self.trip;
        ui.button(card, open, |ui| match &trip.current_step {
            Some(step) => {
                let turn = Turn {
                    step,
                    distance: (trip.step_estimate.as_ref())
                        .and_then(|estimate| estimate.remaining_distance),
                    next: None,
                    arrival: trip.destination_estimate.as_ref(),
                };
                draw.turn(ui, &turn, surface_ink);
            }
            None if trip.loading => draw.loading(ui),
            None => {
                let column = Modifier::new().fill_max_width().gap(theme.spacing.gap);
                ui.column(column, |ui| {
                    if let Some(road) = &trip.current_road {
                        let (style, ink) = (theme.typography.title_medium, theme.colors.on_surface);
                        compose_line(ui, road.clone(), style, ink, Modifier::new());
                    }
                    if let Some(arrival) = &trip.destination_estimate {
                        draw.arrival(ui, arrival, surface_ink);
                    }
                });
            }
        });
    }

    fn preferred_width(&self) -> Option<Dp> {
        Some(CARD_WIDTH)
    }
}

impl CardContent for SuggestionsCard {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme) {
        let (colors, spacing, typography) = (theme.colors, theme.spacing, theme.typography);
        let words = self.screens.text.words;
        ui.column(card(theme, &Part::SuggestionsCard).gap(spacing.gap), |ui| {
            let (style, ink) = (typography.label_large, colors.on_surface_variant);
            compose_line(ui, words.suggestions_card, style, ink, Modifier::new());
            for (place, shown) in self.suggestions.iter().enumerate() {
                let (app, suggestion) = (&shown.app, &shown.suggestion);
                let taps = interacting(&self.taps, app);
                let draw =
                    (self.screens).card_draw(theme, (app, shown.icon), &self.images, None, &taps);
                let button = (Modifier::new().tag(Part::Suggestion(place).tag()))
                    .fill_max_width()
                    .accessible_name(suggestion.title.clone())
                    .then(state_layer(colors.on_surface, CORNERS));
                let tap = taps.on(TemplatedAppInteraction::TapAction(suggestion.action));
                ui.button(button, tap, |ui| {
                    let line = Modifier::new()
                        .fill_max_width()
                        .gap(spacing.gap)
                        .align_items(Align::Center);
                    ui.row(line, |ui| {
                        if let Some(icon) = &suggestion.icon {
                            draw.icon(
                                ui,
                                icon,
                                ROW_IMAGE,
                                IconRole::Glyph,
                                colors.surface,
                                colors.on_surface,
                            );
                        } else {
                            let glyph = self.screens.icons.sparkles;
                            compose_icon(ui, glyph, ROW_IMAGE, colors.primary, Modifier::new());
                        }
                        ui.column(Modifier::new().weight(1.0), |ui| {
                            let style = typography.title_medium;
                            compose_line(
                                ui,
                                suggestion.title.clone(),
                                style,
                                colors.on_surface,
                                Modifier::new(),
                            );
                            if let Some(subtitle) = &suggestion.subtitle {
                                let (style, ink) =
                                    (typography.body_medium, colors.on_surface_variant);
                                compose_line(ui, subtitle.clone(), style, ink, Modifier::new());
                            }
                        });
                    });
                });
            }
        });
    }

    fn preferred_width(&self) -> Option<Dp> {
        Some(CARD_WIDTH)
    }
}
