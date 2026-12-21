// SPDX-License-Identifier: GPL-3.0-only
use std::cell::{Cell, RefCell};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;
use std::time::Duration;

use icu_locale_core::locale;
use lavashell_core::prelude::{Density, NumberError, PlatformFacts, Px, Rect, State, View};
use lavashell_core::ui::ViewTag;
use lavashell_test_fixtures::LONG_PRESS;
use librehup_hosted_windows::{FieldId, FieldRequest};
use librehup_language::Language;
use librehup_media_core::TransportAction;
use librehup_projection_api::{
    ContentInsets, PixelAspectRatio, PixelInsets, PixelRect, PixelSize, UnlockPromptState,
    VehicleVideo, VehicleVideoError,
};
use librehup_screens_launcher::{LaunchableActivity, MenuEntry, Part as LauncherPart};
use librehup_screens_settings::{SettingsSources, settings_app, shipped_keyboard_layouts};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_screens_templated_apps::{TemplatedAppScreens, TemplatedAppScreensError};
use librehup_screens_test_support::{Screen, SupportError, Wallpaper};
use librehup_screens_theme::{VehicleLook, VehicleTheme};
use librehup_settings_core::{
    AppearanceMode, CardsOnHome, DisplaySettings, HourCycle, IntegrationsAction,
    IntegrationsStatus, KeyboardSettings, LayoutError, Settings, SettingsChange, SettingsSource,
    ThemedIconsReport, TimeOfDay, TimeOfDayError,
};
use librehup_shell_model::{
    ActivityName, CardError, CardId, CardName, HomeApp, HomeApps, HomeAppsChange, HostedApp,
    ProviderId, Shell, ShellWindow, WindowError,
};
use librehup_templated_apps::{TemplatedAppId, TemplatedAppInteraction};
use librehup_vehicle_apps::{
    AppBuildError, AvailableHomeApp, CardsOnHomeChoice, HomeAppsChoice, HomeChoices,
    MeasurementSystem, OfferedCard, VehicleApp,
};
use librehup_vehicle_data::Daylight;

use crate::{
    DeviceFormats, HostedWindowFrames, Projection, ShellApp, VehicleApps, VehicleCalls,
    VehicleScreen, VehicleScreenError,
};

mod app_access;
mod device_status;
mod home_apps;
mod hosted_activities;
mod hosted_windows;
mod included_cards;
mod included_home;
mod keyboard;
mod launcher_rows;
mod layout;
mod look;
mod motion;
mod navigation;
mod projected_launch;
mod session_lock;
mod settings_tabs;
mod taskbar_clock;
mod taskbar_dock;
mod taskbar_home_slots;
mod templated_apps;
mod touches;

const MOTION: Duration = Duration::from_secs(3);

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Screen(VehicleScreenError),
    App(AppBuildError),
    Video(VehicleVideoError),
    Density(NumberError),
    Time(TimeOfDayError),
    Card(CardError),
    Icon(lavashell_lucide::Error),
    TemplatedAppScreens(TemplatedAppScreensError),
    Window(WindowError<ShellApp>),
    KeyboardRoom(NumberError),
    Layouts(LayoutError),
    NoKey(String),
    NoKeyboard,
    NotListed(String),
}

macro_rules! from_error {
    ($($variant:ident($error:ty)),* $(,)?) => {
        $(impl From<$error> for TestError {
            fn from(error: $error) -> Self {
                Self::$variant(error)
            }
        })*
    };
}

