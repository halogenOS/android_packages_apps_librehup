// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;
use std::time::Duration;

use std::num::NonZeroU32;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    ColorScheme, Density, Dp, DrawCommand, Image, InputEvent, Key, NodeRef, Point, Rect, Size,
    View, Viewport,
};
use lavashell_test_fixtures::LONG_PRESS;
use librehup_media_core::{Media, MediaAction, NowPlaying, PackageName, PlaybackState, SourceApp};
use librehup_screens_controls::{Taps, whole};
use librehup_screens_test_support::{Screen, SupportError, Wallpaper};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{
    BatteryLevel, BatteryPower, BatteryReading, DeviceStatus, HourCycle, Side, SignalBars,
    TaskbarEdge, TimeOfDay, TimeOfDayError,
};

use crate::part::Part;
use crate::{
    BackButton, IslandGlass, LauncherButton, MediaApp, ShownTrack, Taskbar, TaskbarAction,
    TaskbarDock, TaskbarError, TaskbarFrame, TaskbarMenu, TaskbarMenuFrame, TaskbarMode,
    TaskbarSettings, TaskbarState,
};

mod battery;
mod dock;
mod home_slots;
mod icons;
mod launcher_button;
mod locked;
mod media_app;
mod motion;
mod now_playing;
mod overflow;
mod signal;
mod state_layers;
mod view;

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Icon(lavashell_lucide::Error),
    Taskbar(TaskbarError),
    Time(TimeOfDayError),
}

impl From<SupportError> for TestError {
    fn from(error: SupportError) -> Self {
        Self::Support(error)
    }
}

impl From<lavashell_lucide::Error> for TestError {
    fn from(error: lavashell_lucide::Error) -> Self {
        Self::Icon(error)
    }
}

impl From<TaskbarError> for TestError {
    fn from(error: TaskbarError) -> Self {
        Self::Taskbar(error)
    }
}

impl From<TimeOfDayError> for TestError {
    fn from(error: TimeOfDayError) -> Self {
        Self::Time(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Support(_) => formatter.write_str("the view under test cannot be checked"),
            Self::Icon(_) => formatter.write_str("an icon of the test cannot be decoded"),
            Self::Taskbar(_) => formatter.write_str("the taskbar cannot be built"),
            Self::Time(_) => formatter.write_str("a time of day of the test is not valid"),
        }
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Icon(error) => Some(error),
            Self::Taskbar(error) => Some(error),
            Self::Time(error) => Some(error),
        }
    }
}

type TestResult = Result<(), TestError>;

const MOTION_SETTLES_WITHIN: Duration = Duration::from_secs(1);

const VEHICLE: Size = Size::new(Dp::new(1280.0), Dp::new(720.0));

const PERCENT: NonZeroU32 = NonZeroU32::MIN.saturating_add(99);

type TestApp = &'static str;

fn battery_at(percent: u32, power: BatteryPower) -> Option<BatteryReading> {
    let level = BatteryLevel::new(percent, PERCENT)?;
    Some(BatteryReading { level, power })
}

const EVERY_KEY: [MediaAction; 4] = [
    MediaAction::Play,
    MediaAction::Pause,
    MediaAction::SkipToNext,
    MediaAction::SkipToPrevious,
];

const PLACEMENTS: [(TaskbarEdge, Side); 4] = [
    (TaskbarEdge::Bottom, Side::Left),
    (TaskbarEdge::Bottom, Side::Right),
    (TaskbarEdge::Side, Side::Left),
    (TaskbarEdge::Side, Side::Right),
];

fn image() -> Image {
    Image::encoded(Vec::<u8>::new(), 1, 1)
}

struct Track<'a> {
    title: Option<&'a str>,
    state: Option<PlaybackState>,
    offered: &'a [MediaAction],
    cover: Option<Image>,
    app_icon: Option<Image>,
    app: MediaApp,
}

