// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;
use std::time::Duration;

use lavashell_core::prelude::{ColorScheme, Density, Dp, Point, Rect, Size, View, Viewport};
use lavashell_test_fixtures::LONG_PRESS;
use librehup_language::Language;
use librehup_screens_controls::{STATE_CHANGE, Taps};
use librehup_screens_taskbar::ScreenEdge;
use librehup_screens_test_support::{Screen, SupportError, Wallpaper, encloses};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::AppAccessPolicy;
use librehup_shell_model::{ActivityName, HomeApp, HostedApp, IncludedAppKey};
use librehup_vehicle_apps::{AppPage, CardSwitch, DriverSide, PageArea, VehicleApp};

use crate::{
    AppId, Apps, LaunchTarget, LaunchableActivities, LaunchableActivity, LaunchableTemplatedApps,
    Launcher, LauncherAction, LauncherIcons, LauncherIconsError, LauncherMenu, Part, ProjectedApps,
    ShellApp,
};

mod app_access;
mod menu;
mod motion;
mod open_apps;
mod projected_apps;
mod state_layers;
mod templated_apps;

const SCREEN: Size = Size::new(Dp::new(1280.0), Dp::new(480.0));
const SWIPE_FLING: Duration = Duration::from_secs(3);
const ENTRANCE: Duration = Duration::from_secs(1);
const NAMES: [&str; 7] = ["Gamma", "Alpha", "Zeta", "Delta", "Beta", "Eta", "Epsilon"];
const HOME_ABLE: &str = "Alpha";

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Icon(lavashell_lucide::Error),
    LauncherIcons(LauncherIconsError),
    NotListed(&'static str),
}

impl From<LauncherIconsError> for TestError {
    fn from(error: LauncherIconsError) -> Self {
        Self::LauncherIcons(error)
    }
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

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Support(_) => formatter.write_str("the view under test cannot be checked"),
            Self::Icon(_) => formatter.write_str("the icon of a test app cannot be decoded"),
            Self::LauncherIcons(_) => formatter.write_str("the launcher cannot be built"),
            Self::NotListed(name) => write!(formatter, "the launcher does not list {name}"),
        }
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Icon(error) => Some(error),
            Self::LauncherIcons(error) => Some(error),
            Self::NotListed(_) => None,
        }
    }
}

type TestResult = Result<(), TestError>;

struct EmptyPage;

impl AppPage for EmptyPage {
    fn compose(
        &self,
        _: &mut lavashell_core::prelude::Ui,
        _: &VehicleTheme,
        _: &PageArea,
        _: Option<&CardSwitch>,
    ) {
    }
}

#[derive(Clone)]
enum OpenAppByName {
    Included(&'static str),
    Hosted(HostedApp),
}

struct Listing {
    screen: Size,
    driver_side: DriverSide,
    color_scheme: ColorScheme,
    activities: LaunchableActivities,
    projected_apps: ProjectedApps,
    templated_apps: LaunchableTemplatedApps,
    app_access: AppAccessPolicy,
    open_apps: Vec<OpenAppByName>,
    home_apps: Vec<HomeApp>,
}

impl Listing {
    fn new(driver_side: DriverSide) -> Self {
        Self {
            screen: SCREEN,
            driver_side,
            color_scheme: ColorScheme::Dark,
            activities: LaunchableActivities::default(),
            projected_apps: ProjectedApps::default(),
            templated_apps: LaunchableTemplatedApps::default(),
            app_access: AppAccessPolicy::new(),
            open_apps: Vec::new(),
            home_apps: Vec::new(),
        }
    }
}

struct Shown {
    screen: Screen,
    ids: Vec<(AppId, &'static str)>,
    actions: Rc<RefCell<Vec<LauncherAction>>>,
    theme: VehicleTheme,
    menu: LauncherMenu,
}

impl Shown {
    fn new(driver_side: DriverSide) -> Result<Self, TestError> {
        Self::showing(Listing::new(driver_side))
    }

    fn in_scheme(driver_side: DriverSide, color_scheme: ColorScheme) -> Result<Self, TestError> {
        Self::showing(Listing {
            color_scheme,
            ..Listing::new(driver_side)
        })
    }

    fn listing(
        driver_side: DriverSide,
        color_scheme: ColorScheme,
        activities: LaunchableActivities,
    ) -> Result<Self, TestError> {
        Self::showing(Listing {
            color_scheme,
            activities,
            ..Listing::new(driver_side)
        })
    }

