// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::num::NonZeroU8;
use std::rc::Rc;
use std::time::Duration;

use icu_locale_core::locale;
use lavashell_core::prelude::{
    ColorScheme, Density, Dp, MOTION, MotionPreference, NumberError, Px, Rect, Size, State, Ui,
    View, Viewport,
};
use librehup_language::Language;
use librehup_screens_taskbar::{ScreenEdge, TaskbarDock};
use librehup_screens_test_support::{Screen, SupportError, Wallpaper};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::CardsOnHome;
use librehup_shell_model::CardError;
use librehup_vehicle_apps::{
    AppBuildError, CardSwitch, CardsOnHomeChoice, DistanceUnit, DriverSide, LengthUnit,
    MeasurementSystem, PageArea, SpeedUnit, Unit, UnitNames, VehicleApp,
};
use librehup_vehicle_data::{
    Altitude, CruiseControl, CruiseState, Distance, FuelLevel, Gear, Heading, InvalidValue,
    ParkingBrakeState, Position, PositionAccuracy, SatelliteCount, SensorValues, Speed,
    VehicleDataPublisher, vehicle_data_flow,
};

use crate::part::Part;
use crate::vitals_app;

mod card;
mod icons;
mod look;
mod rendering;
mod state_layers;

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    App(AppBuildError),
    Value(InvalidValue),
    Density(NumberError),
    Card(CardError),
    NoCard,
}

impl From<SupportError> for TestError {
    fn from(error: SupportError) -> Self {
        Self::Support(error)
    }
}

impl From<AppBuildError> for TestError {
    fn from(error: AppBuildError) -> Self {
        Self::App(error)
    }
}

impl From<InvalidValue> for TestError {
    fn from(error: InvalidValue) -> Self {
        Self::Value(error)
    }
}

impl From<NumberError> for TestError {
    fn from(error: NumberError) -> Self {
        Self::Density(error)
    }
}

impl From<CardError> for TestError {
    fn from(error: CardError) -> Self {
        Self::Card(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Support(_) => "the view under test cannot be checked",
            Self::App(_) => "the vitals app cannot be built",
            Self::Value(_) => "a value of the fixture is invalid",
            Self::Density(_) => "the density of a screen is invalid",
            Self::Card(_) => "the card of the vitals app cannot be put on home",
            Self::NoCard => "the vitals app does not offer a card for home",
        })
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::App(error) => Some(error),
            Self::Value(error) => Some(error),
            Self::Density(error) => Some(error),
            Self::Card(error) => Some(error),
            Self::NoCard => None,
        }
    }
}

type TestResult = Result<(), TestError>;
type Values = Vec<SensorValues>;

const WIDE: Size = Size::new(Dp::new(800.0), Dp::new(480.0));
const NARROW: Size = Size::new(Dp::new(640.0), Dp::new(480.0));
const DRIVER_SIDES: [DriverSide; 2] = [DriverSide::Left, DriverSide::Right];

fn forward(number: u8) -> Gear {
    Gear::Forward(NonZeroU8::MIN.saturating_add(number - 1))
}

fn driving(
    speed: f64,
    gear: Gear,
    (gps_speed, heading, altitude): (Option<f64>, f64, f64),
) -> Result<Values, TestError> {
    Ok(vec![
        SensorValues::Speed {
            speed: Speed::new(speed)?,
            cruise_control: None,
        },
        SensorValues::Gear(gear),
        SensorValues::Location {
            position: Position::new(48.021_55, 11.347_29, Some(PositionAccuracy::new(4.0)?))?,
            altitude: Some(Altitude::new(altitude)?),
            gps_speed: gps_speed.map(Speed::new).transpose()?,
            heading: Some(Heading::new(heading)?),
        },
        SensorValues::GpsSatellites {
            in_view: SatelliteCount::new(16),
            used_in_fix: SatelliteCount::new(11),
        },
    ])
}

fn fuel(percent: f64, kilometers: f64) -> Result<SensorValues, TestError> {
    Ok(SensorValues::Fuel {
        fuel: Some(FuelLevel::new(percent)?),
        range: Some(Distance::new(kilometers)?),
    })
}

fn cruise(
    speed: f64,
    state: CruiseState,
    set_speed: Option<f64>,
) -> Result<SensorValues, TestError> {
    Ok(SensorValues::Speed {
        speed: Speed::new(speed)?,
        cruise_control: Some(CruiseControl {
            state,
            set_speed: set_speed.map(Speed::new).transpose()?,
        }),
    })
}

