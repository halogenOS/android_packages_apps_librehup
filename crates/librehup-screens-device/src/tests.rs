// SPDX-License-Identifier: GPL-3.0-only
use std::cell::{Cell, RefCell};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::num::{NonZeroU32, TryFromIntError};
use std::rc::Rc;
use std::time::Duration;

use lavashell_core::prelude::{
    Density, Dp, DrawCommand, Finite, InputEvent, InputTime, Insets, LayoutDirection, Point,
    Precision, Size, State, TEXT_SCALING, TextScaling, TouchId, TouchSample, Vector, VectorSpace,
    View, Viewport, constant,
};
use librehup_language::Language;
use librehup_projection_api::{PixelAspectRatio, VehicleDisplay, VehicleScreen, VehicleVideoError};
use librehup_screens_controls::motion::{CROSSFADE, PIECE_SLIDE, PRESENCE};
use librehup_screens_controls::{STATE_CHANGE, Taps};
use librehup_screens_test_support::{Screen, SupportError, Wallpaper};
use librehup_screens_theme::DeviceTheme;
use librehup_settings_core::{
    AppAccessKey, AppAccessPolicy, ConnectionSecuritySettings, HourCycle, ManagedApp,
    ManagedAppIcon, TimeOfDay, TimeOfDayError,
};
use librehup_wireless_transport::{AddressError, BluetoothAddress, PairedVehicle, VehicleName};

use crate::part::Part;
use crate::{
    AppAccessStatus, Connection, ConnectionStart, DeviceAction, DeviceScreen, DeviceScreenError,
    DeviceState, IdleSurroundings, LiveStatus, ManagedAppsState, SafeModeStatus,
    SecuritySettingsStatus, SettingsScreen,
};

mod about;
mod app_access;
mod app_icons;
mod app_search;
mod copy;
mod diagnostics;
mod dialogs;
mod icons;
mod presentation;
mod settings;
mod state_layers;
mod view;

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Screen(DeviceScreenError),
    Time(TimeOfDayError),
    Address(AddressError),
    ZeroSize(TryFromIntError),
    PixelAspectRatio(VehicleVideoError),
    Scaling,
}

impl From<SupportError> for TestError {
    fn from(error: SupportError) -> Self {
        Self::Support(error)
    }
}

impl From<DeviceScreenError> for TestError {
    fn from(error: DeviceScreenError) -> Self {
        Self::Screen(error)
    }
}

impl From<TimeOfDayError> for TestError {
    fn from(error: TimeOfDayError) -> Self {
        Self::Time(error)
    }
}

impl From<AddressError> for TestError {
    fn from(error: AddressError) -> Self {
        Self::Address(error)
    }
}

impl From<TryFromIntError> for TestError {
    fn from(error: TryFromIntError) -> Self {
        Self::ZeroSize(error)
    }
}

impl From<VehicleVideoError> for TestError {
    fn from(error: VehicleVideoError) -> Self {
        Self::PixelAspectRatio(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Support(_) => formatter.write_str("the view under test cannot be checked"),
            Self::Screen(_) => formatter.write_str("the screen cannot be built"),
            Self::Time(_) => formatter.write_str("a time of day of the test is not valid"),
            Self::Address(_) => formatter.write_str("an address of the test is not valid"),
            Self::ZeroSize(_) => formatter.write_str("a vehicle screen of the test is empty"),
            Self::PixelAspectRatio(_) => {
                formatter.write_str("a pixel aspect ratio of the test is not valid")
            }
            Self::Scaling => formatter.write_str("a text scaling of the test is not valid"),
        }
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Screen(error) => Some(error),
            Self::Time(error) => Some(error),
            Self::Address(error) => Some(error),
            Self::ZeroSize(error) => Some(error),
            Self::PixelAspectRatio(error) => Some(error),
            Self::Scaling => None,
        }
    }
}

type TestResult = Result<(), TestError>;

const DEVICE: Size = Size::new(Dp::new(412.0), Dp::new(915.0));

const SWIPE_FLING: Duration = Duration::from_secs(3);

fn dialog_motion() -> Duration {
    const SLIDE: Finite = constant!(Finite::try_new(PIECE_SLIDE.get()));
    let displacement = Vector([SLIDE.max(Finite::ONE)]);
    let zero = Vector::zero();
    let settled = 0.5_f64.powi(i32::from(Precision::Twelve.significand_bits()));
    let presence = PRESENCE
        .first_time(|elapsed| {
            let (position, velocity) = PRESENCE.sample(&displacement, &zero, Finite::from(elapsed));
            position.max_abs().get() <= settled && velocity.max_abs().get() <= settled
        })
        .unwrap_or(Duration::ZERO);
    let crossfade = CROSSFADE.delay.saturating_add(CROSSFADE.duration);
    presence.max(crossfade).max(STATE_CHANGE)
}

const SYSTEM_BARS: Insets = Insets {
    top: Dp::new(24.0),
    right: Dp::ZERO,
    bottom: Dp::new(24.0),
    left: Dp::ZERO,
};

