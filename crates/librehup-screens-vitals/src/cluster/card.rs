// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::constant;
use lavashell_core::prelude::{
    Affine, Align, Dp, Drawing, FONT_ROLES, FontRole, FontRoles, FontWeight, Icon, Modifier,
    NonNegativeDp, Point, Size, Ui,
};
use librehup_screens_controls::{StyledLine, compose_icon, compose_line};
use librehup_screens_theme::{PartLook, TypeStyle, VehicleTheme};
use librehup_vehicle_apps::{CardSettings, CardView};
use librehup_vitals_app::{
    CruiseTone, Figure, FuelPill, Indicator, ShownCruise, ShownVitals, SpeedUnit,
};

use super::dials::{
    Blade, LIT_FROM, LitArc, MAJOR_STEP, OUTSIDE_SCALE, START, SWEEP, Tick, angle, bug_outline,
    closeness, paint_cruise_bug, paint_cruise_mark, paint_lit_arc, paint_needle, paint_tick,
    scale_top,
};
use super::gear::{GEAR_RADIUS, paint_gear_disc};
use super::legend::MARK;
use super::motion::NEEDLE_SPRING;
use super::paint::draw_centred_text;
use super::palette::Palette;
use super::{FIGURE, compose_value};
use crate::app::compose_empty_state;
use crate::copy::VitalsText;
use crate::feed::VitalsFeed;
use crate::part::Part;
use crate::polar::{arc, polar};

const CARD_WIDTH: Dp = Dp::new(300.0);
const DIAL_SIDE: Dp = Dp::new(128.0);
const DIAL_RADIUS: Dp = Dp::new(52.0);
const TRACK_WIDTH: Dp = Dp::new(3.0);
const SCALE_TICK: Tick = Tick {
    outer: Dp::new(DIAL_RADIUS.get() - 5.0),
    length: Dp::new(5.0),
    width: Dp::new(1.5),
};
const TICK_NEAR: f64 = 14.0;
const LIT_WIDTH: Dp = Dp::new(3.0);
const CARD_NEEDLE: Blade = Blade {
    inner: Dp::new(DIAL_RADIUS.get() - 14.0),
    core: Dp::new(DIAL_RADIUS.get() - 7.0),
    outer: Dp::new(DIAL_RADIUS.get() + 5.0),
    glow: constant!(NonNegativeDp::try_new(Dp::new(4.0))),
};
const BUG_SCALE: f64 = 0.6;
const BUG_RIM: Dp = Dp::new(1.0);
const DIAL_FIGURE: TypeStyle = TypeStyle::new(FontRole::Display, 38.0, FontWeight::SEMI_BOLD);
const FIGURE_BELOW: Dp = Dp::new(13.0);
const UNIT_BELOW: Dp = Dp::new(44.0);
const GEAR_DISC_RADIUS: Dp = Dp::new(28.0);
const FUEL_GLYPH: Dp = Dp::new(18.0);
const ROW_GAP: Dp = Dp::new(6.0);

pub(crate) struct VitalsCard {
    pub feed: Rc<VitalsFeed>,
    pub text: VitalsText,
    pub gauge: &'static Icon,
    pub fuel: &'static Icon,
    pub brake_light: &'static Icon,
}

impl CardView for VitalsCard {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme, settings: &CardSettings) {
        let card = Modifier::new()
            .min_size(CARD_WIDTH, Dp::ZERO)
            .fill_max_width()
            .padding(theme.spacing.gap);
        let parts =
            (self.feed.shown(settings.units)).map_or_else(Vec::new, |shown| CardPart::of(&shown));
        if parts.is_empty() {
            compose_empty_state(ui, theme, (self.gauge, self.text.words.empty), card);
            return;
        }
        let style = CardStyle {
            palette: Palette::of(&theme.colors),
            fonts: ui.local(&FONT_ROLES),
            words: theme.typography.body_large,
            gap: theme.spacing.gap,
        };
        let lone_dial = matches!(parts.as_slice(), [CardPart::Dial(_)]);
        let row = card.gap(style.gap).align_items(Align::Center);
        ui.row(row, |ui| {
            if lone_dial {
                ui.space(Modifier::new());
            }
            for part in settings.driver_side.left_to_right(parts) {
                match part {
                    CardPart::Dial(dial) => dial.compose(ui, &style, &self.text),
                    CardPart::Details(details) => details.compose(ui, &style, self),
                }
            }
            if lone_dial {
                ui.space(Modifier::new());
            }
        });
    }

    fn look(&self) -> PartLook {
        PartLook::Night
    }

    fn preferred_width(&self) -> Option<Dp> {
        Some(CARD_WIDTH)
    }

    fn follow_sources(&self) {
        self.feed.follow();
    }
}

