// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use icu_locale_core::Locale;
use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Color, Icon, Insets, Modifier, Rect, State, Ui};
use librehup_language::Language;
use librehup_screens_controls::{
    compose_centered, compose_icon, compose_text, pill, state_layer, whole,
};
use librehup_screens_theme::{PartLook, VehicleTheme};
use librehup_shell_model::{CardId, CardName, IncludedAppKey, ProviderId};
use librehup_vehicle_apps::{
    AppBuildError, AppCard, AppPage, CardSwitch, DriverSide, PageArea, UnitNames, VehicleApp,
};
use librehup_vehicle_data::VehicleDataSubscriber;
use librehup_vitals_app::{CoordinateFormat, CoordinateFormatError, ShownVitals};

use crate::cluster::{Cluster, Loops, VitalsCard};
use crate::copy::VitalsText;
use crate::feed::VitalsFeed;
use crate::gauge::Gauge;
use crate::icons::VitalsIcons;
use crate::metrics::CORNER_BUTTON;
use crate::part::Part;

const PROVIDER: &str = "librehup:vehicle-vitals";
const CARD: &str = "vitals";
const HOME_KEY: &str = "vehicle-vitals";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum VitalsView {
    Cluster,
    Gauge,
}

impl VitalsView {
    const fn other(self) -> Self {
        match self {
            Self::Cluster => Self::Gauge,
            Self::Gauge => Self::Cluster,
        }
    }

    const fn look(self, shows_vitals: bool) -> PartLook {
        match (self, shows_vitals) {
            (Self::Cluster, true) => PartLook::Night,
            (Self::Cluster, false) | (Self::Gauge, _) => PartLook::Vehicle,
        }
    }
}

struct VitalsPage {
    feed: Rc<VitalsFeed>,
    view: State<VitalsView>,
    coordinates: CoordinateFormat,
    text: VitalsText,
    icons: VitalsIcons,
    loops: Loops,
}

impl AppPage for VitalsPage {
    fn compose(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        area: &PageArea,
        card: Option<&CardSwitch>,
    ) {
        let shown = self.feed.shown(area.units);
        let view = self.view.get();
        ui.stack(whole().background(theme.colors.surface), |ui| {
            if let Some(shown) = shown {
                self.compose_view(ui, theme, (view, &shown), area);
            } else {
                let page = whole().insets(area.content);
                compose_empty_state(ui, theme, (self.icons.gauge, self.text.words.empty), page);
            }
            ui.stack(whole().insets(area.content), |ui| {
                self.compose_corner_buttons(ui, theme, view, card, area.driver_side);
            });
        });
    }

    fn look(&self) -> PartLook {
        self.view.get().look(self.feed.has_vitals())
    }

    fn follow_sources(&self) {
        self.feed.follow();
    }
}

impl VitalsPage {
    fn compose_view(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        (view, shown): (VitalsView, &ShownVitals),
        area: &PageArea,
    ) {
        match view {
            VitalsView::Cluster => {
                let cluster = Cluster {
                    theme,
                    text: &self.text,
                    icons: &self.icons,
                    loops: &self.loops,
                };
                cluster.compose(ui, shown, area);
            }
            VitalsView::Gauge => {
                let under_button = Insets {
                    top: area.content.top + CORNER_BUTTON + theme.spacing.gap,
                    ..area.content
                };
                let room = Rect::from_size(area.size).inset(under_button).size();
                let gauge = Gauge {
                    theme,
                    text: &self.text,
                    icons: &self.icons,
                    coordinates: &self.coordinates,
                    driver_side: area.driver_side,
                };
                ui.column(whole().insets(under_button), |ui| {
                    gauge.compose(ui, shown, room);
                });
            }
        }
    }

    fn compose_corner_buttons(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        view: VitalsView,
        card: Option<&CardSwitch>,
        driver_side: DriverSide,
    ) {
        let corners = vec![Corner::ViewSwitch, Corner::Between, Corner::CardSwitch];
        ui.row(Modifier::new().fill_max_width(), |ui| {
            for corner in driver_side.left_to_right(corners) {
                match corner {
                    Corner::ViewSwitch => self.compose_view_switch(ui, theme, view.other()),
                    Corner::Between => ui.space(Modifier::new()),
                    Corner::CardSwitch => {
                        if let Some(card) = card {
                            self.compose_card_switch(ui, theme, card);
                        }
                    }
                }
            }
        });
    }