fn with(mut values: Values, more: impl IntoIterator<Item = SensorValues>) -> Values {
    values.extend(more);
    values
}

fn cruising() -> Result<Values, TestError> {
    Ok(with(
        driving(110.0, forward(6), (Some(107.0), 202.0, 615.0))?,
        [
            SensorValues::ParkingBrake(ParkingBrakeState::Released),
            cruise(110.0, CruiseState::Holding, Some(110.0))?,
            fuel(61.0, 402.0)?,
        ],
    ))
}

fn fuel_only() -> Result<Values, TestError> {
    Ok(vec![fuel(62.0, 410.0)?])
}

fn driving_states() -> Result<[Values; 6], TestError> {
    let released = SensorValues::ParkingBrake(ParkingBrakeState::Released);
    Ok([
        with(
            driving(0.0, Gear::Neutral, (Some(0.0), 214.0, 612.0))?,
            [
                SensorValues::ParkingBrake(ParkingBrakeState::Engaged),
                cruise(0.0, CruiseState::Off, None)?,
                fuel(62.0, 410.0)?,
            ],
        ),
        cruising()?,
        with(
            driving(64.0, forward(3), (Some(57.0), 210.0, 614.0))?,
            [
                released.clone(),
                cruise(64.0, CruiseState::Standby, Some(110.0))?,
                fuel(61.0, 401.0)?,
            ],
        ),
        driving(87.0, Gear::Drive, (None, 214.0, 612.0))?,
        with(
            driving(4.0, Gear::Reverse, (Some(3.0), 34.0, 612.0))?,
            [
                released,
                cruise(4.0, CruiseState::Off, None)?,
                fuel(62.0, 410.0)?,
            ],
        ),
        Vec::new(),
    ])
}

const SCREENS: [((u32, u32), u32); 2] = [((800, 480), 160), ((1380, 620), 213)];

fn viewport(((width, height), dpi): ((u32, u32), u32)) -> Result<Viewport, TestError> {
    let density = Density::from_dpi(f64::from(dpi))?;
    let dp = |pixels: u32| density.to_dp(Px::new(f64::from(pixels)));
    Ok(Viewport::new(Size::new(dp(width), dp(height)), density))
}

struct Shown {
    screen: Screen,
    vehicle_data: VehicleDataPublisher,
    follow_sources: Rc<dyn Fn()>,
    card_switch: Option<CardSwitch>,
    page: Option<Rc<dyn librehup_vehicle_apps::AppPage>>,
}

impl Shown {
    fn new(values: Values, size: Size, driver_side: DriverSide) -> Result<Self, TestError> {
        Self::at_rest(values, Viewport::new(size, Density::ONE), driver_side)
    }

    fn at_rest(
        values: Values,
        viewport: Viewport,
        driver_side: DriverSide,
    ) -> Result<Self, TestError> {
        let mut shown = Self::framed((viewport, driver_side), MotionPreference::Reduced)?;
        shown.publish(values)?;
        Ok(shown)
    }

    fn framed(screen: (Viewport, DriverSide), motion: MotionPreference) -> Result<Self, TestError> {
        Self::framed_in(screen, motion, Language::En)
    }

    fn framed_in(
        (viewport, driver_side): (Viewport, DriverSide),
        motion: MotionPreference,
        language: Language,
    ) -> Result<Self, TestError> {
        let (VehicleApp { page, card, .. }, vehicle_data) = fed_app(language)?;
        let page = Rc::<dyn librehup_vehicle_apps::AppPage>::from(page);
        let card_switch = card.map(|card| stored_choice().switch(card.id));
        let shown_switch = card_switch.clone();
        let composed = Rc::clone(&page);
        let screen = framed_screen(viewport, motion, move |ui, theme| {
            let edge = ScreenEdge::Bottom;
            let area = PageArea {
                size: viewport.size,
                covered: edge.covered(TaskbarDock::Floating),
                content: edge.content_insets(
                    TaskbarDock::Floating,
                    theme.spacing.gap,
                    theme.spacing.page,
                ),
                driver_side,
                units: MeasurementSystem::Metric,
            };
            composed.compose(ui, theme, &area, shown_switch.as_ref());
        })?;
        let followed = Rc::clone(&page);
        Ok(Self {
            screen,
            vehicle_data,
            follow_sources: Rc::new(move || followed.follow_sources()),
            card_switch,
            page: Some(page),
        })
    }