from_error!(
    Support(SupportError),
    Screen(VehicleScreenError),
    App(AppBuildError),
    Video(VehicleVideoError),
    Density(NumberError),
    Time(TimeOfDayError),
    Card(CardError),
    Icon(lavashell_lucide::Error),
    TemplatedAppScreens(TemplatedAppScreensError),
    Window(WindowError<ShellApp>),
    Layouts(LayoutError),
);

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Support(_) => formatter.write_str("the view under test cannot be checked"),
            Self::Screen(_) => formatter.write_str("the vehicle screen cannot be built"),
            Self::App(_) => formatter.write_str("an app of the test cannot be built"),
            Self::Video(_) => formatter.write_str("a video used by the test is not valid"),
            Self::Density(_) => formatter.write_str("the density used by the test is not valid"),
            Self::Time(_) => formatter.write_str("a time of day used by the test is not valid"),
            Self::Card(_) => formatter.write_str("a card used by the test cannot be registered"),
            Self::Icon(_) => formatter.write_str("an icon used by the test cannot be decoded"),
            Self::TemplatedAppScreens(_) => {
                formatter.write_str("the screens of the templated apps cannot be built")
            }
            Self::Window(_) => formatter.write_str("a window request of the test was refused"),
            Self::KeyboardRoom(_) => formatter.write_str("the keyboard does not fit the screen"),
            Self::Layouts(_) => {
                formatter.write_str("the keyboard layouts of the test are not valid")
            }
            Self::NoKey(name) => write!(formatter, "the keyboard shows no key named {name}"),
            Self::NoKeyboard => formatter.write_str("no keyboard is shown"),
            Self::NotListed(name) => write!(formatter, "the launcher does not list {name}"),
        }
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Screen(error) => Some(error),
            Self::App(error) => Some(error),
            Self::Video(error) => Some(error),
            Self::Density(error) | Self::KeyboardRoom(error) => Some(error),
            Self::Time(error) => Some(error),
            Self::Card(error) => Some(error),
            Self::Icon(error) => Some(error),
            Self::TemplatedAppScreens(error) => Some(error),
            Self::Window(error) => Some(error),
            Self::Layouts(error) => Some(error),
            Self::NoKey(_) | Self::NoKeyboard | Self::NotListed(_) => None,
        }
    }
}

type TestResult = Result<(), TestError>;

type SentFieldRequest = (ShellWindow<HostedApp>, FieldId, FieldRequest);

type SentTemplatedAppInteraction = (TemplatedAppId, TemplatedAppInteraction);

fn card() -> CardId {
    CardId::new(ProviderId::new("org.example.app"), CardName::new("card"))
}

fn nothing_on_home() -> CardsOnHomeChoice {
    CardsOnHomeChoice::new(State::new(CardsOnHome::default()), |_| {})
}

fn look() -> VehicleLook {
    VehicleLook {
        appearance: AppearanceMode::Automatic,
        vehicle: Some(Daylight::Day),
        device_dark: false,
        palettes: Wallpaper::default().palettes(),
        icons_themed: false,
    }
}

fn theme() -> VehicleTheme {
    look().theme()
}

const SETTINGS: &str = "Settings";

#[derive(Clone, Copy, Debug)]
struct Video {
    frame: PixelSize,
    shown: PixelRect,
    content_insets: PixelInsets,
    vehicle_ui: Option<PixelRect>,
    dpi: u32,
    pixel_aspect_ratio: f64,
}

const FULL_HD: PixelSize = PixelSize {
    width: 1920,
    height: 1080,
};

const fn video(shown: PixelRect) -> Video {
    Video {
        frame: FULL_HD,
        shown,
        content_insets: PixelInsets {
            top: 0,
            right: 0,
            bottom: 0,
            left: 0,
        },
        vehicle_ui: None,
        dpi: 240,
        pixel_aspect_ratio: 1.0,
    }
}

const WIDE: Video = video(PixelRect {
    left: 0,
    top: 90,
    width: 1920,
    height: 900,
});

const SQUARE: Video = video(PixelRect {
    left: 420,
    top: 0,
    width: 1080,
    height: 1080,
});

const PORTRAIT: Video = video(PixelRect {
    left: 690,
    top: 0,
    width: 540,
    height: 1080,
});

const SCREENS: [Video; 3] = [WIDE, SQUARE, PORTRAIT];

impl Video {
    fn vehicle_video(self) -> Result<VehicleVideo, TestError> {
        let ratio = PixelAspectRatio::new(self.pixel_aspect_ratio)?;
        let insets = ContentInsets {
            now: self.content_insets,
            stable: None,
        };
        let vehicle_ui = self.vehicle_ui.into_iter().collect();
        let video = VehicleVideo::new(self.frame, self.shown, insets, vehicle_ui, self.dpi, ratio)?;
        Ok(video)
    }

    fn projection(self) -> Result<Projection, TestError> {
        Ok(Projection::new(self.vehicle_video()?)?)
    }