#[derive(Clone)]
struct CardStyle {
    palette: Palette,
    fonts: FontRoles,
    words: TypeStyle,
    gap: Dp,
}

enum CardPart {
    Dial(CardDial),
    Details(Details),
}

impl CardPart {
    fn of(shown: &ShownVitals) -> Vec<Self> {
        let dial = (shown.speed).map(|speed| Self::Dial(CardDial::of(shown, speed.figure)));
        let details = Details::of(shown).map(Self::Details);
        [dial, details].into_iter().flatten().collect()
    }
}

struct CardDial {
    speed: Figure<SpeedUnit>,
    top: u16,
    cruise: Option<(Figure<SpeedUnit>, CruiseTone)>,
}

impl CardDial {
    fn of(shown: &ShownVitals, speed: Figure<SpeedUnit>) -> Self {
        let cruise = (shown.cruise)
            .and_then(|cruise| (cruise.set_speed).map(|set| (set, cruise.mode.tone())));
        Self {
            speed,
            top: scale_top(speed.unit),
            cruise,
        }
    }

    fn compose(self, ui: &mut Ui, style: &CardStyle, text: &VitalsText) {
        match ui.animate("needle", self.speed.value.get(), NEEDLE_SPRING) {
            Ok(needle) => {
                let canvas = (Modifier::new().tag(Part::SpeedDial.tag()))
                    .accessible_name(text.speed_name(self.speed));
                let (style, unit) = (style.clone(), text.unit(self.speed.unit).to_owned());
                ui.canvas(Size::new(DIAL_SIDE, DIAL_SIDE), canvas, move |drawing| {
                    self.paint(drawing, (&style, &unit), needle.get());
                });
            }
            Err(error) => ui.fail(error),
        }
    }

    fn paint(&self, drawing: &mut Drawing<'_>, (style, unit): (&CardStyle, &str), needle: f64) {
        let (palette, center) = (style.palette, Point::new(DIAL_SIDE / 2.0, DIAL_SIDE / 2.0));
        let degrees_of = |speed: f64| angle(self.top, speed);
        let track = arc(center, DIAL_RADIUS, START, START + SWEEP);
        drawing.path(&track, false, palette.dials.rim, Some(TRACK_WIDTH));
        for step in (0..=self.top).step_by(MAJOR_STEP.into()) {
            let (speed, degrees) = (f64::from(step), degrees_of(f64::from(step)));
            let near = closeness(speed, needle, TICK_NEAR);
            let color = palette.dials.major_tick.mix(palette.ink, near);
            paint_tick(drawing, center, degrees, SCALE_TICK, color);
        }
        if needle > LIT_FROM {
            let lit = LitArc {
                center,
                radius: DIAL_RADIUS,
                end: degrees_of(needle),
                width: LIT_WIDTH,
            };
            paint_lit_arc(drawing, palette.accent, lit);
        }
        if let Some((set_speed, tone)) = self.cruise {
            let (tones, degrees) = (palette.cruise(tone), degrees_of(set_speed.value.get()));
            let at = polar(center, DIAL_RADIUS + OUTSIDE_SCALE, degrees);
            let outline = bug_outline(at, degrees, BUG_SCALE);
            paint_cruise_bug(drawing, tones, &outline, BUG_RIM);
        }
        paint_needle(drawing, &palette, center, degrees_of(needle), CARD_NEEDLE);
        let below = |down: Dp| center.offset(Dp::ZERO, down);
        let figure = (DIAL_FIGURE, palette.ink);
        draw_centred_text(
            drawing,
            &self.speed.value.to_string(),
            below(FIGURE_BELOW),
            figure,
            &style.fonts,
        );
        draw_centred_text(
            drawing,
            unit,
            below(UNIT_BELOW),
            (style.words, palette.muted),
            &style.fonts,
        );
    }
}