    fn showing(listing: Listing) -> Result<Self, TestError> {
        let mut shown = Self::opening(listing)?;
        shown.screen.come_to_rest(ENTRANCE)?;
        Ok(shown)
    }

    fn opening(listing: Listing) -> Result<Self, TestError> {
        let Listing {
            screen: screen_size,
            driver_side,
            color_scheme,
            activities,
            projected_apps,
            templated_apps,
            app_access,
            open_apps,
            home_apps,
        } = listing;
        let apps = NAMES
            .into_iter()
            .map(|name| {
                Ok(VehicleApp {
                    name,
                    icon: lavashell_lucide::GAUGE.icon()?,
                    page: Box::new(EmptyPage),
                    card: None,
                    home: (name == HOME_ABLE).then(|| IncludedAppKey::new(HOME_ABLE)),
                })
            })
            .collect::<Result<Vec<_>, TestError>>()?;
        let apps = Apps::new(apps);
        let ids: Vec<_> = apps.iter().map(|(id, app)| (id, app.name)).collect();
        let open_apps = (open_apps.into_iter())
            .map(|open| match open {
                OpenAppByName::Included(name) => (ids.iter())
                    .find(|&&(_, listed)| listed == name)
                    .map(|&(id, _)| ShellApp::Included(id))
                    .ok_or(TestError::NotListed(name)),
                OpenAppByName::Hosted(app) => Ok(ShellApp::Hosted(app)),
            })
            .collect::<Result<Vec<_>, TestError>>()?;
        let icons = LauncherIcons::new()?;
        let theme = VehicleTheme::vehicle(&Wallpaper::default().palettes(), color_scheme);
        let shown_theme = theme.clone();
        let actions = Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&actions);
        let taps = Taps::new(move |action| record.borrow_mut().push(action));
        let menu = LauncherMenu::default();
        let shown_menu = menu.clone();
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            let launcher = Launcher {
                theme: &shown_theme,
                icons: &icons,
                language: Language::En,
                apps: &apps,
                activities: &activities,
                projected_apps: &projected_apps,
                templated_apps: &templated_apps,
                app_access: &app_access,
                open_apps_last_used_first: &open_apps,
                app_below: None,
                home_apps: &home_apps,
                menu: &shown_menu,
                taps: &taps,
            };
            launcher.compose(ui, screen_size, ScreenEdge::Bottom, driver_side);
        });
        let screen = Screen::new(view, Viewport::new(screen_size, Density::ONE));
        Ok(Self {
            screen,
            ids,
            actions,
            theme,
            menu,
        })
    }

    fn bounds(&self, part: Part) -> Result<Rect, TestError> {
        Ok(self.screen.bounds(&part.tag())?)
    }

    fn composes(&self, part: Part) -> bool {
        self.screen.view().bounds_of(&part.tag()).is_some()
    }

    fn id_of(&self, name: &'static str) -> Result<AppId, TestError> {
        (self.ids.iter())
            .find(|&&(_, listed)| listed == name)
            .map(|&(id, _)| id)
            .ok_or(TestError::NotListed(name))
    }

    fn tap(&mut self, part: Part) -> TestResult {
        self.screen.tap(&part.tag())?;
        Ok(self.screen.settle(STATE_CHANGE)?)
    }

    fn long_press(&mut self, part: Part) -> TestResult {
        self.screen.long_press(&part.tag(), past_long_press())?;
        Ok(self.screen.settle(STATE_CHANGE)?)
    }

    fn taken_actions(&self) -> Vec<LauncherAction> {
        self.actions.take()
    }
}

fn past_long_press() -> Duration {
    LONG_PRESS * 2
}

#[test]
fn the_apps_are_listed_by_name_and_a_tap_opens_the_app_tapped() -> TestResult {
    let mut shown = Shown::new(DriverSide::Left)?;
    let names: Vec<_> = shown.ids.iter().map(|&(_, name)| name).collect();
    let mut sorted = NAMES.to_vec();
    sorted.sort_unstable();
    assert_eq!(names, sorted);

    let (last, _) = shown.ids[NAMES.len() - 1];
    shown.screen.tap(&Part::App(last).tag())?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::Launch(LaunchTarget::Included(last))]
    );
    Ok(())
}