    fn content(self) -> Result<Rect, TestError> {
        let content = self.vehicle_video()?.content();
        let density = Density::from_dpi(f64::from(self.dpi))?;
        let (across, down) = PixelAspectRatio::new(self.pixel_aspect_ratio)?.square_pixels();
        let dp = |pixels: u32, stretch: f64| density.to_dp(Px::new(f64::from(pixels) * stretch));
        Ok(Rect::new(
            dp(content.left, across),
            dp(content.top, down),
            dp(content.width, across),
            dp(content.height, down),
        ))
    }
}

struct Vehicle {
    screen: VehicleScreen,
    settings: SettingsSource,
    refused: Rc<RefCell<Vec<LayoutError>>>,
    integration_actions: Rc<RefCell<Vec<IntegrationsAction>>>,
    integrations: State<IntegrationsStatus>,
    shown: Screen,
    video: Video,
    transports: Rc<RefCell<Vec<TransportAction>>>,
    backs: Rc<RefCell<Vec<ShellWindow<HostedApp>>>>,
    now_playing_opened: Rc<Cell<usize>>,
    projected_opened: Rc<RefCell<Vec<ProviderId>>>,
    interactions_sent: Rc<RefCell<Vec<SentTemplatedAppInteraction>>>,
    tasks_started: Rc<RefCell<Vec<TemplatedAppId>>>,
    field_requests: Rc<RefCell<Vec<SentFieldRequest>>>,
    unlock_prompts: Rc<RefCell<Vec<UnlockPromptState>>>,
    discarded_parked_activities: Rc<RefCell<Vec<ActivityName>>>,
    window_frames: HostedWindowFrames,
    home_apps: HomeAppsChoice,
    available_homes: State<Vec<AvailableHomeApp>>,
    kept_home_apps: Rc<RefCell<Vec<HomeApps<HomeApp>>>>,
}

fn default_keyboard() -> Result<KeyboardSettings, LayoutError> {
    KeyboardSettings::offering(shipped_keyboard_layouts())
}

#[derive(Default)]
struct RecordedCalls {
    transports: Rc<RefCell<Vec<TransportAction>>>,
    backs: Rc<RefCell<Vec<ShellWindow<HostedApp>>>>,
    now_playing_opened: Rc<Cell<usize>>,
    projected_opened: Rc<RefCell<Vec<ProviderId>>>,
    interactions_sent: Rc<RefCell<Vec<SentTemplatedAppInteraction>>>,
    tasks_started: Rc<RefCell<Vec<TemplatedAppId>>>,
    field_requests: Rc<RefCell<Vec<SentFieldRequest>>>,
    refused: Rc<RefCell<Vec<LayoutError>>>,
    unlock_prompts: Rc<RefCell<Vec<UnlockPromptState>>>,
    discarded_parked_activities: Rc<RefCell<Vec<ActivityName>>>,
}

impl RecordedCalls {
    fn calls(&self) -> VehicleCalls {
        let (sent, asked, opened) = (
            Rc::clone(&self.transports),
            Rc::clone(&self.backs),
            Rc::clone(&self.now_playing_opened),
        );
        let (projected, requested, refusals) = (
            Rc::clone(&self.projected_opened),
            Rc::clone(&self.field_requests),
            Rc::clone(&self.refused),
        );
        let (interactions, tasks, unlock_prompts, discarded_parked) = (
            Rc::clone(&self.interactions_sent),
            Rc::clone(&self.tasks_started),
            Rc::clone(&self.unlock_prompts),
            Rc::clone(&self.discarded_parked_activities),
        );
        VehicleCalls {
            on_transport: Box::new(move |transport| sent.borrow_mut().push(transport)),
            on_back: Box::new(move |window| asked.borrow_mut().push(window)),
            on_open_now_playing: Box::new(move || opened.set(opened.get() + 1)),
            on_open_projected_app: Box::new(move |app| projected.borrow_mut().push(app)),
            on_templated_app: Box::new(move |app, interaction| {
                interactions.borrow_mut().push((app, interaction));
            }),
            on_open_templated_app: Box::new(move |app| tasks.borrow_mut().push(app)),
            on_field_request: Box::new(move |window, field, request| {
                requested.borrow_mut().push((window, field, request));
            }),
            on_settings_refused: Box::new(move |refusal| refusals.borrow_mut().push(refusal)),
            on_unlock_prompt: Box::new(move |state| unlock_prompts.borrow_mut().push(state)),
            on_discard_parked_activity: Box::new(move |activity| {
                discarded_parked.borrow_mut().push(activity);
            }),
        }
    }
}