struct Details {
    indicator: Option<Indicator>,
    cruise: Option<ShownCruise>,
    fuel: Option<FuelPill>,
}

impl Details {
    fn of(shown: &ShownVitals) -> Option<Self> {
        let details = Self {
            indicator: shown.indicator,
            cruise: shown.cruise,
            fuel: shown.pills().and_then(|pills| pills.fuel),
        };
        (details.indicator.is_some() || details.cruise.is_some() || details.fuel.is_some())
            .then_some(details)
    }

    fn compose(self, ui: &mut Ui, style: &CardStyle, card: &VitalsCard) {
        let column = (Modifier::new().gap(style.gap))
            .align_items(Align::Center)
            .weight(1.0);
        ui.column(column, |ui| {
            if let Some(indicator) = self.indicator {
                compose_gear(ui, style, indicator, card);
            }
            if let Some(cruise) = self.cruise {
                compose_cruise(ui, style, cruise, &card.text);
            }
            if let Some(fuel) = self.fuel {
                compose_fuel(ui, (style, &card.text), fuel, card.fuel);
            }
        });
    }
}

fn compose_gear(ui: &mut Ui, style: &CardStyle, indicator: Indicator, card: &VitalsCard) {
    let canvas = (Modifier::new().tag(Part::GearDisc.tag()))
        .accessible_name(card.text.indicator_name(indicator));
    let (brake_light, text) = (card.brake_light, card.text.clone());
    let (palette, fonts, scale) = (
        style.palette,
        style.fonts.clone(),
        GEAR_DISC_RADIUS / GEAR_RADIUS,
    );
    let middle = Affine::translate(Point::new(GEAR_DISC_RADIUS, GEAR_DISC_RADIUS))
        .then(Affine::scale(scale, scale));
    ui.canvas(
        Size::new(GEAR_DISC_RADIUS * 2.0, GEAR_DISC_RADIUS * 2.0),
        canvas,
        move |drawing| {
            drawing.transformed(middle, |drawing| {
                let center = Point::new(Dp::ZERO, Dp::ZERO);
                paint_gear_disc(
                    drawing,
                    &palette,
                    &fonts,
                    center,
                    0.0,
                    (indicator, &text),
                    brake_light,
                );
            });
        },
    );
}

fn compose_cruise(ui: &mut Ui, style: &CardStyle, cruise: ShownCruise, text: &VitalsText) {
    let (tones, display) = (style.palette.cruise(cruise.mode.tone()), cruise.display());
    let row = (Modifier::new().tag(Part::CardCruise.tag()))
        .gap(ROW_GAP)
        .align_items(Align::Center)
        .accessible_name(text.cruise_name(cruise));
    ui.row(row, |ui| {
        ui.canvas(MARK, Modifier::new(), move |drawing| {
            paint_cruise_mark(drawing, tones);
        });
        let value = text.cruise_value(display);
        let figure = StyledLine {
            text: &value,
            style: FIGURE,
            color: tones.value,
        };
        let unit = text.cruise_unit(display).map(|unit| StyledLine {
            text: unit,
            style: style.words,
            color: style.palette.muted,
        });
        compose_value(ui, figure, unit, Modifier::new());
    });
}

fn compose_fuel(
    ui: &mut Ui,
    (style, text): (&CardStyle, &VitalsText),
    fuel: FuelPill,
    glyph: &'static Icon,
) {
    let (ink, muted) = (style.palette.ink, style.palette.muted);
    let row = (Modifier::new().tag(Part::CardFuel.tag()))
        .gap(ROW_GAP)
        .align_items(Align::Center);
    let row = match text.fuel_and_range_name(fuel) {
        Some(name) => row.accessible_name(name),
        None => row,
    };
    ui.row(row, |ui| {
        compose_icon(ui, glyph, FUEL_GLYPH, muted, Modifier::new());
        if let Some(level) = fuel.level {
            let percent = level.percent().to_string();
            let figure = StyledLine {
                text: &percent,
                style: FIGURE,
                color: ink,
            };
            let unit = StyledLine {
                text: text.words.percent,
                style: style.words,
                color: muted,
            };
            compose_value(ui, figure, Some(unit), Modifier::new());
        }
        if let Some(range) = fuel.range {
            compose_line(ui, text.range(range), style.words, muted, Modifier::new());
        }
    });
}
