// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;

use lavashell_core::prelude::{
    Align, ColorScheme, Density, Dp, Modifier, NumberError, Rect, Size, Ui, View, Viewport,
};
use librehup_screens_test_support::{Screen, SupportError, Wallpaper, encloses};
use librehup_screens_theme::{PartThemes, Spacing, VehicleTheme};
use librehup_shell_model::{CardError, CardId, CardName, ProviderId, Shell};

use crate::{
    CardContent, CardContents, CardFrame, CardFrames, CardPlace, FixedCardContent, FixedFrame,
    HomeRoom, PassengerSide, SMALLEST_CARD, ShownContent, compose_backdrop, compose_card_frames,
    frame_cards,
};

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Card(CardError),
    Density(NumberError),
    NotFixed(CardId),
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
            Self::NotFixed(card) => write!(formatter, "the frame of {card} is not fixed"),
        }
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Card(error) => Some(error),
            Self::Density(error) => Some(error),
            Self::NotFixed(_) => None,
        }
    }
}

type TestResult = Result<(), TestError>;

const HOME: Size = Size::new(Dp::new(914.0), Dp::new(468.0));
const SIDES: [Align; 2] = [Align::Start, Align::End];

fn room() -> HomeRoom {
    HomeRoom {
        size: HOME,
        density: Density::ONE,
    }
}

fn card(name: &str) -> CardId {
    CardId::new(ProviderId::new("org.example.app"), CardName::new(name))
}

fn shell(cards: &[CardId]) -> Result<Shell, TestError> {
    let mut shell = Shell::new();
    for (placement, card) in cards.iter().enumerate() {
        shell.register_card(card.clone(), placement, true)?;
    }
    Ok(shell)
}

fn framed(cards: &[CardId], contents: &CardContents) -> Result<CardFrames, TestError> {
    Ok(frame_cards(
        &shell(cards)?,
        contents,
        room(),
        &Spacing::default(),
    ))
}

fn fixed(frames: &CardFrames, card: &CardId) -> Result<FixedFrame, TestError> {
    let found = frames
        .fixed()
        .find_map(|(fixed, frame)| (fixed == card).then_some(*frame));
    found.ok_or_else(|| TestError::NotFixed(card.clone()))
}

struct SpacerContent {
    size: Size,
    tag: &'static str,
}

impl SpacerContent {
    fn compose_spacer(&self, ui: &mut Ui) {
        ui.spacer(
            self.size.width,
            self.size.height,
            Modifier::new().tag(self.tag),
        );
    }
}

impl CardContent for SpacerContent {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme) {
        self.compose_spacer(ui);
    }
}

impl FixedCardContent for SpacerContent {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, _: &FixedFrame) {
        self.compose_spacer(ui);
    }
}

fn spacer(width: f64, height: f64, tag: &'static str) -> Rc<SpacerContent> {
    Rc::new(SpacerContent {
        size: Size::new(Dp::new(width), Dp::new(height)),
        tag,
    })
}

fn spacer_content(width: f64, height: f64, tag: &'static str) -> ShownContent {
    ShownContent::AsLargeAsContent(spacer(width, height, tag))
}

fn fixed_content(requested: Option<Size>) -> ShownContent {
    ShownContent::Fixed {
        requested,
        content: spacer(1.0, 1.0, "fixed"),
    }
}

fn size(width: f64, height: f64) -> Size {
    Size::new(Dp::new(width), Dp::new(height))
}

fn show(frames: CardFrames, along_driver_side: Align) -> Result<Screen, TestError> {
    show_in(frames, CardPlace::WholeRoom, along_driver_side)
}