    fn compose_view_switch(&self, ui: &mut Ui, theme: &VehicleTheme, next: VitalsView) {
        let button = CornerButton {
            part: Part::ViewSwitch,
            name: self.text.show_view(next),
            glyph: self.icons.view(next),
            background: theme.colors.raised,
            ink: theme.colors.on_surface,
        };
        let view = self.view.clone();
        button.compose(ui, theme, move || view.set(next));
    }

    fn compose_card_switch(&self, ui: &mut Ui, theme: &VehicleTheme, card: &CardSwitch) {
        let (colors, on_home) = (theme.colors, card.is_on_home());
        let (background, ink) = if on_home {
            (colors.primary, colors.on_primary)
        } else {
            (colors.raised, colors.on_surface)
        };
        let button = CornerButton {
            part: Part::CardSwitch,
            name: self.text.card_switch(on_home),
            glyph: self.icons.house_plus,
            background,
            ink,
        };
        let card = card.clone();
        button.compose(ui, theme, move || card.toggle());
    }
}

enum Corner {
    ViewSwitch,
    Between,
    CardSwitch,
}

struct CornerButton {
    part: Part,
    name: &'static str,
    glyph: &'static Icon,
    background: Color,
    ink: Color,
}

impl CornerButton {
    fn compose(self, ui: &mut Ui, theme: &VehicleTheme, on_tap: impl FnMut() + 'static) {
        let disc = Modifier::new()
            .tag(self.part.tag())
            .size(CORNER_BUTTON, CORNER_BUTTON)
            .clip(pill(CORNER_BUTTON))
            .background(self.background)
            .accessible_name(self.name)
            .then(state_layer(self.ink, pill(CORNER_BUTTON)));
        let (glyph, side, ink) = (self.glyph, theme.spacing.icon, self.ink);
        ui.button(disc, on_tap, |ui| {
            compose_centered(ui, whole(), |ui| {
                compose_icon(ui, glyph, side, ink, Modifier::new());
            });
        });
    }
}

pub(crate) fn compose_empty_state(
    ui: &mut Ui,
    theme: &VehicleTheme,
    (gauge, empty): (&'static Icon, &str),
    row: Modifier,
) {
    let (muted, spacing) = (theme.colors.on_surface_variant, theme.spacing);
    compose_centered(ui, row, |ui| {
        let state = (Modifier::new().tag(Part::Empty.tag()))
            .gap(spacing.gap)
            .align_items(Align::Center);
        ui.row(state, |ui| {
            let glyph = Modifier::new().tag(Part::EmptyGlyph.tag());
            compose_icon(ui, gauge, spacing.icon, muted, glyph);
            let label = theme.typography.title_medium;
            compose_text(ui, empty, label, muted, Modifier::new());
        });
    });
}

/// # Errors
/// Returns an error when an icon of the app cannot be decoded, when the keyframes of a motion
/// that repeats cannot be built, or when the decimal format of `locale` cannot be loaded.
pub fn vitals_app(
    vehicle_data: VehicleDataSubscriber,
    locale: &Locale,
    language: Language,
    unit_names: UnitNames,
) -> Result<VehicleApp, AppBuildError> {
    let coordinates = CoordinateFormat::new(locale).map_err(
        |CoordinateFormatError::LoadDecimalFormat(error)| AppBuildError::LoadLocaleData(error),
    )?;
    let icons = VitalsIcons::new().map_err(AppBuildError::DecodeIcon)?;
    let feed = Rc::new(VitalsFeed::new(vehicle_data));
    let text = VitalsText::new(language, unit_names);
    let card = AppCard {
        id: CardId::new(ProviderId::new(PROVIDER), CardName::new(CARD)),
        view: Rc::new(VitalsCard {
            feed: Rc::clone(&feed),
            text: text.clone(),
            gauge: icons.gauge,
            fuel: icons.fuel,
            brake_light: icons.parking_brake,
        }),
    };
    let page = VitalsPage {
        feed,
        view: State::new(VitalsView::Cluster),
        coordinates,
        text,
        icons,
        loops: Loops::new().map_err(AppBuildError::BuildMotion)?,
    };
    Ok(VehicleApp {
        name: page.text.words.app_name,
        icon: page.icons.gauge,
        page: Box::new(page),
        card: Some(card),
        home: Some(IncludedAppKey::new(HOME_KEY)),
    })
}