    fn send(&self, values: Values) {
        for batch in values {
            self.vehicle_data.publish(batch);
        }
        (self.follow_sources)();
    }

    fn publish(&mut self, values: Values) -> TestResult {
        self.send(values);
        Ok(self.screen.settle(Duration::ZERO)?)
    }

    fn gauge(values: Values, size: Size, driver_side: DriverSide) -> Result<Self, TestError> {
        let mut shown = Self::new(values, size, driver_side)?;
        shown.screen.tap(&Part::ViewSwitch.tag())?;
        shown.screen.settle(Duration::ZERO)?;
        Ok(shown)
    }

    fn bounds(&self, part: Part) -> Result<Rect, TestError> {
        Ok(self.screen.bounds(&part.tag())?)
    }

    fn shows(&self, part: Part) -> bool {
        self.screen.bounds(&part.tag()).is_ok()
    }

    fn check_empty_state(&self) -> TestResult {
        let (state, glyph) = (self.bounds(Part::Empty)?, self.bounds(Part::EmptyGlyph)?);
        assert!(inside(glyph, state), "{glyph:?} {state:?}");
        assert!(
            glyph.x == state.x && right(glyph) < right(state),
            "{glyph:?} {state:?}"
        );
        Ok(())
    }

    fn name_of(&self, part: Part) -> Result<Option<String>, TestError> {
        let bounds = self.bounds(part)?;
        let nodes = self.screen.view().accessibility().nodes.values();
        Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.name.clone()))
    }
}

fn fed_app(language: Language) -> Result<(VehicleApp, VehicleDataPublisher), TestError> {
    let (vehicle_data, subscriber) = vehicle_data_flow();
    let app = vitals_app(subscriber, &locale!("en"), language, unit_names())?;
    Ok((app, vehicle_data))
}

fn unit_names() -> UnitNames {
    let read = UnitNames::read(|unit| {
        Ok::<_, Infallible>(
            match unit {
                Unit::Speed(SpeedUnit::KilometersPerHour) => "km/h",
                Unit::Speed(SpeedUnit::MilesPerHour) => "mph",
                Unit::Distance(DistanceUnit::Kilometers) => "km",
                Unit::Distance(DistanceUnit::Miles) => "mi",
                Unit::Length(LengthUnit::Meters) => "m",
                Unit::Length(LengthUnit::Feet) => "ft",
            }
            .to_owned(),
        )
    });
    match read {
        Ok(names) => names,
    }
}

fn stored_choice() -> CardsOnHomeChoice {
    let chosen = State::new(CardsOnHome::default());
    let stored = chosen.clone();
    CardsOnHomeChoice::new(chosen, move |card| stored.set(stored.peek().toggled(card)))
}

fn dark_theme() -> VehicleTheme {
    VehicleTheme::vehicle(&Wallpaper::default().palettes(), ColorScheme::Dark)
}

fn framed_screen(
    viewport: Viewport,
    motion: MotionPreference,
    compose: impl Fn(&mut Ui, &VehicleTheme) + 'static,
) -> Result<Screen, TestError> {
    let theme = dark_theme();
    let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
        compose(ui, &theme);
    });
    view.provide(&MOTION, motion);
    let mut screen = Screen::new(view, viewport);
    screen.frame()?;
    Ok(screen)
}

const fn tile(column: u16, row: u16) -> Part {
    Part::Tile { column, row }
}

fn right(rect: Rect) -> Dp {
    rect.x + rect.width
}

fn bottom(rect: Rect) -> Dp {
    rect.y + rect.height
}

fn inside(rect: Rect, room: Rect) -> bool {
    room.x <= rect.x
        && room.y <= rect.y
        && right(rect) <= right(room)
        && bottom(rect) <= bottom(room)
}

#[test]
fn the_page_shows_the_empty_state_until_the_vehicle_sends_a_value() -> TestResult {
    let mut shown = Shown::new(Vec::new(), WIDE, DriverSide::Left)?;
    shown.check_empty_state()?;
    assert!(shown.shows(Part::ViewSwitch));
    assert!(!shown.shows(Part::Cluster));
    shown.publish(cruising()?)?;
    assert!(!shown.shows(Part::Empty));
    assert!(shown.shows(Part::Cluster));
    Ok(())
}