fn show_in(
    frames: CardFrames,
    place: CardPlace,
    along_driver_side: Align,
) -> Result<Screen, TestError> {
    let themes = PartThemes::new(&Wallpaper::default().palettes(), ColorScheme::Light);
    let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
        let whole = Modifier::new().fill_max_width().fill_max_height();
        lavashell_components::UiExt::stack(ui, whole, |ui| {
            compose_backdrop(ui, &themes.vehicle);
            compose_card_frames(ui, &themes, &frames, place, along_driver_side);
        });
    });
    let mut screen = Screen::new(view, Viewport::new(HOME, Density::ONE));
    screen.frame()?;
    Ok(screen)
}

fn bounds(screen: &Screen, card: &CardId) -> Result<Rect, TestError> {
    Ok(screen.bounds(&card.to_string())?)
}

#[test]
fn frames_follow_the_shown_cards_of_the_shell_in_its_order() -> TestResult {
    let [first, hidden, second] = [card("first"), card("hidden"), card("second")];
    let mut shell = Shell::new();
    shell.register_card(first.clone(), 0, true)?;
    shell.register_card(hidden, 1, false)?;
    shell.register_card(second.clone(), 2, true)?;
    let frames = frame_cards(
        &shell,
        &CardContents::default(),
        room(),
        &Spacing::default(),
    );

    let listed: Vec<&CardId> = frames.iter().map(|(card, _)| card).collect();
    assert_eq!(listed, [&first, &second]);
    let empty = |(_, frame): (&CardId, &CardFrame)| *frame == CardFrame::AsLargeAsContent(None);
    assert!(frames.iter().all(empty));
    Ok(())
}

#[test]
fn a_card_with_fixed_content_gets_a_fixed_frame_inside_the_home() -> TestResult {
    let huge = card("huge");
    let requested = Size::new(HOME.width * 3.0, HOME.height * 3.0);
    let contents = CardContents::from_iter([(huge.clone(), fixed_content(Some(requested)))]);
    let frames = framed(std::slice::from_ref(&huge), &contents)?;

    let size = fixed(&frames, &huge)?.size;
    assert!(
        size.width < HOME.width && size.height < HOME.height,
        "{size:?}"
    );
    Ok(())
}

#[test]
fn a_fixed_frame_covers_an_even_number_of_pixels_of_the_vehicle_screen() -> TestResult {
    let odd = card("odd");
    let density = Density::from_dpi(240.0)?;
    let contents =
        CardContents::from_iter([(odd.clone(), fixed_content(Some(size(301.0, 123.0))))]);
    let room = HomeRoom { density, ..room() };
    let frames = frame_cards(
        &shell(std::slice::from_ref(&odd))?,
        &contents,
        room,
        &Spacing::default(),
    );
    let frame = fixed(&frames, &odd)?;

    for (pixels, length) in [
        (frame.pixels.width, frame.size.width),
        (frame.pixels.height, frame.size.height),
    ] {
        assert_eq!(pixels % 2, 0, "{frame:?}");
        assert_eq!(density.to_px(length).get(), f64::from(pixels), "{frame:?}");
    }
    assert!(frame.size.width <= Dp::new(301.0) && frame.size.height <= Dp::new(123.0));
    Ok(())
}

#[test]
fn a_frame_without_content_little_content_or_a_request_is_the_smallest_card() -> TestResult {
    let cards = [
        card("empty"),
        card("little"),
        card("tiny"),
        card("unrequested"),
    ];
    let [_, little, tiny, unrequested] = cards.clone();
    let contents = CardContents::from_iter([
        (little, spacer_content(40.0, 24.0, "little")),
        (tiny, fixed_content(Some(size(1.0, 1.0)))),
        (unrequested, fixed_content(None)),
    ]);
    let screen = show(framed(&cards, &contents)?, Align::Start)?;

    for card in cards {
        assert_eq!(bounds(&screen, &card)?.size(), SMALLEST_CARD, "{card}");
    }
    Ok(())
}

