// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod cards;
mod draw;
mod gestures;
mod icons;
mod images;
mod metrics;
mod notices;
mod part;
mod templates;
mod text;
mod turn;
mod words;

use std::error::Error;
use std::fmt;
use std::rc::Rc;

use icu_locale_core::Locale;
use icu_provider::DataError;
use lavashell_components::UiExt;
use lavashell_core::prelude::{Axis, Deferred, Dp, Insets, Modifier, Point, StreamImage, Ui};
use librehup_language::Language;
use librehup_screens_controls::{Taps, whole};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::HourCycle;
use librehup_templated_apps::{TemplateKind, TemplatedApp, TemplatedAppInteraction};

use crate::draw::{Draw, ScreenScope, ScreenVisit};
use crate::icons::TemplatedAppIcons;
use crate::text::TemplatedAppsText;

pub use cards::{SuggestionsCard, TemplatedAppCardTap, TurnCard};
pub use images::TemplateImages;
pub use metrics::CARD_WIDTH;
pub use part::Part;

#[derive(Clone)]
pub struct TemplatedAppScreens {
    icons: Rc<TemplatedAppIcons>,
    text: TemplatedAppsText,
}

pub struct ShownTemplatedApp<'a> {
    pub app: &'a TemplatedApp,
    pub images: &'a TemplateImages,
    pub map_frame: Option<&'a StreamImage>,
    pub hour_cycle: HourCycle,
    pub taps: &'a Taps<TemplatedAppInteraction>,
}

#[derive(Clone)]
pub struct ShellCover {
    pub edges: Insets,
    pub keyboard_height: Deferred<Dp>,
}

#[derive(Debug)]
pub enum TemplatedAppScreensError {
    IconsUnreadable(lavashell_lucide::Error),
    NumberFormatUnavailable(DataError),
}

impl fmt::Display for TemplatedAppScreensError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IconsUnreadable(_) => {
                formatter.write_str("the icons of templated apps are unreadable")
            }
            Self::NumberFormatUnavailable(_) => {
                formatter.write_str("the number format of the language is unavailable")
            }
        }
    }
}

impl Error for TemplatedAppScreensError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::IconsUnreadable(error) => Some(error),
            Self::NumberFormatUnavailable(error) => Some(error),
        }
    }
}

impl TemplatedAppScreens {
    /// # Errors
    /// Returns an error when an icon cannot be read or the language has no number format.
    pub fn new(locale: &Locale, language: Language) -> Result<Self, TemplatedAppScreensError> {
        Ok(Self {
            icons: Rc::new(
                TemplatedAppIcons::new().map_err(TemplatedAppScreensError::IconsUnreadable)?,
            ),
            text: TemplatedAppsText::new(locale, language)
                .map_err(TemplatedAppScreensError::NumberFormatUnavailable)?,
        })
    }

    pub fn compose(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        shown: &ShownTemplatedApp<'_>,
        cover: &ShellCover,
    ) {
        let app = shown.app;
        let visit = (app.screen.as_ref()).map(|screen| ScreenVisit::of(ui, &app.id, screen));
        let origin = Point::new(cover.edges.left, cover.edges.top);
        let draw = self.draw(theme, shown, (visit, origin));
        let kind = (app.screen.as_ref()).map(|screen| screen.template.kind());
        let screen = whole()
            .background(theme.colors.surface)
            .tag(kind.map_or_else(|| Part::Loading.tag(), |kind| Part::Template(kind).tag()));
        ui.stack(screen, |ui| {
            if kind.is_some_and(TemplateKind::shows_map) {
                draw.map(ui);
            }
            ui.layout(Axis::Vertical, whole().insets(cover.edges), |ui| {
                let uncovered = Modifier::new().weight(1.0).fill_max_width();
                ui.stack(uncovered, |ui| {
                    match &app.screen {
                        Some(screen) => draw.template(ui, &screen.template),
                        None => draw.loading(ui),
                    }
                    draw.notices(ui, app.alert.as_ref(), app.toast.as_ref());
                });
                let bottom = cover.edges.bottom;
                let extra_keyboard =
                    (cover.keyboard_height).map(move |height| (height - bottom).max(Dp::ZERO));
                let keyboard = Modifier::new().height(extra_keyboard);
                ui.spacer(Dp::ZERO, Dp::ZERO, keyboard);
            });
        });
    }

    pub fn compose_map(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        shown: &ShownTemplatedApp<'_>,
        cover: Insets,
    ) {
        let origin = Point::new(cover.left, cover.top);
        let draw = self.draw(theme, shown, (None, origin));
        ui.stack(whole(), |ui| {
            draw.map(ui);
            draw.map_visible_area(ui, cover);
        });
    }

    fn draw<'a>(
        &'a self,
        theme: &'a VehicleTheme,
        shown: &'a ShownTemplatedApp<'_>,
        (visit, map_origin): (Option<ScreenVisit>, Point),
    ) -> Draw<'a> {
        let app = shown.app;
        Draw {
            theme,
            icons: &self.icons,
            text: &self.text,
            images: shown.images,
            taps: shown.taps,
            hour_cycle: Some(shown.hour_cycle),
            map_frame: shown.map_frame,
            app_icon: app.icon.and_then(|key| shown.images.get(key)),
            scope: ScreenScope {
                app: &app.id,
                visit,
            },
            panning: false,
            map_origin,
        }
    }
}

#[cfg(test)]
mod tests;