#[test]
fn activities_are_listed_by_label_among_the_apps_and_a_tap_launches_the_activity() -> TestResult {
    let gallery = ActivityName::new("org.example.gallery", "org.example.gallery.Main");
    let notes = ActivityName::new("org.example.notes", "org.example.notes.Main");
    let activity = |name: &ActivityName, label: &str| LaunchableActivity {
        name: name.clone(),
        label: label.to_owned(),
        icon: None,
    };
    let activities =
        LaunchableActivities::new(vec![activity(&notes, "Zz Notes"), activity(&gallery, "Cc")]);
    let mut shown = Shown::listing(DriverSide::Left, ColorScheme::Dark, activities.clone())?;
    let places: Vec<_> = activities.iter().map(|(place, _)| place).collect();
    let [gallery_place, notes_place] = places[..] else {
        panic!("two activities are listed: {places:?}");
    };
    let beta = shown.bounds(Part::App(shown.ids[1].0))?;
    let delta = shown.bounds(Part::App(shown.ids[2].0))?;
    let listed_gallery = shown.bounds(Part::Activity(gallery_place))?;
    let (zeta, _) = shown.ids[NAMES.len() - 1];
    let listed_notes = shown.bounds(Part::Activity(notes_place))?;
    let after_zeta = shown.bounds(Part::App(zeta))?;

    assert!(beta.y < listed_gallery.y && listed_gallery.y < delta.y);
    assert!(listed_notes.x > after_zeta.x || listed_notes.y > after_zeta.y);
    shown.screen.tap(&Part::Activity(gallery_place).tag())?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::Launch(LaunchTarget::Activity(gallery))]
    );
    Ok(())
}

#[test]
fn apps_beyond_a_full_column_continue_at_the_top_of_the_next_column_away_from_the_driver()
-> TestResult {
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let shown = Shown::new(driver_side)?;
        let card = shown.bounds(Part::Card)?;
        let places = (shown.ids.iter())
            .map(|&(id, _)| shown.bounds(Part::App(id)))
            .collect::<Result<Vec<_>, _>>()?;
        let first = places[0];
        let Some(rows) = places.iter().position(|place| place.x != first.x) else {
            panic!("{driver_side:?}: every app lies in one column");
        };

        assert!(places.iter().all(|&place| encloses(card, place)));
        assert!(places[..rows].windows(2).all(|pair| pair[0].y < pair[1].y));
        assert_eq!(places[rows].y, first.y, "{driver_side:?}");
        let (left, right) = (
            first.x - card.x,
            card.x + card.width - first.x - first.width,
        );
        match driver_side {
            DriverSide::Left => {
                assert!(places[rows].x > first.x);
                assert!(left < right);
            }
            DriverSide::Right => {
                assert!(places[rows].x < first.x);
                assert!(right < left);
            }
        }
    }
    Ok(())
}

#[test]
fn every_entry_of_a_long_list_is_reached_by_swiping_the_columns_toward_the_driver() -> TestResult {
    let activities = LaunchableActivities::new(
        (0..150)
            .map(|index| LaunchableActivity {
                name: ActivityName::new(format!("org.example.app{index}"), "Main"),
                label: format!("App {index:03}"),
                icon: None,
            })
            .collect(),
    );
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let mut shown = Shown::listing(driver_side, ColorScheme::Dark, activities.clone())?;
        let card = shown.bounds(Part::Card)?;
        let (first, _) = shown.ids[0];
        let (last, _) = shown.ids[NAMES.len() - 1];
        let first_place = shown.bounds(Part::App(first))?;
        assert!(encloses(card, first_place), "{driver_side:?}");
        assert!(
            !encloses(card, shown.bounds(Part::App(last))?),
            "{driver_side:?}"
        );

        let middle = card.center();
        let toward_driver = card.width / 2.0;
        let lifted = match driver_side {
            DriverSide::Left => Point::new(middle.x - toward_driver, middle.y),
            DriverSide::Right => Point::new(middle.x + toward_driver, middle.y),
        };
        while !encloses(card, shown.bounds(Part::App(last))?) {
            let before = shown.bounds(Part::App(last))?;
            shown.screen.swipe(middle, lifted)?;
            shown.screen.settle(SWIPE_FLING)?;
            let after = shown.bounds(Part::App(last))?;
            assert_ne!(
                after.x, before.x,
                "{driver_side:?}: a swipe left the columns in place"
            );
        }

        assert!(
            !encloses(card, shown.bounds(Part::App(first))?),
            "{driver_side:?}"
        );
        shown.screen.tap(&Part::App(last).tag())?;
        assert_eq!(
            shown.taken_actions(),
            [LauncherAction::Launch(LaunchTarget::Included(last))]
        );
    }
    Ok(())
}