struct Listed {
    apps: Vec<VehicleApp>,
    activities: Vec<LaunchableActivity>,
    cards_on_home: CardsOnHomeChoice,
    home_apps: HomeApps<HomeApp>,
}

impl Vehicle {
    fn with_apps(
        video: Video,
        display: DisplaySettings,
        apps: Vec<VehicleApp>,
        cards_on_home: CardsOnHomeChoice,
    ) -> Result<Self, TestError> {
        let listed = Listed {
            apps,
            activities: Vec::new(),
            cards_on_home,
            home_apps: HomeApps::new(),
        };
        Self::listing(video, display, listed)
    }

    fn listing(video: Video, display: DisplaySettings, listed: Listed) -> Result<Self, TestError> {
        Self::listing_on(video, display, listed, lavashell_test_fixtures::facts())
    }

    fn listing_on(
        video: Video,
        display: DisplaySettings,
        listed: Listed,
        facts: PlatformFacts,
    ) -> Result<Self, TestError> {
        Self::listing_in_language(video, display, listed, facts, Language::En)
    }

    fn listing_in_language(
        video: Video,
        display: DisplaySettings,
        listed: Listed,
        facts: PlatformFacts,
        language: Language,
    ) -> Result<Self, TestError> {
        let Listed {
            apps,
            activities,
            cards_on_home,
            home_apps,
        } = listed;
        let kept_home_apps: Rc<RefCell<Vec<HomeApps<HomeApp>>>> = Rc::default();
        let keeping = Rc::clone(&kept_home_apps);
        let home_apps = HomeAppsChoice::new(home_apps, move |apps| {
            keeping.borrow_mut().push(apps.clone());
        });
        let settings = SettingsSource::new(Settings::new(display, default_keyboard()?));
        let available_homes = State::new(Vec::new());
        let recorded = RecordedCalls::default();
        let integration_actions: Rc<RefCell<Vec<IntegrationsAction>>> = Rc::default();
        let integrations = State::new(IntegrationsStatus::default());
        let (refusals, actions) = (
            Rc::clone(&recorded.refused),
            Rc::clone(&integration_actions),
        );
        let settings_app = settings_app(SettingsSources {
            settings: settings.clone(),
            on_refused: Box::new(move |refusal| refusals.borrow_mut().push(refusal)),
            themed_icons: State::new(ThemedIconsReport::NoAnswer),
            home: HomeChoices {
                apps: home_apps.clone(),
                available: available_homes.clone(),
                cards: cards_on_home.clone(),
                offered_cards: OfferedCard::of_apps(&apps),
            },
            integrations: integrations.clone(),
            on_integration: Box::new(move |action| actions.borrow_mut().push(action)),
            language,
        })?;
        let apps = [settings_app].into_iter().chain(apps).collect();
        let calls = recorded.calls();
        let templated_app_screens = TemplatedAppScreens::new(&locale!("en"), language)?;
        let screen = VehicleScreen::new(
            video.projection()?,
            &settings,
            VehicleApps {
                apps,
                activities,
                templated_app_screens,
                cards_on_home,
                home_apps: home_apps.clone(),
                available_homes: available_homes.clone(),
            },
            DeviceFormats {
                hour_cycle: HourCycle::TwentyFourHour,
                units: MeasurementSystem::Metric,
                language,
            },
            TimeOfDay::new(13, 5)?,
            look(),
            calls,
        )?;
        let mut shell = Shell::new();
        shell.register_card(card(), 0, true)?;
        screen.set_shell(shell);
        let view = View::new(facts, screen.composition());
        let mut shown = Screen::new(view, screen.viewport());
        shown.come_to_rest(MOTION)?;
        let window_frames = screen.hosted_window_frames();
        let RecordedCalls {
            transports,
            backs,
            now_playing_opened,
            projected_opened,
            interactions_sent,
            tasks_started,
            field_requests,
            refused,
            unlock_prompts,
            discarded_parked_activities,
        } = recorded;
        Ok(Self {
            screen,
            settings,
            refused,
            integration_actions,
            integrations,
            shown,
            video,
            transports,
            backs,
            now_playing_opened,
            projected_opened,
            interactions_sent,
            tasks_started,
            field_requests,
            unlock_prompts,
            discarded_parked_activities,
            window_frames,
            home_apps,
            available_homes,
            kept_home_apps,
        })
    }

