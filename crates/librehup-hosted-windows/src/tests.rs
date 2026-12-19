// SPDX-License-Identifier: GPL-3.0-only
use std::cell::{Cell, RefCell};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Duration;

use lavashell_core::prelude::PixelSize;
use librehup_shell_insets::{PixelInsets, PixelWindowInsets};
use librehup_shell_model::{CardName, PageName};

mod field_edit;

use crate::{
    AppWindows, Appearance, Argb, Finger, HostedWindowError, HostedWindows, LayoutDirection,
    ScreenValues, TimedTouch, TouchPhase, WindowCall, WindowPlace, WindowRole, WindowSurfaces,
    WindowTouch, WindowValues,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Refused;

type Surface = u32;
type Key = &'static str;
type Failures = Vec<HostedWindowError<Key, Refused, Refused>>;

#[derive(Clone, Debug, PartialEq)]
enum Called {
    Open {
        window: u8,
        role: WindowRole,
        surface: Surface,
        values: WindowValues,
        shown: bool,
    },
    Resize {
        window: u8,
        surface: Surface,
        values: WindowValues,
    },
    Update(u8, WindowValues),
    Show(u8),
    Stop(u8),
    Close(u8),
    Touch(u8, TimedTouch),
    Back(u8),
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Surfaced {
    Made(String, PixelSize),
    Released(String),
}

#[derive(Default)]
struct FakeSurfaces {
    made: RefCell<Vec<Surfaced>>,
    handed_out: Cell<Surface>,
    refuses: Cell<bool>,
    refuses_release: Cell<bool>,
}

impl WindowSurfaces<Key> for FakeSurfaces {
    type Surface = Surface;
    type Error = Refused;

    fn surface(&mut self, key: &Key, size: PixelSize) -> Result<Surface, Refused> {
        let made = Surfaced::Made((*key).to_owned(), size);
        self.made.borrow_mut().push(made);
        if self.refuses.get() {
            return Err(Refused);
        }
        self.handed_out.set(self.handed_out.get() + 1);
        Ok(self.handed_out.get())
    }

    fn release(&mut self, key: &Key) -> Result<(), Refused> {
        let released = Surfaced::Released((*key).to_owned());
        self.made.borrow_mut().push(released);
        if self.refuses_release.get() {
            return Err(Refused);
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct FakeApps {
    called: Rc<RefCell<Vec<Called>>>,
    refuses: Rc<Cell<bool>>,
}

impl AppWindows for FakeApps {
    type Window = u8;
    type Surface = Surface;
    type Error = Refused;

    fn call(&mut self, window: &u8, call: WindowCall<'_, Surface>) -> Result<(), Refused> {
        let window = *window;
        let called = match call {
            WindowCall::Open {
                role,
                surface,
                values,
                shown,
            } => Called::Open {
                window,
                role: role.clone(),
                surface: *surface,
                values: values.clone(),
                shown,
            },
            WindowCall::Resize { surface, values } => Called::Resize {
                window,
                surface: *surface,
                values: values.clone(),
            },
            WindowCall::Update(values) => Called::Update(window, values.clone()),
            WindowCall::Show => Called::Show(window),
            WindowCall::Stop => Called::Stop(window),
            WindowCall::Close => Called::Close(window),
            WindowCall::Touch(touch) => Called::Touch(window, touch),
            WindowCall::Back => Called::Back(window),
        };
        self.called.borrow_mut().push(called);
        if self.refuses.get() {
            return Err(Refused);
        }
        Ok(())
    }
}

struct Faked {
    windows: HostedWindows<Key, FakeApps>,
    surfaces: FakeSurfaces,
    apps: FakeApps,
}

impl Faked {
    fn new() -> Self {
        let apps = FakeApps::default();
        Self {
            windows: HostedWindows::new(apps.clone()),
            surfaces: FakeSurfaces::default(),
            apps,
        }
    }

    fn try_place(&mut self, placed: &[WindowPlace<Key, u8>]) -> Failures {
        (self.windows).place(&mut self.surfaces, placed.to_vec())
    }

    fn place(&mut self, placed: &[WindowPlace<Key, u8>]) {
        let failures = self.try_place(placed);
        assert!(matches!(failures.as_slice(), []), "{failures:?}");
    }

    fn called(&self) -> Vec<Called> {
        self.apps.called.take()
    }

    fn surfaced(&self) -> Vec<Surfaced> {
        self.surfaces.made.take()
    }
}

const DENSITY_DPI: NonZeroU32 = NonZeroU32::MIN.saturating_add(159);
const SMALL: PixelSize = PixelSize::new(200, 100);
const LARGE: PixelSize = PixelSize::new(300, 200);

fn screen() -> Rc<ScreenValues> {
    Rc::new(ScreenValues {
        font_scale: 1.0,
        locale: None,
        layout_direction: LayoutDirection::LeftToRight,
        appearance: Appearance::Dark,
        accent: Argb(0xff_33_66_99),
        reduce_motion: false,
    })
}

fn card(name: &str) -> WindowRole {
    WindowRole::Card(CardName::new(name))
}

fn values(size: PixelSize) -> WindowValues {
    WindowValues {
        size,
        density_dpi: DENSITY_DPI,
        insets: PixelWindowInsets::default(),
        screen: screen(),
    }
}

fn placed(key: Key, window: u8, size: PixelSize) -> WindowPlace<Key, u8> {
    WindowPlace {
        key,
        window,
        role: card(key),
        values: values(size),
        shown: true,
    }
}

fn stopped(key: Key, window: u8, size: PixelSize) -> WindowPlace<Key, u8> {
    WindowPlace {
        shown: false,
        ..placed(key, window, size)
    }
}

fn opened(window: u8, key: Key, surface: Surface, values: WindowValues) -> Called {
    opened_with(window, key, surface, values, true)
}

fn opened_stopped(window: u8, key: Key, surface: Surface, values: WindowValues) -> Called {
    opened_with(window, key, surface, values, false)
}

fn opened_with(
    window: u8,
    key: Key,
    surface: Surface,
    values: WindowValues,
    shown: bool,
) -> Called {
    Called::Open {
        window,
        role: card(key),
        surface,
        values,
        shown,
    }
}

#[test]
fn a_placed_card_opens_its_window_with_a_surface_of_its_place() {
    let player = "player";
    let mut windows = Faked::new();

    windows.place(&[placed(player, 7, SMALL)]);

    assert_eq!(
        windows.surfaced(),
        [Surfaced::Made("player".to_owned(), SMALL)]
    );
    assert_eq!(
        windows.called(),
        [opened(7, "player", 1, values(SMALL)), Called::Show(7)]
    );
    windows.place(&[placed(player, 7, SMALL)]);
    assert_eq!(windows.called(), []);
}

#[test]
fn a_card_that_loses_its_place_closes_its_window_and_releases_its_surface() {
    let [first, last] = ["first", "last"];
    let mut windows = Faked::new();
    windows.place(&[placed(first, 1, SMALL), placed(last, 2, SMALL)]);
    let _opened = (windows.called(), windows.surfaced());

    windows.place(&[placed(last, 2, SMALL)]);

    assert_eq!(windows.called(), [Called::Close(1)]);
    assert_eq!(windows.surfaced(), [Surfaced::Released("first".to_owned())]);
}

#[test]
fn a_new_size_or_density_resizes_with_a_new_surface_and_new_values_update_the_window() {
    let player = "player";
    let mut windows = Faked::new();
    windows.place(&[placed(player, 3, SMALL)]);
    let _opened = (windows.called(), windows.surfaced());
    let denser = WindowValues {
        density_dpi: DENSITY_DPI.saturating_add(80),
        ..values(LARGE)
    };
    let larger_text = WindowValues {
        screen: Rc::new(ScreenValues {
            font_scale: 1.3,
            ..(*screen()).clone()
        }),
        ..denser.clone()
    };

    let place = |values: &WindowValues| WindowPlace {
        values: values.clone(),
        ..placed(player, 3, LARGE)
    };

    windows.place(&[placed(player, 3, LARGE)]);
    windows.place(&[place(&denser)]);
    windows.place(&[place(&larger_text)]);
    windows.place(&[WindowPlace {
        shown: false,
        ..place(&larger_text)
    }]);

    assert_eq!(
        windows.called(),
        [
            Called::Resize {
                window: 3,
                surface: 2,
                values: values(LARGE),
            },
            Called::Resize {
                window: 3,
                surface: 3,
                values: denser.clone(),
            },
            Called::Update(3, larger_text),
            Called::Stop(3),
        ]
    );
}

#[test]
fn a_card_shown_in_a_new_window_closes_the_earlier_window() {
    let player = "player";
    let mut windows = Faked::new();
    windows.place(&[stopped(player, 1, SMALL)]);
    let _opened = (windows.called(), windows.surfaced());

    windows.place(&[stopped(player, 2, SMALL)]);

    assert_eq!(
        windows.called(),
        [
            Called::Close(1),
            opened_stopped(2, "player", 2, values(SMALL))
        ]
    );
}

fn touch(phase: TouchPhase, x: f64) -> WindowTouch {
    finger_touch(Finger::FIRST, phase, x)
}

fn finger_touch(finger: Finger, phase: TouchPhase, x: f64) -> WindowTouch {
    WindowTouch {
        finger,
        phase,
        x,
        y: 20.0,
    }
}

const fn millis(value: u64) -> Duration {
    Duration::from_millis(value)
}

impl Faked {
    fn touch(&mut self, key: Key, touch: WindowTouch, at: Duration) {
        let touched: Result<(), HostedWindowError<Key, Refused, Refused>> =
            self.windows.touch(&key, touch, at);
        assert!(touched.is_ok(), "{touched:?}");
    }
}

#[test]
fn a_touch_goes_to_the_open_window_of_its_card_with_the_time_of_its_press() {
    let [player, unplaced] = ["player", "unplaced"];
    let mut windows = Faked::new();
    windows.place(&[placed(player, 4, SMALL)]);
    let _opened = windows.called();
    let [down, moved, up] = [
        touch(TouchPhase::Down, 10.0),
        touch(TouchPhase::Move, 30.0),
        touch(TouchPhase::Up, 30.0),
    ];

    windows.touch(player, down, millis(100));
    windows.touch(unplaced, down, millis(110));
    windows.touch(player, moved, millis(120));
    windows.touch(player, up, millis(130));

    let timed = |touch, at| TimedTouch {
        touch,
        down_at: millis(100),
        at: millis(at),
    };
    assert_eq!(
        windows.called(),
        [
            Called::Touch(4, timed(down, 100)),
            Called::Touch(4, timed(moved, 120)),
            Called::Touch(4, timed(up, 130)),
        ]
    );
}

#[test]
fn a_touch_that_continues_a_gesture_that_the_window_did_not_see_pressed_is_dropped() {
    let player = "player";
    let mut windows = Faked::new();
    windows.place(&[placed(player, 4, SMALL)]);
    let _opened = windows.called();

    windows.touch(player, touch(TouchPhase::Move, 30.0), millis(120));
    windows.touch(player, touch(TouchPhase::Up, 30.0), millis(130));

    assert_eq!(windows.called(), []);
}

#[test]
fn a_touch_that_is_down_is_cancelled_before_its_window_stops_or_closes() {
    let player = "player";
    let moved = touch(TouchPhase::Move, 30.0);
    let cancelled = TimedTouch {
        touch: touch(TouchPhase::Cancel, 30.0),
        down_at: millis(100),
        at: millis(120),
    };
    for closes in [false, true] {
        let mut windows = Faked::new();
        windows.place(&[placed(player, 4, SMALL)]);
        let _opened = (windows.called(), windows.surfaced());
        windows.touch(player, touch(TouchPhase::Down, 10.0), millis(100));
        windows.touch(player, moved, millis(120));
        let _touched = windows.called();

        let ended = if closes {
            windows.place(&[]);
            Called::Close(4)
        } else {
            windows.place(&[stopped(player, 4, SMALL)]);
            Called::Stop(4)
        };

        assert_eq!(windows.called(), [Called::Touch(4, cancelled), ended]);
    }
}

#[test]
fn a_window_whose_open_call_fails_releases_its_surface_and_opens_at_the_next_place() {
    let player = "player";
    let mut windows = Faked::new();
    windows.apps.refuses.set(true);

    let failures = windows.try_place(&[placed(player, 1, SMALL)]);

    assert!(matches!(
        failures.as_slice(),
        [HostedWindowError::Call { .. }]
    ));
    assert_eq!(
        windows.surfaced(),
        [
            Surfaced::Made("player".to_owned(), SMALL),
            Surfaced::Released("player".to_owned())
        ]
    );
    assert_eq!(windows.called(), [opened(1, "player", 1, values(SMALL))]);
    windows.apps.refuses.set(false);
    windows.place(&[placed(player, 1, SMALL)]);
    assert_eq!(
        windows.called(),
        [opened(1, "player", 2, values(SMALL)), Called::Show(1)]
    );
}

#[test]
fn a_surface_that_fails_for_a_new_size_closes_the_window() {
    let player = "player";
    let mut windows = Faked::new();
    windows.place(&[placed(player, 5, SMALL)]);
    let _opened = (windows.called(), windows.surfaced());
    windows.surfaces.refuses.set(true);

    let failures = windows.try_place(&[placed(player, 5, LARGE)]);

    assert!(matches!(
        failures.as_slice(),
        [HostedWindowError::Surface { .. }]
    ));
    assert_eq!(windows.called(), [Called::Close(5)]);
    assert_eq!(
        windows.surfaced(),
        [
            Surfaced::Made("player".to_owned(), LARGE),
            Surfaced::Released("player".to_owned())
        ]
    );
}

#[test]
fn closing_every_window_releases_every_surface() {
    let [first, second] = ["first", "second"];
    let mut windows = Faked::new();
    windows.place(&[placed(first, 1, SMALL), placed(second, 2, SMALL)]);
    let _opened = (windows.called(), windows.surfaced());

    let failures = windows.windows.close_all(&mut windows.surfaces);

    assert!(matches!(failures.as_slice(), []));
    assert_eq!(windows.called(), [Called::Close(1), Called::Close(2)]);
    assert_eq!(
        windows.surfaced(),
        [
            Surfaced::Released("first".to_owned()),
            Surfaced::Released("second".to_owned())
        ]
    );
}

#[test]
fn a_surface_that_cannot_be_released_is_reported_and_the_window_still_closes() {
    let player = "player";
    let mut windows = Faked::new();
    windows.place(&[placed(player, 3, SMALL)]);
    assert_eq!(
        windows.called(),
        [opened(3, "player", 1, values(SMALL)), Called::Show(3)]
    );
    assert_eq!(
        windows.surfaced(),
        [Surfaced::Made("player".to_owned(), SMALL)]
    );
    windows.surfaces.refuses_release.set(true);

    let failures = windows.try_place(&[]);

    assert!(matches!(
        failures.as_slice(),
        [HostedWindowError::Release {
            key: "player",
            error: Refused
        }]
    ));
    assert_eq!(windows.called(), [Called::Close(3)]);
    assert_eq!(
        windows.surfaced(),
        [Surfaced::Released("player".to_owned())]
    );
    windows.surfaces.refuses_release.set(false);
    windows.place(&[placed(player, 3, SMALL)]);
    assert_eq!(
        windows.called(),
        [opened(3, "player", 2, values(SMALL)), Called::Show(3)]
    );
}

#[test]
fn each_window_opens_in_its_role_and_a_new_role_opens_it_again() {
    let mut windows = Faked::new();
    let home = WindowPlace {
        role: WindowRole::Home,
        ..placed("home", 1, LARGE)
    };
    let episode = WindowRole::App(Some(PageName::new("episode")));
    let page = WindowPlace {
        role: episode.clone(),
        ..stopped("page", 2, LARGE)
    };

    windows.place(&[home.clone(), page.clone()]);
    let as_card = WindowPlace {
        role: card("page"),
        ..page.clone()
    };
    windows.place(&[home, as_card]);

    assert_eq!(
        windows.called(),
        [
            Called::Open {
                window: 1,
                role: WindowRole::Home,
                surface: 1,
                values: values(LARGE),
                shown: true,
            },
            Called::Show(1),
            Called::Open {
                window: 2,
                role: episode,
                surface: 2,
                values: values(LARGE),
                shown: false,
            },
            Called::Close(2),
            opened_stopped(2, "page", 3, values(LARGE)),
        ]
    );
}

#[test]
fn new_insets_update_the_window_without_a_new_surface() {
    let mut windows = Faked::new();
    windows.place(&[placed("player", 1, LARGE)]);
    let _opened = (windows.called(), windows.surfaced());
    let bar = PixelInsets {
        left: 0,
        top: 0,
        right: 0,
        bottom: 112,
    };
    let inset = WindowValues {
        insets: PixelWindowInsets {
            visible: bar,
            stable: bar,
            ..PixelWindowInsets::default()
        },
        ..values(LARGE)
    };

    windows.place(&[WindowPlace {
        values: inset.clone(),
        ..placed("player", 1, LARGE)
    }]);

    assert_eq!(windows.called(), [Called::Update(1, inset)]);
    assert_eq!(windows.surfaced(), []);
}

#[test]
fn back_goes_to_the_open_window_and_a_window_not_open_takes_none() {
    let mut windows = Faked::new();
    windows.place(&[placed("player", 6, SMALL)]);
    let _opened = windows.called();

    let taken: Result<(), HostedWindowError<Key, Refused, Refused>> =
        windows.windows.back(&"player");
    let not_open: Result<(), HostedWindowError<Key, Refused, Refused>> =
        windows.windows.back(&"queue");

    assert!(taken.is_ok(), "{taken:?}");
    assert!(matches!(not_open, Err(HostedWindowError::NotOpen("queue"))));
    assert_eq!(windows.called(), [Called::Back(6)]);
}

#[test]
fn a_window_under_another_stays_open_and_stopped_until_it_shows() {
    let mut windows = Faked::new();
    windows.place(&[placed("list", 1, LARGE)]);
    windows.place(&[stopped("list", 1, LARGE), placed("episode", 2, LARGE)]);
    let _opened = windows.called();

    windows.place(&[placed("list", 1, LARGE)]);

    assert_eq!(windows.called(), [Called::Close(2), Called::Show(1)]);
}

#[test]
fn a_window_opened_stopped_reports_shown_false_and_shows_only_when_placed_shown() {
    let player = "player";
    let mut windows = Faked::new();

    windows.place(&[stopped(player, 1, SMALL)]);

    assert_eq!(
        windows.called(),
        [opened_stopped(1, "player", 1, values(SMALL))]
    );
    windows.place(&[placed(player, 1, SMALL)]);
    assert_eq!(windows.called(), [Called::Show(1)]);
}

#[test]
fn each_finger_keeps_the_time_of_its_own_press_and_lifts_alone() {
    let player = "player";
    let second = Finger::new(1);
    let mut windows = Faked::new();
    windows.place(&[placed(player, 4, SMALL)]);
    assert_eq!(
        windows.called(),
        [opened(4, "player", 1, values(SMALL)), Called::Show(4)]
    );
    let [first_down, second_down, first_up, second_moved] = [
        touch(TouchPhase::Down, 10.0),
        finger_touch(second, TouchPhase::Down, 50.0),
        touch(TouchPhase::Up, 10.0),
        finger_touch(second, TouchPhase::Move, 60.0),
    ];

    windows.touch(player, first_down, millis(100));
    windows.touch(player, second_down, millis(110));
    windows.touch(player, first_up, millis(120));
    windows.touch(player, second_moved, millis(130));
    windows.touch(player, touch(TouchPhase::Move, 15.0), millis(140));

    let timed = |touch, down_at, at| TimedTouch {
        touch,
        down_at: millis(down_at),
        at: millis(at),
    };
    assert_eq!(
        windows.called(),
        [
            Called::Touch(4, timed(first_down, 100, 100)),
            Called::Touch(4, timed(second_down, 110, 110)),
            Called::Touch(4, timed(first_up, 100, 120)),
            Called::Touch(4, timed(second_moved, 110, 130)),
        ]
    );
}

#[test]
fn every_finger_that_is_down_is_cancelled_when_its_window_closes() {
    let player = "player";
    let second = Finger::new(1);
    let mut windows = Faked::new();
    windows.place(&[placed(player, 4, SMALL)]);
    windows.touch(player, touch(TouchPhase::Down, 10.0), millis(100));
    windows.touch(
        player,
        finger_touch(second, TouchPhase::Down, 50.0),
        millis(110),
    );
    assert_eq!(windows.called().len(), 4);

    windows.place(&[]);

    let cancelled = |finger, x, down_at| TimedTouch {
        touch: finger_touch(finger, TouchPhase::Cancel, x),
        down_at: millis(down_at),
        at: millis(down_at),
    };
    assert_eq!(
        windows.called(),
        [
            Called::Touch(4, cancelled(Finger::FIRST, 10.0, 100)),
            Called::Touch(4, cancelled(second, 50.0, 110)),
            Called::Close(4),
        ]
    );
}

#[test]
fn a_window_placed_twice_at_once_opens_once_and_reports_the_second_place() {
    let mut windows = Faked::new();

    let failures = windows.try_place(&[placed("player", 1, SMALL), placed("player", 2, SMALL)]);

    assert!(matches!(
        failures.as_slice(),
        [HostedWindowError::PlacedTwice("player")]
    ));
    assert_eq!(
        windows.called(),
        [opened(1, "player", 1, values(SMALL)), Called::Show(1)]
    );
}

#[test]
fn a_window_that_loses_its_place_closes_before_the_window_that_takes_its_place_opens() {
    let mut windows = Faked::new();
    windows.place(&[placed("page", 1, SMALL)]);
    assert_eq!(
        windows.called(),
        [opened(1, "page", 1, values(SMALL)), Called::Show(1)]
    );

    windows.place(&[placed("home", 2, SMALL)]);

    assert_eq!(
        windows.called(),
        [
            Called::Close(1),
            opened(2, "home", 2, values(SMALL)),
            Called::Show(2)
        ]
    );
}

#[test]
fn an_open_window_and_its_key_find_each_other_until_the_window_closes() {
    let [player, map] = ["player", "map"];
    let mut windows = Faked::new();
    windows.place(&[placed(player, 1, SMALL), placed(map, 2, SMALL)]);

    assert_eq!(windows.windows.window_of(&map), Some(&2));
    assert_eq!(windows.windows.key_of(&1), Some(&player));
    windows.place(&[placed(player, 1, SMALL)]);
    assert_eq!(windows.windows.window_of(&map), None);
    assert_eq!(windows.windows.key_of(&2), None);
}