fn vehicle(name: &str, last_octet: &str) -> Result<PairedVehicle, TestError> {
    Ok(PairedVehicle {
        name: VehicleName::new(name.to_owned()),
        address: BluetoothAddress::new(["02:00:00:00:00:", last_octet].concat())?,
    })
}

fn vehicle_screen(width: u32, height: u32) -> Result<VehicleScreen, TestError> {
    vehicle_screen_with_pixels(width, height, 1.0)
}

fn vehicle_screen_with_pixels(
    width: u32,
    height: u32,
    pixel_aspect_ratio: f64,
) -> Result<VehicleScreen, TestError> {
    Ok(VehicleScreen {
        width: NonZeroU32::try_from(width)?,
        height: NonZeroU32::try_from(height)?,
        pixel_aspect_ratio: PixelAspectRatio::new(pixel_aspect_ratio)?,
    })
}

fn idle() -> Connection {
    Connection::NotConnected(IdleSurroundings::default())
}

fn sample_icon(seed: u8) -> Option<ManagedAppIcon> {
    let side = NonZeroU32::new(64)?;
    ManagedAppIcon::new(vec![0x89, b'P', b'N', b'G', seed], side, side)
}

fn sample_apps() -> Vec<ManagedApp> {
    vec![
        ManagedApp {
            key: AppAccessKey::package("org.example.chat"),
            label: "Chat".to_owned(),
            icon: sample_icon(1),
        },
        ManagedApp {
            key: AppAccessKey::package("org.example.maps"),
            label: "Maps".to_owned(),
            icon: None,
        },
        ManagedApp {
            key: AppAccessKey::package("org.example.podcasts"),
            label: "Podcasts".to_owned(),
            icon: sample_icon(2),
        },
    ]
}

fn connected(
    start: ConnectionStart,
    screen: Option<VehicleScreen>,
) -> Result<Connection, TestError> {
    Ok(Connection::Connected {
        start,
        since: Some(TimeOfDay::new(14, 32)?),
        display: VehicleDisplay::Device,
        screen,
    })
}

fn device(connection: Connection) -> DeviceState {
    device_in(connection, Language::En)
}

fn device_in(connection: Connection, language: Language) -> DeviceState {
    DeviceState {
        connection,
        live_status: LiveStatus::INITIAL,
        hour_cycle: HourCycle::TwentyFourHour,
        system_bars: SYSTEM_BARS,
        ime_bottom: Dp::ZERO,
        language,
        app_access: AppAccessPolicy::new(),
        managed_apps: ManagedAppsState::Loading,
        app_access_status: AppAccessStatus::Ready,
        security_settings: ConnectionSecuritySettings::default(),
        security_settings_status: SecuritySettingsStatus::Ready,
        safe_mode: SafeModeStatus::Off,
    }
}

struct Shown {
    screen: Screen,
    device_screen: Rc<DeviceScreen>,
    state: State<DeviceState>,
    sent: Rc<RefCell<Vec<DeviceAction>>>,
    theme: DeviceTheme,
}

impl Shown {
    fn new(connection: Connection) -> Result<Self, TestError> {
        Self::scaled(connection, TextScaling::default(), Language::En)
    }

    fn scaled(
        connection: Connection,
        scaling: TextScaling,
        language: Language,
    ) -> Result<Self, TestError> {
        Self::built_in(
            connection,
            scaling,
            language,
            LayoutDirection::LeftToRight,
            DEVICE,
        )
    }

    fn directed(connection: Connection, direction: LayoutDirection) -> Result<Self, TestError> {
        Self::built_in(
            connection,
            TextScaling::default(),
            Language::En,
            direction,
            DEVICE,
        )
    }

    fn sized(connection: Connection, language: Language, size: Size) -> Result<Self, TestError> {
        Self::built_in(
            connection,
            TextScaling::default(),
            language,
            LayoutDirection::LeftToRight,
            size,
        )
    }