#[test]
fn a_frame_is_as_large_as_its_content_and_a_fixed_frame_as_its_size() -> TestResult {
    let [content, hosted] = [card("content"), card("hosted")];
    let content_only =
        CardContents::from_iter([(content.clone(), spacer_content(300.0, 152.0, "content"))]);
    let screen = show(
        framed(std::slice::from_ref(&content), &content_only)?,
        Align::Start,
    )?;
    assert_eq!(bounds(&screen, &content)?.size(), size(300.0, 152.0));

    let hosted_only =
        CardContents::from_iter([(hosted.clone(), fixed_content(Some(size(320.0, 120.0))))]);
    let frames = framed(std::slice::from_ref(&hosted), &hosted_only)?;
    let fixed_size = fixed(&frames, &hosted)?.size;
    let screen = show(frames, Align::Start)?;
    assert_eq!(bounds(&screen, &hosted)?.size(), fixed_size);
    assert_eq!(fixed_size, size(320.0, 120.0));
    Ok(())
}

#[test]
fn frames_lie_in_one_column_from_the_top_of_the_home_along_the_driver_side() -> TestResult {
    let spacing = Spacing::default();
    let cards = [card("first"), card("second"), card("third")];
    let contents = CardContents::from_iter([
        (cards[1].clone(), fixed_content(Some(size(400.0, 100.0)))),
        (cards[2].clone(), spacer_content(280.0, 140.0, "third")),
    ]);
    for side in SIDES {
        let screen = show(framed(&cards, &contents)?, side)?;
        let drawn = (cards.iter())
            .map(|card| bounds(&screen, card))
            .collect::<Result<Vec<_>, _>>()?;

        assert_eq!(drawn[0].y, spacing.page, "{side:?}");
        for pair in drawn.windows(2) {
            assert_eq!(
                pair[1].y,
                pair[0].y + pair[0].height + spacing.gap,
                "{side:?}"
            );
        }
        for frame in &drawn {
            let beside = match side {
                Align::Start | Align::Center => frame.x,
                Align::End => HOME.width - frame.x - frame.width,
            };
            assert_eq!(beside, spacing.page, "{side:?} {frame:?}");
        }
    }
    Ok(())
}

#[test]
fn the_content_of_a_frame_lies_inside_it_in_the_middle_of_its_height() -> TestResult {
    let little = card("little");
    let contents =
        CardContents::from_iter([(little.clone(), spacer_content(40.0, 24.0, "little"))]);
    let screen = show(
        framed(std::slice::from_ref(&little), &contents)?,
        Align::Start,
    )?;

    let (frame, content) = (bounds(&screen, &little)?, screen.bounds(&"little")?);
    assert!(encloses(frame, content), "{content:?}");
    assert_eq!(content.center().y, frame.center().y);
    Ok(())
}

#[test]
fn frames_in_the_portrait_band_lie_in_one_row_from_the_driver_side() -> TestResult {
    let spacing = Spacing::default();
    let cards = [card("first"), card("second")];
    let screen = show_in(
        framed(&cards, &CardContents::default())?,
        CardPlace::PortraitBand,
        Align::Start,
    )?;
    let drawn = (cards.iter())
        .map(|card| bounds(&screen, card))
        .collect::<Result<Vec<_>, _>>()?;

    assert_eq!(drawn[0].x, spacing.page);
    assert_eq!(drawn[1].x, drawn[0].x + drawn[0].width + spacing.gap);
    assert_eq!(drawn[1].y, drawn[0].y);
    Ok(())
}

struct FillingFixedContent {
    tag: &'static str,
}

impl FixedCardContent for FillingFixedContent {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, _: &FixedFrame) {
        ui.spacer(
            Dp::ZERO,
            Dp::ZERO,
            Modifier::new()
                .fill_max_width()
                .fill_max_height()
                .tag(self.tag),
        );
    }
}

