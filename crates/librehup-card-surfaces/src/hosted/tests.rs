// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, ColorScheme, Density, Dp, InputEvent, Modifier, NumberError, PixelSize, Point, Size,
    StreamId, StreamImage, TouchId, View, Viewport,
};
use lavashell_test_fixtures::finger_at_millis;
use librehup_hosted_windows::{Finger, TouchPhase, WindowTouch};
use librehup_screens_test_support::{Screen, SupportError, Wallpaper};
use librehup_screens_theme::{PartThemes, Spacing};
use librehup_screens_vehicle_home::{
    CardContents, CardPlace, FixedCardContent, HomeRoom, ShownContent, compose_card_frames,
    frame_cards,
};
use librehup_shell_model::{
    CardError, CardId, CardName, HostedApp, PageNumber, ProviderId, Shell, ShellWindow,
};

use super::{HostedWindowContent, HostedWindowContents};

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Card(CardError),
    Density(NumberError),
}

impl From<SupportError> for TestError {
    fn from(error: SupportError) -> Self {
        Self::Support(error)
    }
}

impl From<CardError> for TestError {
    fn from(error: CardError) -> Self {
        Self::Card(error)
    }
}

impl From<NumberError> for TestError {
    fn from(error: NumberError) -> Self {
        Self::Density(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Support(_) => formatter.write_str("the view under test cannot be checked"),
            Self::Card(_) => formatter.write_str("a card of the test cannot be registered"),
            Self::Density(_) => formatter.write_str("the density of the test is not valid"),
        }
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Card(error) => Some(error),
            Self::Density(error) => Some(error),
        }
    }
}

const HOME: Size = Size::new(Dp::new(914.0), Dp::new(468.0));

#[test]
fn a_hosted_card_sends_the_touches_of_each_pointer_in_its_finger_slot_and_pixels_of_its_window()
-> Result<(), TestError> {
    let hosted = CardId::new(ProviderId::new("org.example.app"), CardName::new("hosted"));
    let density = Density::from_dpi(320.0)?;
    let room = HomeRoom {
        size: HOME,
        density,
    };
    let mut shell = Shell::new();
    shell.register_card(hosted.clone(), 0, true)?;
    let sent = Rc::new(RefCell::new(Vec::new()));
    let received = Rc::clone(&sent);
    let content: Rc<dyn FixedCardContent> = Rc::new(HostedWindowContent::new(move |touch| {
        received.borrow_mut().push(touch);
    }));
    let shown = ShownContent::Fixed {
        requested: Some(Size::new(Dp::new(240.0), Dp::new(120.0))),
        content,
    };
    let contents = CardContents::from_iter([(hosted.clone(), shown)]);
    let frames = frame_cards(&shell, &contents, room, &Spacing::default());
    let themes = PartThemes::new(&Wallpaper::default().palettes(), ColorScheme::Light);
    let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
        let whole = Modifier::new().fill_max_width().fill_max_height();
        ui.stack(whole, |ui| {
            compose_card_frames(ui, &themes, &frames, CardPlace::WholeRoom, Align::Start);
        });
    });
    let mut screen = Screen::new(view, Viewport::new(HOME, Density::ONE));
    screen.frame()?;
    let card = screen.bounds(&hosted.to_string())?;
    let at = |x: f64, y: f64| Point::new(card.x + Dp::new(x), card.y + Dp::new(y));
    let touch =
        |point: i32, x: f64, y: f64| finger_at_millis(TouchId { seat: 0, point }, at(x, y), 0);

    screen.input(InputEvent::TouchDown(touch(0, 60.0, 24.0)));
    screen.input(InputEvent::TouchDown(touch(1, 30.0, 30.0)));
    screen.input(InputEvent::TouchMove(touch(1, 40.0, 40.0)));
    screen.input(InputEvent::TouchMove(touch(0, 120.0, 48.0)));
    screen.input(InputEvent::TouchUp(touch(0, 120.0, 48.0)));
    screen.input(InputEvent::TouchDown(touch(2, 10.0, 10.0)));
    screen.input(InputEvent::TouchUp(touch(1, 40.0, 40.0)));
    screen.input(InputEvent::TouchUp(touch(2, 10.0, 10.0)));

    let [first, second] = [Finger::FIRST, Finger::new(1)];
    let pixels = |finger, phase, x: f64, y: f64| WindowTouch {
        finger,
        phase,
        x: x * density.get(),
        y: y * density.get(),
    };
    assert_eq!(
        *sent.borrow(),
        [
            pixels(first, TouchPhase::Down, 60.0, 24.0),
            pixels(second, TouchPhase::Down, 30.0, 30.0),
            pixels(second, TouchPhase::Move, 40.0, 40.0),
            pixels(first, TouchPhase::Move, 120.0, 48.0),
            pixels(first, TouchPhase::Up, 120.0, 48.0),
            pixels(first, TouchPhase::Down, 10.0, 10.0),
            pixels(second, TouchPhase::Up, 40.0, 40.0),
            pixels(first, TouchPhase::Up, 10.0, 10.0),
        ]
    );
    Ok(())
}

#[test]
fn a_window_listed_again_keeps_its_content_and_an_unlisted_window_takes_no_frames() {
    let window = ShellWindow::Card(CardId::new(
        ProviderId::new("org.example.app"),
        CardName::new("hosted"),
    ));
    let mut contents = HostedWindowContents::default();
    let listed = || [(window.clone(), None)];

    let _first = contents.show(listed(), |_, _| {});
    let shown = Rc::clone(&contents.contents[&window]);
    let _again = contents.show(listed(), |_, _| {});
    assert!(Rc::ptr_eq(&shown, &contents.contents[&window]));

    let _without = contents.show([], |_, _| {});
    let frame = StreamImage {
        stream: StreamId::default(),
        generation: 1,
        size: PixelSize::new(240, 120),
    };
    contents.show_frame(&window, Some(frame));
    assert_eq!(shown.frame.get(), None);
}

#[test]
fn cards_take_their_requested_size_and_home_and_pages_become_window_contents() {
    let provider = ProviderId::new("org.example.app");
    let card = CardId::new(provider.clone(), CardName::new("hosted"));
    let home = ShellWindow::Home(HostedApp::Projected(provider.clone()));
    let page = ShellWindow::Page {
        app: HostedApp::Projected(provider),
        page: PageNumber::new(3),
    };
    let requested = Size::new(Dp::new(240.0), Dp::new(120.0));
    let mut contents = HostedWindowContents::default();

    let shown = contents.show(
        [
            (ShellWindow::Card(card.clone()), Some(requested)),
            (home.clone(), None),
            (page.clone(), None),
        ],
        |_, _| {},
    );

    assert!(matches!(
        shown.cards.get(&card),
        Some(ShownContent::Fixed { requested: Some(size), .. }) if *size == requested
    ));
    assert!(shown.windows.get(&home).is_some());
    assert!(shown.windows.get(&page).is_some());
    let card_window = ShellWindow::Card(card);
    assert!(shown.windows.get(&card_window).is_none());
}