    fn built_in(
        connection: Connection,
        scaling: TextScaling,
        language: Language,
        layout_direction: LayoutDirection,
        size: Size,
    ) -> Result<Self, TestError> {
        let sent = Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&sent);
        let taps = Taps::new(move |action| record.borrow_mut().push(action));
        let theme = DeviceTheme::device(&Wallpaper::default().dark_roles());
        let platform = lavashell_core::prelude::PlatformFacts {
            color_scheme: theme.color_scheme(),
            foreground: theme.colors.on_surface,
            layout_direction,
            ..lavashell_test_fixtures::facts()
        };
        let state = State::new(device_in(connection, language));
        let shown = state.clone();
        let shown_theme = theme.clone();
        let device_screen = Rc::new(DeviceScreen::new()?);
        let composed_screen = Rc::clone(&device_screen);
        let view = View::new(platform, move |ui| {
            composed_screen.compose(ui, &shown_theme, &shown.get(), &taps);
        });
        view.provide(&TEXT_SCALING, scaling);
        let mut screen = Screen::new(view, Viewport::new(size, Density::ONE));
        screen.frame()?;
        Ok(Self {
            screen,
            device_screen,
            state,
            sent,
            theme,
        })
    }

    fn texts(&self) -> Vec<String> {
        (self.screen.view().accessibility().nodes.values())
            .filter_map(|node| node.name.clone())
            .collect()
    }

    fn shows_text(&self, text: &str) -> bool {
        self.texts().iter().any(|shown| shown == text)
    }

    fn shows_drawn_text(&self, expected: &str) -> bool {
        self.screen
            .commands()
            .into_iter()
            .any(|command| matches!(command, DrawCommand::Text { text, .. } if text == expected))
    }

    fn shows(&self, part: &Part) -> bool {
        self.screen.bounds(&part.tag()).is_ok()
    }

    fn tap_part(&mut self, part: &Part) -> TestResult {
        self.screen.tap(&part.tag())?;
        self.screen.frame()?;
        Ok(())
    }

    fn touch_tap_at(&mut self, at: Point) -> TestResult {
        let finger = TouchId { seat: 0, point: 0 };
        let sample = TouchSample::finger(finger, at, InputTime(Duration::ZERO));
        self.screen.input(InputEvent::TouchDown(sample));
        self.screen.input(InputEvent::TouchUp(sample));
        self.screen.frame()?;
        Ok(())
    }

    fn touch_tap_part(&mut self, part: &Part) -> TestResult {
        let at = self.screen.bounds(&part.tag())?.center();
        self.touch_tap_at(at)
    }

    fn settle_dialog(&mut self) -> TestResult {
        self.screen.come_to_rest(dialog_motion())?;
        Ok(())
    }
}

struct ShownSettings {
    screen: Screen,
    settings_screen: Rc<SettingsScreen>,
    state: State<DeviceState>,
    sent: Rc<RefCell<Vec<DeviceAction>>>,
    closed: Rc<Cell<bool>>,
    theme: DeviceTheme,
}

impl ShownSettings {
    fn new() -> Result<Self, TestError> {
        Self::sized(Language::En, DEVICE)
    }

    fn in_language(language: Language) -> Result<Self, TestError> {
        Self::sized(language, DEVICE)
    }

    fn sized(language: Language, size: Size) -> Result<Self, TestError> {
        Self::built_in(language, size, None)
    }

    fn with_back_observer(
        language: Language,
        size: Size,
        on_handles_back: Taps<bool>,
    ) -> Result<Self, TestError> {
        Self::built_in(language, size, Some(on_handles_back))
    }

    fn built_in(
        language: Language,
        size: Size,
        on_handles_back: Option<Taps<bool>>,
    ) -> Result<Self, TestError> {
        let sent = Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&sent);
        let taps = Taps::new(move |action| record.borrow_mut().push(action));
        let closed = Rc::new(Cell::new(false));
        let record_close = Rc::clone(&closed);
        let close = Taps::new(move |()| record_close.set(true));
        let theme = DeviceTheme::device(&Wallpaper::default().dark_roles());
        let platform = lavashell_core::prelude::PlatformFacts {
            color_scheme: theme.color_scheme(),
            foreground: theme.colors.on_surface,
            layout_direction: LayoutDirection::LeftToRight,
            ..lavashell_test_fixtures::facts()
        };
        let state = State::new(device_in(idle(), language));
        let shown = state.clone();
        let shown_theme = theme.clone();
        let mut built_screen = SettingsScreen::new()?;
        if let Some(observer) = on_handles_back {
            built_screen = built_screen.with_on_handles_back(observer);
        }
        let settings_screen = Rc::new(built_screen);
        let composed_screen = Rc::clone(&settings_screen);
        let view = View::new(platform, move |ui| {
            composed_screen.compose(ui, &shown_theme, &shown.get(), &taps, &close);
        });
        view.provide(&TEXT_SCALING, TextScaling::default());
        let mut screen = Screen::new(view, Viewport::new(size, Density::ONE));
        screen.frame()?;
        Ok(Self {
            screen,
            settings_screen,
            state,
            sent,
            closed,
            theme,
        })
    }

    fn texts(&self) -> Vec<String> {
        (self.screen.view().accessibility().nodes.values())
            .filter_map(|node| node.name.clone())
            .collect()
    }

    fn shows_text(&self, text: &str) -> bool {
        self.texts().iter().any(|shown| shown == text)
    }

    fn shows_drawn_text(&self, expected: &str) -> bool {
        self.screen
            .commands()
            .into_iter()
            .any(|command| matches!(command, DrawCommand::Text { text, .. } if text == expected))
    }

    fn shows(&self, part: &Part) -> bool {
        self.screen.bounds(&part.tag()).is_ok()
    }

    fn tap_part(&mut self, part: &Part) -> TestResult {
        self.screen.tap(&part.tag())?;
        self.screen.frame()?;
        Ok(())
    }

    fn open_app_access(&mut self) -> TestResult {
        self.tap_part(&Part::SettingsAppAccess)
    }

    fn type_search(&mut self, text: &str) -> TestResult {
        self.tap_part(&Part::LauncherAppsSearch)?;
        self.screen.input(InputEvent::Text(text.to_owned()));
        self.screen.frame()?;
        Ok(())
    }
}