#[test]
fn vertical_cards_equalize_to_the_widest_card_for_both_driver_sides() -> TestResult {
    let [narrow, wide] = [card("narrow"), card("wide")];
    let contents = CardContents::from_iter([
        (narrow.clone(), spacer_content(300.0, 120.0, "narrow")),
        (wide.clone(), spacer_content(320.0, 140.0, "wide")),
    ]);
    let places = [
        CardPlace::WholeRoom,
        CardPlace::PassengerColumn(PassengerSide::Right),
    ];
    for place in places {
        for side in SIDES {
            let frames = framed(&[narrow.clone(), wide.clone()], &contents)?;
            let screen = show_in(frames, place, side)?;
            let narrow_bounds = bounds(&screen, &narrow)?;
            let wide_bounds = bounds(&screen, &wide)?;
            assert_eq!(narrow_bounds.width, Dp::new(320.0), "{place:?} {side:?}");
            assert_eq!(wide_bounds.width, Dp::new(320.0), "{place:?} {side:?}");
            assert_eq!(narrow_bounds.x, wide_bounds.x, "{place:?} {side:?}");
        }
    }
    Ok(())
}

#[test]
fn fixed_cards_keep_their_exact_bounds_while_widening_narrower_content_cards() -> TestResult {
    let [narrow_fixed, wide_content] = [card("narrow-fixed"), card("wide-content")];
    let contents = CardContents::from_iter([
        (
            narrow_fixed.clone(),
            ShownContent::Fixed {
                requested: Some(size(260.0, 120.0)),
                content: Rc::new(FillingFixedContent {
                    tag: "narrow-fixed-inner",
                }),
            },
        ),
        (wide_content.clone(), spacer_content(320.0, 140.0, "wide")),
    ]);
    let frames = framed(&[narrow_fixed.clone(), wide_content.clone()], &contents)?;
    let narrow_fixed_size = fixed(&frames, &narrow_fixed)?.size;
    let screen = show(frames, Align::Start)?;

    let hosted_outer = bounds(&screen, &narrow_fixed)?;
    let wide_outer = bounds(&screen, &wide_content)?;
    let hosted_inner = screen.bounds(&"narrow-fixed-inner")?;
    assert_eq!(hosted_outer.size(), narrow_fixed_size);
    assert_eq!(hosted_outer.width, Dp::new(260.0));
    assert_eq!(hosted_inner.size(), narrow_fixed_size);
    assert_eq!(wide_outer.width, Dp::new(320.0));

    let [wide_fixed, narrow_content] = [card("wide-fixed"), card("narrow-content")];
    let contents = CardContents::from_iter([
        (
            wide_fixed.clone(),
            ShownContent::Fixed {
                requested: Some(size(340.0, 120.0)),
                content: Rc::new(FillingFixedContent {
                    tag: "wide-fixed-inner",
                }),
            },
        ),
        (
            narrow_content.clone(),
            spacer_content(300.0, 140.0, "narrow"),
        ),
    ]);
    let frames = framed(&[wide_fixed.clone(), narrow_content.clone()], &contents)?;
    let wide_fixed_size = fixed(&frames, &wide_fixed)?.size;
    let screen = show(frames, Align::Start)?;

    assert_eq!(bounds(&screen, &wide_fixed)?.size(), wide_fixed_size);
    assert_eq!(bounds(&screen, &wide_fixed)?.width, Dp::new(340.0));
    assert_eq!(bounds(&screen, &narrow_content)?.width, Dp::new(340.0));
    Ok(())
}

#[test]
fn portrait_band_keeps_individual_card_widths() -> TestResult {
    let [narrow, wide] = [card("narrow"), card("wide")];
    let contents = CardContents::from_iter([
        (narrow.clone(), spacer_content(300.0, 120.0, "narrow")),
        (wide.clone(), spacer_content(320.0, 140.0, "wide")),
    ]);
    let frames = framed(&[narrow.clone(), wide.clone()], &contents)?;
    let screen = show_in(frames, CardPlace::PortraitBand, Align::Start)?;
    assert_eq!(bounds(&screen, &narrow)?.width, Dp::new(300.0));
    assert_eq!(bounds(&screen, &wide)?.width, Dp::new(320.0));
    Ok(())
}