impl Track<'_> {
    fn shown(self) -> Option<ShownTrack> {
        let media = Media {
            title: self.title.map(str::to_owned),
            artist: Some("Artist".to_owned()),
            album: None,
            cover: None,
            progress: None,
        };
        let source = SourceApp {
            package: PackageName::new("org.videolan.vlc"),
            label: "VLC".to_owned(),
            icon: None,
        };
        let actions = self.offered.iter().copied().collect();
        let playing = NowPlaying::Loaded {
            state: self.state,
            media: &media,
            actions: &actions,
            source: &source,
        };
        ShownTrack::of(playing, self.cover, self.app_icon, self.app)
    }
}

fn loaded(
    state: Option<PlaybackState>,
    offered: &[MediaAction],
    cover: Option<Image>,
) -> Option<ShownTrack> {
    Track {
        title: Some("Track"),
        state,
        offered,
        cover,
        app_icon: None,
        app: MediaApp::OpensFullScreen,
    }
    .shown()
}

fn playing(offered: &[MediaAction]) -> Option<ShownTrack> {
    loaded(Some(PlaybackState::Playing), offered, None)
}

fn taskbar(
    media: Option<ShownTrack>,
    back: BackButton,
) -> Result<TaskbarState<TestApp>, TestError> {
    Ok(TaskbarState {
        time: TimeOfDay::new(10, 54)?,
        device: DeviceStatus {
            signal: None,
            mobile_network: None,
            battery: battery_at(50, BatteryPower::OnBattery),
        },
        mode: TaskbarMode::Interactive {
            media,
            back,
            launcher: LauncherButton::ShowLauncher,
            home_slots: Vec::new(),
            dock: TaskbarDock::Floating,
        },
    })
}

const fn settings((edge, driver_side): (TaskbarEdge, Side)) -> TaskbarSettings {
    TaskbarSettings {
        edge,
        driver_side,
        hour_cycle: HourCycle::TwentyFourHour,
        show_clock: true,
    }
}

struct Shown {
    screen: Screen,
    sent: Rc<RefCell<Vec<TaskbarAction<TestApp>>>>,
    menu: TaskbarMenu<TestApp>,
    theme: VehicleTheme,
}

impl Shown {
    fn new(
        placement: (TaskbarEdge, Side),
        state: TaskbarState<TestApp>,
    ) -> Result<Self, TestError> {
        Self::in_scheme(placement, state, ColorScheme::Light)
    }

    fn in_scheme(
        placement: (TaskbarEdge, Side),
        state: TaskbarState<TestApp>,
        color_scheme: ColorScheme,
    ) -> Result<Self, TestError> {
        Self::in_viewport(placement, state, color_scheme, VEHICLE)
    }

    fn in_viewport(
        placement: (TaskbarEdge, Side),
        state: TaskbarState<TestApp>,
        color_scheme: ColorScheme,
        viewport: Size,
    ) -> Result<Self, TestError> {
        Self::with_settings(settings(placement), state, color_scheme, viewport)
    }