#[test]
fn the_speed_panel_and_the_view_switch_lie_on_the_driver_side() -> TestResult {
    for side in DRIVER_SIDES {
        let shown = Shown::gauge(cruising()?, WIDE, side)?;
        let (panel, switch) = (shown.bounds(Part::Panel)?, shown.bounds(Part::ViewSwitch)?);
        let first = shown.bounds(tile(0, 0))?;
        match side {
            DriverSide::Left => {
                assert_eq!(panel.x, switch.x);
                assert!(right(panel) < first.x);
            }
            DriverSide::Right => {
                assert_eq!(right(panel), right(switch));
                assert!(right(first) < panel.x);
            }
        }
        assert!(bottom(switch) < panel.y);
        assert_eq!(bottom(panel), bottom(shown.bounds(tile(0, 2))?));
    }
    Ok(())
}

#[test]
fn the_position_spans_the_lower_rows_of_the_passenger_side_column() -> TestResult {
    for side in DRIVER_SIDES {
        let shown = Shown::gauge(cruising()?, WIDE, side)?;
        let position = shown.bounds(Part::Position)?;
        let passenger_side = shown.bounds(tile(2, 0))?;
        assert_eq!(position.x, passenger_side.x);
        assert_eq!(position.y, shown.bounds(tile(0, 1))?.y);
        assert_eq!(bottom(position), bottom(shown.bounds(tile(0, 2))?));
        assert!(shown.shows(tile(0, 0)) && shown.shows(tile(1, 0)));
        assert!(shown.shows(tile(0, 1)) && shown.shows(tile(1, 1)));
        assert!(shown.shows(tile(0, 2)) && !shown.shows(tile(1, 2)));
        assert!(!shown.shows(tile(2, 1)) && !shown.shows(tile(2, 2)));
    }
    Ok(())
}

#[test]
fn a_narrow_page_has_fewer_columns_and_leaves_out_the_position_first() -> TestResult {
    let shown = Shown::gauge(cruising()?, NARROW, DriverSide::Left)?;
    assert!(shown.shows(tile(1, 2)));
    assert!(!shown.shows(tile(2, 0)));
    assert!(!shown.shows(Part::Position));
    Ok(())
}

#[test]
fn without_speed_and_gear_the_tiles_take_the_whole_width() -> TestResult {
    let shown = Shown::gauge(fuel_only()?, WIDE, DriverSide::Left)?;
    assert!(!shown.shows(Part::Panel));
    assert_eq!(
        shown.bounds(tile(0, 0))?.x,
        shown.bounds(Part::ViewSwitch)?.x
    );
    Ok(())
}

#[test]
fn the_page_opens_in_the_cluster_view_and_the_view_switch_opens_the_other_view() -> TestResult {
    let mut shown = Shown::new(cruising()?, WIDE, DriverSide::Left)?;
    assert!(shown.shows(Part::Cluster) && !shown.shows(Part::Panel));
    shown.screen.tap(&Part::ViewSwitch.tag())?;
    shown.screen.settle(Duration::ZERO)?;
    assert!(shown.shows(Part::Panel) && !shown.shows(Part::Cluster));
    shown.screen.tap(&Part::ViewSwitch.tag())?;
    shown.screen.settle(Duration::ZERO)?;
    assert!(shown.shows(Part::Cluster) && !shown.shows(Part::Panel));
    Ok(())
}

#[test]
fn the_speed_dial_and_its_legend_lie_on_the_driver_side_of_the_cluster() -> TestResult {
    for side in DRIVER_SIDES {
        let shown = Shown::new(cruising()?, WIDE, side)?;
        let (dial, compass) = (shown.bounds(Part::SpeedDial)?, shown.bounds(Part::Compass)?);
        let (gear, switch) = (
            shown.bounds(Part::GearDisc)?,
            shown.bounds(Part::ViewSwitch)?,
        );
        match side {
            DriverSide::Left => {
                assert!(right(dial) < gear.x && right(gear) < compass.x);
                assert!(right(switch) < gear.x);
            }
            DriverSide::Right => {
                assert!(right(compass) < gear.x && right(gear) < dial.x);
                assert!(right(gear) < switch.x);
            }
        }
        let legend = shown.bounds(Part::Legend)?;
        assert!(dial.x < legend.x && right(legend) < right(dial));
        assert!(dial.center().y < legend.y);
    }
    Ok(())
}

