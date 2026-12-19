// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{self, Display, Formatter};

use icu_locale_core::locale;
use lavashell_core::prelude::{
    ColorScheme, Density, Dp, Insets, Key, MOTION, MotionPreference, Rect, Size, State, View,
    Viewport,
};
use lavashell_core::view::InputEvent;
use librehup_language::Language;
use librehup_screens_controls::Taps;
use librehup_screens_test_support::{Screen, SupportError, Wallpaper};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::HourCycle;
use librehup_templated_apps::{
    ScreenId, Template, TemplatedApp, TemplatedAppId, TemplatedAppInteraction,
};

use crate::{
    Part, ShellCover, ShownTemplatedApp, TemplateImages, TemplatedAppScreens,
    TemplatedAppScreensError,
};

mod cards;
mod contrast;
mod fixtures;
mod images;
mod input;
mod map;
mod notices;
mod templates;

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Screens(TemplatedAppScreensError),
}

impl From<SupportError> for TestError {
    fn from(error: SupportError) -> Self {
        Self::Support(error)
    }
}

impl From<TemplatedAppScreensError> for TestError {
    fn from(error: TemplatedAppScreensError) -> Self {
        Self::Screens(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Support(_) => "the view under test cannot be checked",
            Self::Screens(_) => "the screens of templated apps cannot be made",
        })
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Screens(error) => Some(error),
        }
    }
}

type TestResult = Result<(), TestError>;

const VEHICLE: Size = Size::new(Dp::new(1280.0), Dp::new(720.0));

fn theme_for(scheme: ColorScheme) -> VehicleTheme {
    VehicleTheme::vehicle(&Wallpaper::default().palettes(), scheme)
}

fn dark_theme() -> VehicleTheme {
    theme_for(ColorScheme::Dark)
}

fn screens() -> Result<TemplatedAppScreens, TestError> {
    Ok(TemplatedAppScreens::new(&locale!("en"), Language::En)?)
}

struct Shown {
    screen: Screen,
    app: State<TemplatedApp>,
    sent: State<Vec<TemplatedAppInteraction>>,
}

impl Shown {
    fn new(app: TemplatedApp) -> Result<Self, TestError> {
        let uncovered = ShellCover {
            edges: Insets::default(),
            keyboard_height: Dp::ZERO.into(),
        };
        Self::covered(app, uncovered)
    }

    fn covered(app: TemplatedApp, cover: ShellCover) -> Result<Self, TestError> {
        Self::configured(app, cover, ColorScheme::Dark, TemplateImages::default())
    }

    fn in_scheme(
        template: Template,
        scheme: ColorScheme,
        images: TemplateImages,
    ) -> Result<Self, TestError> {
        let uncovered = ShellCover {
            edges: Insets::default(),
            keyboard_height: Dp::ZERO.into(),
        };
        Self::configured(fixtures::app_showing(template), uncovered, scheme, images)
    }

    fn configured(
        app: TemplatedApp,
        cover: ShellCover,
        scheme: ColorScheme,
        images: TemplateImages,
    ) -> Result<Self, TestError> {
        let screens = screens()?;
        let app = State::new(app);
        let sent = State::new(Vec::new());
        let (shown_app, recorded) = (app.clone(), sent.clone());
        let taps = Taps::new(move |interaction| recorded.update(|sent| sent.push(interaction)));
        let theme = theme_for(scheme);
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            shown_app.with(|app| {
                let shown = ShownTemplatedApp {
                    app,
                    images: &images,
                    map_frame: None,
                    hour_cycle: HourCycle::TwentyFourHour,
                    taps: &taps,
                };
                screens.compose(ui, &theme, &shown, &cover);
            });
        });
        view.provide(&MOTION, MotionPreference::Reduced);
        let mut screen = Screen::new(view, Viewport::new(VEHICLE, Density::ONE));
        screen.frame()?;
        Ok(Self { screen, app, sent })
    }

    fn of(template: Template) -> Result<Self, TestError> {
        Self::new(fixtures::app_showing(template))
    }

    fn frame(&mut self) -> TestResult {
        Ok(self.screen.frame()?)
    }

    fn change_app(&mut self, change: impl FnOnce(&mut TemplatedApp)) -> TestResult {
        self.app.update(change);
        self.frame()
    }

    fn refresh_in_place(&mut self) -> TestResult {
        self.change_app(|app| {
            if let Some(screen) = app.screen.as_mut() {
                screen.id = ScreenId::new("refreshed");
            }
        })
    }

    fn open_next_screen(&mut self) -> TestResult {
        self.change_app(|app| {
            if let Some(screen) = app.screen.as_mut() {
                screen.id = ScreenId::new("next");
                screen.step += 1;
            }
        })
    }

    fn switch_app(&mut self) -> TestResult {
        self.change_app(|app| {
            app.id = TemplatedAppId::new("org.example.other", "org.example.other.CarService");
        })
    }

    fn bounds(&self, part: &Part) -> Result<Rect, TestError> {
        Ok(self.screen.bounds(&part.tag())?)
    }

    fn shows(&self, part: &Part) -> bool {
        self.screen.bounds(&part.tag()).is_ok()
    }

    fn tap(&mut self, part: &Part) -> TestResult {
        self.screen.tap(&part.tag())?;
        self.frame()
    }

    fn type_text(&mut self, text: &str) -> TestResult {
        self.screen.input(InputEvent::Text(text.to_owned()));
        self.frame()
    }

    fn press_enter(&mut self) -> TestResult {
        let enter = InputEvent::Key {
            key: Key::Enter,
            shift: false,
        };
        self.screen.input(enter);
        self.frame()
    }

    fn take_sent(&self) -> Vec<TemplatedAppInteraction> {
        self.sent.update(std::mem::take)
    }

    fn texts(&self) -> Vec<String> {
        (self.screen.view().accessibility().nodes.values())
            .filter_map(|node| node.name.clone())
            .collect()
    }

    fn shows_text(&self, text: &str) -> bool {
        self.texts().iter().any(|shown| shown == text)
    }

    fn list_lengths(&self) -> Vec<usize> {
        (self.screen.view().accessibility().nodes.values())
            .filter_map(|node| node.collection.as_ref()?.item_count)
            .collect()
    }
}

fn right(rect: Rect) -> Dp {
    rect.x + rect.width
}

fn bottom(rect: Rect) -> Dp {
    rect.y + rect.height
}