    fn with_settings(
        settings: TaskbarSettings,
        state: TaskbarState<TestApp>,
        color_scheme: ColorScheme,
        viewport: Size,
    ) -> Result<Self, TestError> {
        let sent = Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&sent);
        let taps = Taps::new(move |action| record.borrow_mut().push(action));
        let theme = VehicleTheme::vehicle(&Wallpaper::default().palettes(), color_scheme);
        let shown_theme = theme.clone();
        let taskbar = Taskbar::new()?;
        let menu = TaskbarMenu::default();
        let shown_menu = menu.clone();
        let bounds = NodeRef::new();
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            ui.stack(whole().node_ref(&bounds), |ui| {
                taskbar.compose(
                    ui,
                    TaskbarFrame {
                        theme: &shown_theme,
                        state: &state,
                        menu: &shown_menu,
                        taps: &taps,
                    },
                    settings,
                    IslandGlass::Own,
                );
                taskbar.compose_menu(
                    ui,
                    TaskbarMenuFrame {
                        theme: &shown_theme,
                        home_slots: state.mode.home_slots(),
                        menu: &shown_menu,
                        taps: &taps,
                    },
                    &bounds,
                );
            });
        });
        let mut screen = Screen::new(view, Viewport::new(viewport, Density::ONE));
        screen.advance(MOTION_SETTLES_WITHIN)?;
        Ok(Self {
            screen,
            sent,
            menu,
            theme,
        })
    }

    fn tap(&mut self, part: Part) -> Result<Vec<TaskbarAction<TestApp>>, TestError> {
        self.screen.tap(&part.tag())?;
        Ok(self.sent.take())
    }

    fn long_press(&mut self, part: Part) -> Result<Vec<TaskbarAction<TestApp>>, TestError> {
        self.screen.long_press(&part.tag(), LONG_PRESS * 2)?;
        self.screen.settle(MOTION_SETTLES_WITHIN)?;
        Ok(self.sent.take())
    }

    fn type_key(&mut self, key: Key) -> Result<Vec<TaskbarAction<TestApp>>, TestError> {
        self.screen.input(InputEvent::Key { key, shift: false });
        self.screen.settle(MOTION_SETTLES_WITHIN)?;
        Ok(self.sent.take())
    }

    fn tap_at(&mut self, at: Point) -> Vec<TaskbarAction<TestApp>> {
        self.screen.input(InputEvent::Press(at));
        self.screen.input(InputEvent::Release(at));
        self.sent.take()
    }

    fn bounds(&self, part: Part) -> Result<Rect, TestError> {
        Ok(self.screen.bounds(&part.tag())?)
    }

    fn composes(&self, part: Part) -> bool {
        self.screen.view().bounds_of(&part.tag()).is_some()
    }
}

fn drawn_texts(shown: &Shown) -> Vec<String> {
    shown
        .screen
        .commands()
        .into_iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn hiding_the_clock_omits_the_time_while_keeping_signal_and_battery() -> TestResult {
    for placement in PLACEMENTS {
        let state = TaskbarState {
            device: DeviceStatus {
                signal: Some(SignalBars::Good),
                mobile_network: None,
                battery: battery_at(50, BatteryPower::OnBattery),
            },
            ..taskbar(None, BackButton::Hidden)?
        };
        let with_clock = Shown::with_settings(
            settings(placement),
            state.clone(),
            ColorScheme::Light,
            VEHICLE,
        )?;
        assert!(
            drawn_texts(&with_clock).iter().any(|text| text == "10:54"),
            "{placement:?}"
        );

        let hidden = TaskbarSettings {
            show_clock: false,
            ..settings(placement)
        };
        let without_clock = Shown::with_settings(hidden, state, ColorScheme::Light, VEHICLE)?;
        assert!(
            !drawn_texts(&without_clock)
                .iter()
                .any(|text| text == "10:54"),
            "{placement:?}"
        );
        assert!(without_clock.composes(Part::Status), "{placement:?}");
        assert!(without_clock.composes(Part::Signal), "{placement:?}");
        assert!(without_clock.composes(Part::Battery), "{placement:?}");
    }
    Ok(())
}

#[test]
fn hiding_the_clock_without_signal_or_battery_omits_the_status_part() -> TestResult {
    for placement in PLACEMENTS {
        let state = TaskbarState {
            device: DeviceStatus::default(),
            ..taskbar(None, BackButton::Hidden)?
        };
        let hidden = TaskbarSettings {
            show_clock: false,
            ..settings(placement)
        };
        let shown = Shown::with_settings(hidden, state, ColorScheme::Light, VEHICLE)?;
        assert!(!shown.composes(Part::Status), "{placement:?}");
        assert!(
            !drawn_texts(&shown).iter().any(|text| text == "10:54"),
            "{placement:?}"
        );
    }
    Ok(())
}