#[test]
fn the_cluster_names_the_dials_and_the_gear_disc_with_what_they_show() -> TestResult {
    let shown = Shown::new(cruising()?, WIDE, DriverSide::Left)?;
    for (part, shows) in [
        (Part::SpeedDial, "110"),
        (Part::Compass, "202"),
        (Part::GearDisc, "6"),
    ] {
        assert!(
            shown
                .name_of(part)?
                .is_some_and(|name| name.contains(shows))
        );
    }
    Ok(())
}

#[test]
fn the_cluster_leaves_out_the_parts_whose_values_the_vehicle_does_not_send() -> TestResult {
    let shown = Shown::new(fuel_only()?, WIDE, DriverSide::Left)?;
    assert!(shown.shows(Part::Pills));
    for part in [Part::SpeedDial, Part::Compass, Part::GearDisc, Part::Legend] {
        assert!(!shown.shows(part));
    }
    Ok(())
}

#[test]
fn the_light_of_the_cluster_breathes_unless_motion_is_reduced() -> TestResult {
    let screen = (Viewport::new(WIDE, Density::ONE), DriverSide::Left);
    let mut breathing = Shown::framed(screen, MotionPreference::Full)?;
    breathing.send(fuel_only()?);
    let moving = breathing.screen.settle(Duration::ZERO);
    assert!(matches!(moving, Err(SupportError::StillMoving { .. })));
    let mut still = Shown::framed(screen, MotionPreference::Reduced)?;
    still.publish(fuel_only()?)?;
    Ok(())
}

#[test]
fn in_every_driving_state_the_cluster_fits_above_the_taskbar_with_the_pills_in_the_middle()
-> TestResult {
    let parts = [
        Part::SpeedDial,
        Part::Compass,
        Part::GearDisc,
        Part::Legend,
        Part::Pills,
    ];
    for screen in SCREENS {
        let viewport = viewport(screen)?;
        let room =
            Rect::from_size(viewport.size).inset(ScreenEdge::Bottom.covered(TaskbarDock::Floating));
        for side in DRIVER_SIDES {
            for values in driving_states()? {
                let shown = Shown::at_rest(values, viewport, side)?;
                for part in parts.into_iter().filter(|&part| shown.shows(part)) {
                    assert!(inside(shown.bounds(part)?, room));
                }
                if shown.shows(Part::Pills) {
                    let pills = shown.bounds(Part::Pills)?.center().x;
                    let gear = shown.bounds(Part::GearDisc)?.center().x;
                    assert!((pills - gear).abs() < viewport.pixel());
                }
            }
        }
    }
    Ok(())
}

#[test]
fn the_position_starts_under_the_first_row_while_fewer_tiles_than_columns_are_shown() -> TestResult
{
    let values = driving(87.0, Gear::Drive, (None, 214.0, 612.0))?;
    let shown = Shown::gauge(values, WIDE, DriverSide::Left)?;
    let (first, position) = (shown.bounds(tile(0, 0))?, shown.bounds(Part::Position)?);
    assert!(!shown.shows(tile(1, 0)));
    assert!(bottom(first) < position.y);
    assert_eq!(bottom(position), bottom(shown.bounds(Part::Panel)?));
    Ok(())
}

#[test]
fn the_gear_disc_names_a_gear_without_a_number_in_plain_words() -> TestResult {
    for language in Language::ALL {
        let name_of = |gear| -> Result<String, TestError> {
            let screen = (Viewport::new(WIDE, Density::ONE), DriverSide::Left);
            let mut shown = Shown::framed_in(screen, MotionPreference::Reduced, language)?;
            shown.publish(vec![SensorValues::Gear(gear)])?;
            Ok(shown.name_of(Part::GearDisc)?.unwrap_or_default())
        };
        let drive = name_of(Gear::Drive)?;
        let sixth = name_of(forward(6))?;

        assert!(drive.chars().count() > 1, "{language:?}: {drive}");
        assert!(
            drive.chars().all(char::is_alphabetic),
            "{language:?}: {drive}"
        );
        assert!(sixth.contains('6'), "{language:?}: {sixth}");
        assert!(
            sixth.chars().any(char::is_alphabetic),
            "{language:?}: {sixth}"
        );
    }
    Ok(())
}