    fn change_settings(&mut self, change: SettingsChange) -> TestResult {
        self.settings.change(change)?;
        self.settle()
    }

    fn new(video: Video, display: DisplaySettings) -> Result<Self, TestError> {
        Self::with_apps(video, display, Vec::new(), nothing_on_home())
    }

    fn at_home() -> Result<Self, TestError> {
        Self::new(WIDE, DisplaySettings::default())
    }

    fn open_launcher(&mut self) -> TestResult {
        if !self.composes(&LauncherPart::Card.tag()) {
            self.tap(&TaskbarPart::Launcher.tag())?;
        }
        if !self.composes(&LauncherPart::Card.tag()) {
            self.tap(&TaskbarPart::Launcher.tag())?;
        }
        Ok(())
    }

    fn open_settings(&mut self) -> TestResult {
        self.open_launcher()?;
        self.tap(&self.app_tag(SETTINGS)?)
    }

    fn long_press(&mut self, tag: &str) -> TestResult {
        self.shown.long_press(&tag.to_owned(), LONG_PRESS * 2)?;
        Ok(self.shown.come_to_rest(MOTION)?)
    }

    fn accessible_name(&self, tag: &str) -> Result<Option<String>, TestError> {
        let bounds = self.bounds(&tag.to_owned())?;
        let nodes = self.shown.view().accessibility().nodes.values();
        Ok((nodes.filter(|node| node.bounds == bounds)).find_map(|node| node.name.clone()))
    }

    fn app_tag(&self, name: &str) -> Result<String, TestError> {
        let mut apps = self.screen.screens.apps.iter();
        let listed = apps.find(|(_, app)| app.name == name);
        let (id, _) = listed.ok_or_else(|| TestError::NotListed(name.to_owned()))?;
        Ok(LauncherPart::App(id).tag())
    }

    fn bounds<T: ViewTag + Clone>(&self, tag: &T) -> Result<Rect, TestError> {
        Ok(self.shown.bounds(tag)?)
    }

    fn composes<T: ViewTag>(&self, tag: &T) -> bool {
        self.shown.view().bounds_of(tag).is_some()
    }

    fn settle(&mut self) -> TestResult {
        self.shown.come_to_rest(MOTION)?;
        self.screen.follow_home();
        self.screen
            .follow_keyboard()
            .map_err(TestError::KeyboardRoom)?;
        self.shown.come_to_rest(MOTION)?;
        self.screen
            .follow_keyboard()
            .map_err(TestError::KeyboardRoom)?;
        Ok(self.shown.come_to_rest(MOTION)?)
    }

    fn show_video(&mut self, video: Video) -> TestResult {
        self.screen.set_projection(video.projection()?);
        self.shown.set_viewport(self.screen.viewport());
        self.video = video;
        self.settle()
    }

    fn tap<T: ViewTag + Clone>(&mut self, tag: &T) -> TestResult {
        self.shown.tap(tag)?;
        Ok(self.shown.come_to_rest(MOTION)?)
    }
}

fn menu_entry(entry: MenuEntry) -> String {
    LauncherPart::MenuEntry(entry).tag()
}

fn contains(outer: Rect, inner: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

fn hosted_change(change: HomeAppsChange<HostedApp>) -> HomeAppsChange<HomeApp> {
    match change {
        HomeAppsChange::Add(app) => HomeAppsChange::Add(HomeApp::Hosted(app)),
        HomeAppsChange::Select(app) => HomeAppsChange::Select(HomeApp::Hosted(app)),
        HomeAppsChange::Remove(app) => HomeAppsChange::Remove(HomeApp::Hosted(app)),
        HomeAppsChange::Hide => HomeAppsChange::Hide,
        HomeAppsChange::Show => HomeAppsChange::Show,
        HomeAppsChange::ToggleHidden => HomeAppsChange::ToggleHidden,
    }
}
