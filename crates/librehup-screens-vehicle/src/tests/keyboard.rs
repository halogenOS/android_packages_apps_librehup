// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::rc::Rc;

use icu_locale_core::langid;
use lavashell_components::UiExt;
use lavashell_core::accessibility::AccessibleValue;
use lavashell_core::prelude::{
    Axis, Dp, FieldPresses, FieldText, Key, Modifier, PlatformFacts, Point, Rect, Role, Shortcut,
    State, SurroundingText, TextAction, TextCommand, TextFieldOptions, TextHints, Ui,
};
use lavashell_core::ui::TouchId;
use lavashell_core::view::InputEvent;
use lavashell_keyboard::ShippedLayouts;
use librehup_hosted_windows::{FieldId, FieldRequest, ShownField};
use librehup_media_core::TransportAction;
use librehup_projection_api::ShellKey;
use librehup_screens_controls::whole;
use librehup_screens_launcher::Part as LauncherPart;
use librehup_screens_taskbar::{MediaApp, Part as TaskbarPart};
use librehup_screens_test_support::Screen as ShownScreen;
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{
    DisplayChoice, DisplaySettings, DriverSide, KeyboardChange, KeyboardLayout, KeyboardPosition,
    SettingsChange, TaskbarEdge,
};
use librehup_shell_model::HomeApps;
use librehup_templated_apps::{
    ItemList, Loadable, Screen as TemplatedScreen, ScreenId, SearchTemplate, SessionState,
    Template, TemplatedApp, TemplatedAppApiLevel, TemplatedAppCatalog, TemplatedAppId,
    TemplatedAppKind,
};
use librehup_vehicle_apps::{AppPage, CardSwitch, PageArea, VehicleApp};

use super::hosted_activities::{
    gallery, gallery_page, vehicle_listing_gallery, vehicle_listing_gallery_with,
};
use super::navigation::show_music;
use super::{Listed, MOTION, TestError, TestResult, Vehicle, Video, WIDE, nothing_on_home};
use crate::VehiclePart;

const NOTES: &str = "Notes";
const FIELD: &str = "notes-field";
const PAGE: &str = "notes-page";
const CONTENT_PAGE: &str = "content-padded-page";
const PAGE_MARGIN: Dp = Dp::new(12.0);

#[derive(Clone)]
struct Notes {
    text: State<String>,
    entered: State<u32>,
    action: Option<TextAction>,
}

impl Notes {
    fn new(action: Option<TextAction>) -> Self {
        Self {
            text: State::new(String::new()),
            entered: State::new(0),
            action,
        }
    }
}

impl AppPage for Notes {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, area: &PageArea, _: Option<&CardSwitch>) {
        let (text, entered) = (self.text.clone(), self.entered.clone());
        let options = TextFieldOptions {
            hints: TextHints {
                action: self.action,
                ..TextHints::default()
            },
            ..TextFieldOptions::default()
        };
        let field = Modifier::new()
            .tag(FIELD)
            .fill_max_width()
            .height(Dp::new(56.0))
            .on_key(move |shortcut| {
                if shortcut == Shortcut::key(Key::Enter) {
                    entered.update(|count| *count += 1);
                }
                false
            });
        ui.layout(Axis::Vertical, whole().tag(PAGE), |ui| {
            ui.space(Modifier::new());
            ui.text_field(self.text.get(), options, field, move |typed| {
                text.set(typed);
            });
            ui.spacer(Dp::ZERO, area.covered.bottom, Modifier::new());
        });
    }
}

#[derive(Clone)]
struct ContentPaddedNotes {
    text: State<String>,
    compositions: Rc<Cell<usize>>,
}

impl ContentPaddedNotes {
    fn new() -> Self {
        Self {
            text: State::new(String::new()),
            compositions: Rc::new(Cell::new(0)),
        }
    }

    fn compositions(&self) -> usize {
        self.compositions.get()
    }
}

impl AppPage for ContentPaddedNotes {
    fn compose(&self, ui: &mut Ui, _: &VehicleTheme, area: &PageArea, _: Option<&CardSwitch>) {
        self.compositions.set(self.compositions.get() + 1);
        let text = self.text.clone();
        let field = Modifier::new()
            .tag(FIELD)
            .fill_max_width()
            .height(Dp::new(56.0));
        ui.layout(
            Axis::Vertical,
            whole().insets(area.content).tag(CONTENT_PAGE),
            |ui| {
                ui.space(Modifier::new());
                ui.text_field(
                    self.text.get(),
                    TextFieldOptions::default(),
                    field,
                    move |typed| {
                        text.set(typed);
                    },
                );
            },
        );
    }
}

fn content_padded_app(notes: &ContentPaddedNotes) -> Result<VehicleApp, TestError> {
    Ok(VehicleApp {
        name: NOTES,
        icon: lavashell_lucide::NOTEBOOK.icon()?,
        page: Box::new(notes.clone()),
        card: None,
        home: None,
    })
}

fn notes_app(notes: &Notes) -> Result<VehicleApp, TestError> {
    Ok(VehicleApp {
        name: NOTES,
        icon: lavashell_lucide::NOTEBOOK.icon()?,
        page: Box::new(notes.clone()),
        card: None,
        home: None,
    })
}

pub(super) fn bottom_bar() -> DisplaySettings {
    DisplaySettings::default().with(DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom))
}

pub(super) fn side_bar(driver_side: DriverSide) -> DisplaySettings {
    DisplaySettings::default()
        .with(DisplayChoice::TaskbarEdge(TaskbarEdge::Side))
        .with(DisplayChoice::DriverSide(driver_side))
}

fn vehicle_with_app(
    app: VehicleApp,
    video: Video,
    display: DisplaySettings,
    facts: PlatformFacts,
) -> Result<Vehicle, TestError> {
    let listed = Listed {
        apps: vec![app],
        activities: Vec::new(),
        cards_on_home: nothing_on_home(),
        home_apps: HomeApps::new(),
    };
    let mut vehicle = Vehicle::listing_on(video, display, listed, facts)?;
    vehicle.open_launcher()?;
    vehicle.tap(&vehicle.app_tag(NOTES)?)?;
    vehicle.settle()?;
    Ok(vehicle)
}

fn vehicle_with_notes(
    notes: &Notes,
    video: Video,
    display: DisplaySettings,
    facts: PlatformFacts,
) -> Result<Vehicle, TestError> {
    vehicle_with_app(notes_app(notes)?, video, display, facts)
}

fn english_and_german() -> PlatformFacts {
    PlatformFacts {
        locales: vec![langid!("en"), langid!("de")],
        ..lavashell_test_fixtures::facts()
    }
}

impl Vehicle {
    pub(super) fn key(&self, name: &str) -> Result<Rect, TestError> {
        (self.shown.view().accessibility().nodes.values())
            .find(|node| node.role == Role::Button && node.name.as_deref() == Some(name))
            .map(|node| node.bounds)
            .ok_or_else(|| TestError::NoKey(name.to_owned()))
    }

    fn shown_layout(&self) -> Option<&'static str> {
        let space = (self.shown.view().accessibility().nodes.values())
            .find(|node| node.role == Role::Button && node.name.as_deref() == Some("Space"))?;
        [ShippedLayouts::EN_QWERTY, ShippedLayouts::DE_QWERTZ]
            .into_iter()
            .map(|layout| layout.name)
            .find(|name| space.value == Some(AccessibleValue::Text((*name).to_owned())))
    }

    pub(super) fn keyboard_shown(&self) -> bool {
        self.panel().is_some()
    }

    pub(super) fn panel(&self) -> Option<Rect> {
        (self.shown.view().accessibility().nodes.values())
            .find(|node| node.role == Role::Group && node.name.as_deref() == Some("Keyboard"))
            .map(|node| node.bounds)
    }

    pub(super) fn press_keys(&mut self, names: &[&str]) -> TestResult {
        for name in names {
            let key = self.key(name)?.center();
            self.shown.tap_at(key);
            self.settle()?;
        }
        Ok(())
    }

    fn pinch(&mut self, panel: Rect, scale: f64) -> TestResult {
        let (middle, reach) = (panel.center(), Dp::new(40.0));
        let finger = |point, x| {
            let at = Point::new(x, middle.y);
            lavashell_test_fixtures::finger_at_millis(TouchId { seat: 0, point }, at, 0)
        };
        let (first, second) = (middle.x - reach, middle.x + reach);
        let moved = first + reach * 2.0 * scale;
        self.shown.input(InputEvent::TouchDown(finger(1, first)));
        self.shown.input(InputEvent::TouchDown(finger(2, second)));
        self.shown.input(InputEvent::TouchMove(finger(2, moved)));
        self.shown.input(InputEvent::TouchUp(finger(2, moved)));
        self.shown.input(InputEvent::TouchUp(finger(1, first)));
        self.settle()
    }

    fn focus_field(&mut self) -> TestResult {
        self.tap(&FIELD)?;
        self.settle()
    }

    fn show_field(&mut self, field: Option<ShownField>) -> TestResult {
        self.screen.set_text_field(gallery_page(), field);
        self.settle()
    }

    fn sent_requests(&self) -> Vec<(FieldId, FieldRequest)> {
        (self.field_requests.take().into_iter())
            .map(|(window, field, request)| {
                assert_eq!(
                    window,
                    gallery_page(),
                    "a request reaches the field of its window"
                );
                (field, request)
            })
            .collect()
    }
}

fn search_field(id: i64) -> ShownField {
    ShownField {
        id: FieldId::new(id),
        presses: FieldPresses::default(),
        hints: TextHints {
            action: Some(TextAction::Search),
            ..TextHints::default()
        },
        multiline: false,
        text: FieldText::Surrounding(SurroundingText::at_end("")),
    }
}

fn edit(id: i64, command: TextCommand) -> (FieldId, FieldRequest) {
    (FieldId::new(id), FieldRequest::Edit(command))
}

fn commit(id: i64, text: &str) -> (FieldId, FieldRequest) {
    edit(id, TextCommand::Commit(text.to_owned()))
}

fn vehicle_typing_into_gallery(id: i64) -> Result<Vehicle, TestError> {
    let mut vehicle = vehicle_listing_gallery()?;
    vehicle.launch(&gallery())?;
    vehicle.settle()?;
    vehicle.show_field(Some(search_field(id)))?;
    Ok(vehicle)
}

#[test]
fn a_focused_field_of_an_app_page_opens_the_keyboard_which_types_letters_shift_space_and_backspace()
-> TestResult {
    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    assert!(!vehicle.keyboard_shown());

    vehicle.focus_field()?;
    assert!(vehicle.keyboard_shown());
    vehicle.press_keys(&["h", "i", "Space", "Shift", "T", "o", "Delete"])?;

    assert_eq!(notes.text.get(), "hi T");
    Ok(())
}

#[test]
fn enter_reaches_a_field_without_an_action_and_the_action_of_a_field_ends_its_typing() -> TestResult
{
    let plain = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&plain, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    vehicle.focus_field()?;
    vehicle.press_keys(&["Enter"])?;
    assert_eq!(plain.entered.get(), 1);
    assert!(vehicle.keyboard_shown());

    let done = Notes::new(Some(TextAction::Done));
    let mut vehicle =
        vehicle_with_notes(&done, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    vehicle.focus_field()?;
    vehicle.press_keys(&["a", "Done"])?;
    assert_eq!(done.text.get(), "a");
    assert!(!vehicle.keyboard_shown(), "the field gave up its focus");
    Ok(())
}

#[test]
fn the_hide_key_and_back_hide_the_keyboard_and_leave_the_page_open() -> TestResult {
    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    vehicle.focus_field()?;
    vehicle.press_keys(&["Hide keyboard"])?;
    assert!(!vehicle.keyboard_shown());
    assert!(vehicle.composes(&FIELD));

    vehicle.focus_field()?;
    assert!(
        vehicle.keyboard_shown(),
        "a press on the field shows the keyboard again"
    );
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.keyboard_shown());
    assert!(vehicle.composes(&FIELD), "back hid only the keyboard");

    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(
        !vehicle.composes(&FIELD),
        "back without a keyboard leaves the page"
    );
    Ok(())
}

#[test]
fn the_globe_key_switches_between_the_chosen_layouts_of_the_device_languages() -> TestResult {
    let notes = Notes::new(None);
    let mut vehicle = vehicle_with_notes(&notes, WIDE, bottom_bar(), english_and_german())?;
    let german = KeyboardLayout::new("de-qwertz");
    vehicle.change_settings(SettingsChange::Keyboard(KeyboardChange::AddLayout(german)))?;
    vehicle.focus_field()?;
    assert_eq!(vehicle.shown_layout(), Some(ShippedLayouts::EN_QWERTY.name));
    let y = vehicle.key("y")?;

    vehicle.press_keys(&["Switch layout"])?;
    assert_eq!(vehicle.shown_layout(), Some(ShippedLayouts::DE_QWERTZ.name));
    assert_eq!(vehicle.key("z")?, y, "QWERTZ swaps y and z");
    vehicle.press_keys(&["z"])?;
    assert_eq!(notes.text.get(), "z");
    Ok(())
}

#[test]
fn a_chosen_layout_outside_the_languages_of_the_device_is_not_offered() -> TestResult {
    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    let french = KeyboardLayout::new("fr-azerty");
    vehicle.change_settings(SettingsChange::Keyboard(KeyboardChange::AddLayout(french)))?;
    vehicle.focus_field()?;

    assert_eq!(vehicle.shown_layout(), Some(ShippedLayouts::EN_QWERTY.name));
    assert!(
        vehicle.key("Switch layout").is_err(),
        "the device speaks English only"
    );
    Ok(())
}

#[test]
fn the_page_ends_where_the_keyboard_starts_and_fills_its_room_again_once_the_keyboard_hides()
-> TestResult {
    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    let (resting, taskbar, island) = (
        vehicle.bounds(&PAGE)?,
        vehicle.bounds(&VehiclePart::Taskbar.tag())?,
        vehicle.bounds(&TaskbarPart::Island.tag())?,
    );
    let content = WIDE.content()?;
    assert_eq!(
        resting.y + resting.height,
        content.y + content.height,
        "{resting:?}"
    );
    assert_eq!(
        vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height,
        taskbar.y
    );

    vehicle.focus_field()?;
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    assert_eq!(panel.y + panel.height, content.y + content.height);
    let lifted = vehicle.bounds(&PAGE)?;
    assert_eq!(lifted.y, resting.y);
    assert!(lifted.height < resting.height, "{lifted:?}");
    let field = vehicle.bounds(&FIELD)?;
    assert_eq!(
        field.y + field.height,
        panel.y,
        "the field at the bottom stays in view"
    );

    vehicle.press_keys(&["Hide keyboard"])?;
    assert_eq!(vehicle.bounds(&TaskbarPart::Island.tag())?, island);
    assert_eq!(vehicle.bounds(&PAGE)?, resting);
    assert_eq!(
        vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height,
        taskbar.y
    );
    Ok(())
}

#[test]
fn the_keyboard_docks_on_the_side_of_the_driver_when_chosen_and_spans_the_content_otherwise()
-> TestResult {
    let position = |position| SettingsChange::Keyboard(KeyboardChange::Position(position));
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let display = bottom_bar().with(DisplayChoice::DriverSide(driver_side));
        let notes = Notes::new(None);
        let mut vehicle =
            vehicle_with_notes(&notes, WIDE, display, lavashell_test_fixtures::facts())?;
        vehicle.change_settings(position(KeyboardPosition::DriverSide))?;
        vehicle.focus_field()?;
        assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
        let content = WIDE.content()?;
        let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
        let left_gap = panel.x - content.x;
        let right_gap = content.x + content.width - (panel.x + panel.width);
        let (driver_gap, passenger_gap) = match driver_side {
            DriverSide::Left => (left_gap, right_gap),
            DriverSide::Right => (right_gap, left_gap),
            DriverSide::Automatic => unreachable!("only a fixed side is tested"),
        };
        assert!(
            driver_gap < passenger_gap,
            "{driver_side:?}: {panel:?} in {content:?}"
        );
        assert_eq!(
            (content.y + content.height) - (panel.y + panel.height),
            PAGE_MARGIN,
            "a docked panel floats above the bottom edge of the content"
        );

        vehicle.change_settings(position(KeyboardPosition::FullWidth))?;
        assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
        let across = vehicle.panel().ok_or(TestError::NoKeyboard)?;
        assert_eq!((across.x, across.width), (content.x, content.width));
        assert_eq!(
            across.y + across.height,
            content.y + content.height,
            "the full-width panel sits flush at the bottom of the content"
        );
    }
    Ok(())
}

#[test]
fn a_pinch_on_the_panel_keeps_the_docked_position_in_the_settings_and_a_spread_undocks_it()
-> TestResult {
    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    vehicle.focus_field()?;
    let across = vehicle.panel().ok_or(TestError::NoKeyboard)?;

    vehicle.pinch(across, 0.5)?;

    let position = || vehicle.settings.current().keyboard().keyboard_position();
    assert_eq!(position(), KeyboardPosition::DriverSide);
    let docked = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    assert!(docked.width < across.width, "{docked:?} in {across:?}");

    vehicle.pinch(docked, 2.0)?;

    let position = || vehicle.settings.current().keyboard().keyboard_position();
    assert_eq!(position(), KeyboardPosition::FullWidth);
    assert_eq!(vehicle.panel(), Some(across));
    assert!(vehicle.refused.borrow().is_empty());
    Ok(())
}

#[test]
fn a_shown_field_of_a_hosted_window_opens_the_keyboard_which_sends_its_edits_to_that_field()
-> TestResult {
    let mut vehicle = vehicle_typing_into_gallery(7)?;
    assert!(vehicle.keyboard_shown());

    vehicle.press_keys(&["m", "Delete", "Symbols", "1", "Letters", "Space", "Search"])?;

    assert_eq!(
        vehicle.sent_requests(),
        [
            commit(7, "m"),
            edit(7, TextCommand::DeleteBackward),
            commit(7, "1"),
            commit(7, " "),
            edit(7, TextCommand::Action(TextAction::Search)),
        ]
    );
    Ok(())
}

#[test]
fn a_hosted_field_without_an_action_gets_enter_and_a_new_field_gets_the_edits_after_it()
-> TestResult {
    let mut vehicle = vehicle_typing_into_gallery(7)?;
    let plain = ShownField {
        hints: TextHints::default(),
        ..search_field(8)
    };
    vehicle.show_field(Some(plain))?;

    vehicle.press_keys(&["Enter", "a"])?;

    assert_eq!(
        vehicle.sent_requests(),
        [edit(8, TextCommand::Key(Key::Enter)), commit(8, "a")]
    );
    Ok(())
}

#[test]
fn the_keyboard_closes_when_the_host_hides_its_field_or_its_window_is_covered_or_ends() -> TestResult
{
    let mut vehicle = vehicle_typing_into_gallery(7)?;
    vehicle.show_field(None)?;
    assert!(!vehicle.keyboard_shown(), "the host hid its field");

    vehicle.show_field(Some(search_field(8)))?;
    assert!(vehicle.keyboard_shown());
    vehicle.change_settings(SettingsChange::Display(
        DisplayChoice::TaskbarEdge(TaskbarEdge::Side).into(),
    ))?;
    assert!(
        vehicle.keyboard_shown(),
        "switching to a side taskbar keeps the keyboard open"
    );
    vehicle.tap(&TaskbarPart::Launcher.tag())?;
    vehicle.settle()?;
    assert!(!vehicle.keyboard_shown(), "home covers the window");
    vehicle.launch(&gallery())?;
    vehicle.settle()?;
    assert!(
        vehicle.keyboard_shown(),
        "the field shows again with its window"
    );

    vehicle.change_settings(SettingsChange::Display(
        DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom).into(),
    ))?;
    assert!(vehicle.keyboard_shown());
    let cover_app = TemplatedAppId::new("org.example.cover", "org.example.cover.CarService");
    let cover_screen = TemplatedScreen {
        id: ScreenId::new("cover"),
        step: 1,
        stack_depth: 1,
        template: Template::Search(SearchTemplate {
            header_action: None,
            initial_text: String::new(),
            hint: None,
            results: Loadable::Loaded(ItemList::of(Vec::new())),
            action_strip: None,
            shows_keyboard_first: false,
        }),
    };
    let mut catalog = TemplatedAppCatalog::new();
    catalog.add(TemplatedApp {
        session: SessionState::Hosted {
            api_level: TemplatedAppApiLevel::new(7),
        },
        screen: Some(cover_screen),
        ..TemplatedApp::binding(
            cover_app.clone(),
            "Cover",
            vec![TemplatedAppKind::Navigation],
        )
    });
    vehicle.screen.set_templated_apps(catalog);
    vehicle.screen.open_templated_app(cover_app);
    vehicle.settle()?;
    assert!(
        !vehicle.keyboard_shown(),
        "another app covers the hosted window on bottom bar"
    );
    assert!(vehicle.composes(&TaskbarPart::Island.tag()));
    vehicle.launch(&gallery())?;
    vehicle.settle()?;
    assert!(vehicle.keyboard_shown());

    vehicle.screen.end_activity(gallery())?;
    vehicle.settle()?;
    assert!(
        !vehicle.keyboard_shown(),
        "the window of the field has ended"
    );
    assert_eq!(vehicle.sent_requests(), []);
    Ok(())
}

#[test]
fn hiding_the_keyboard_by_its_key_or_by_back_asks_the_host_once_to_hide_its_field() -> TestResult {
    let mut vehicle = vehicle_typing_into_gallery(7)?;
    vehicle.press_keys(&["Hide keyboard"])?;
    assert!(!vehicle.keyboard_shown());
    assert_eq!(
        vehicle.sent_requests(),
        [(FieldId::new(7), FieldRequest::Hide)]
    );
    vehicle.settle()?;
    assert_eq!(vehicle.sent_requests(), [], "the request is sent once");

    vehicle.show_field(Some(search_field(8)))?;
    vehicle.screen.press_key(ShellKey::Back);
    vehicle.settle()?;
    assert!(!vehicle.keyboard_shown());
    assert_eq!(
        vehicle.sent_requests(),
        [(FieldId::new(8), FieldRequest::Hide)]
    );
    assert_eq!(vehicle.backs.take(), [], "back hid only the keyboard");
    Ok(())
}

#[test]
fn a_shown_keyboard_replaces_the_bottom_taskbar_inset_of_hosted_windows_until_it_hides()
-> TestResult {
    let mut vehicle = vehicle_listing_gallery()?;
    vehicle.launch(&gallery())?;
    vehicle.settle()?;
    let bottom = |vehicle: &mut Vehicle| -> Result<u32, TestError> {
        let frames = vehicle.hosted_frames()?;
        let [frame] = frames.as_slice() else {
            panic!("one window is hosted: {frames:?}");
        };
        Ok(frame.insets.visible.bottom)
    };
    let stable = |vehicle: &mut Vehicle| -> Result<_, TestError> {
        Ok(vehicle
            .hosted_frames()?
            .first()
            .map(|frame| frame.insets.stable))
    };
    let (taskbar, stable_room) = (bottom(&mut vehicle)?, stable(&mut vehicle)?);

    vehicle.show_field(Some(search_field(7)))?;
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    let density = WIDE.projection()?.density();
    let panel_pixels = density.to_px(panel.height).get().round();
    let shown = f64::from(bottom(&mut vehicle)?);
    assert!(
        (shown - panel_pixels).abs() <= 1.0,
        "{shown} covers only the panel, {panel_pixels}"
    );
    assert_eq!(
        stable(&mut vehicle)?,
        stable_room,
        "the room a window keeps stays"
    );

    vehicle.press_keys(&["Hide keyboard"])?;
    assert!(vehicle.composes(&TaskbarPart::Island.tag()));
    assert_eq!(bottom(&mut vehicle)?, taskbar);
    Ok(())
}

#[test]
fn every_screen_fits_the_keyboard_into_its_content() -> TestResult {
    for video in super::SCREENS {
        let notes = Notes::new(None);
        let mut vehicle = vehicle_with_notes(
            &notes,
            video,
            bottom_bar(),
            lavashell_test_fixtures::facts(),
        )?;
        vehicle.focus_field()?;
        let content = video.content()?;
        let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
        assert!(
            super::contains(content, panel),
            "{video:?}: {panel:?} in {content:?}"
        );
        assert!(panel.height <= content.height / 2.0, "{video:?}: {panel:?}");
    }
    Ok(())
}

#[test]
fn a_new_press_on_a_hosted_field_opens_the_keyboard_that_the_driver_hid() -> TestResult {
    let mut vehicle = vehicle_typing_into_gallery(7)?;
    vehicle.press_keys(&["Hide keyboard"])?;
    assert!(!vehicle.keyboard_shown());
    assert_eq!(
        vehicle.sent_requests(),
        [(FieldId::new(7), FieldRequest::Hide)]
    );

    vehicle.show_field(Some(search_field(7)))?;
    assert!(
        !vehicle.keyboard_shown(),
        "the same press keeps the keyboard hidden"
    );
    vehicle.show_field(Some(ShownField {
        presses: FieldPresses(1),
        ..search_field(7)
    }))?;

    assert!(vehicle.keyboard_shown());
    Ok(())
}

#[test]
fn the_bottom_taskbar_is_hidden_and_not_hittable_while_the_keyboard_is_open_and_restores_on_dismiss()
-> TestResult {
    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    show_music(&mut vehicle, MediaApp::OpensFullScreen)?;
    let island_bounds = vehicle.bounds(&TaskbarPart::Island.tag())?;
    let launcher_spot = vehicle.bounds(&TaskbarPart::Launcher.tag())?.center();
    let back_spot = vehicle.bounds(&TaskbarPart::Back.tag())?.center();
    let play_pause_spot = vehicle.bounds(&TaskbarPart::PlayPause.tag())?.center();

    vehicle.focus_field()?;
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    assert!(!vehicle.composes(&TaskbarPart::Launcher.tag()));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));
    assert!(!vehicle.composes(&TaskbarPart::PlayPause.tag()));

    vehicle.change_settings(SettingsChange::Keyboard(KeyboardChange::Position(
        KeyboardPosition::DriverSide,
    )))?;
    let docked = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    assert!(!docked.contains(play_pause_spot));
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    vehicle.shown.tap_at(play_pause_spot);
    vehicle.settle()?;
    assert_eq!(vehicle.transports.take(), []);
    assert_eq!(vehicle.now_playing_opened.get(), 0);
    assert_eq!(notes.text.get(), "");
    assert!(vehicle.composes(&FIELD));

    vehicle.change_settings(SettingsChange::Keyboard(KeyboardChange::Position(
        KeyboardPosition::FullWidth,
    )))?;
    vehicle.focus_field()?;
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    vehicle.shown.tap_at(back_spot);
    vehicle.settle()?;
    assert!(vehicle.composes(&FIELD));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert_eq!(vehicle.backs.take(), []);
    assert_eq!(notes.text.get(), "");

    vehicle.focus_field()?;
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    vehicle.shown.tap_at(launcher_spot);
    vehicle.settle()?;
    assert!(vehicle.composes(&FIELD));
    assert!(!vehicle.composes(&LauncherPart::Card.tag()));
    assert_eq!(vehicle.backs.take(), []);
    assert_eq!(notes.text.get(), "");

    vehicle.focus_field()?;
    assert!(vehicle.keyboard_shown());
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    vehicle.press_keys(&["Hide keyboard"])?;
    assert!(!vehicle.keyboard_shown());
    assert_eq!(vehicle.bounds(&TaskbarPart::Island.tag())?, island_bounds);
    assert!(vehicle.composes(&TaskbarPart::Launcher.tag()));
    assert!(vehicle.composes(&TaskbarPart::Back.tag()));
    assert!(vehicle.composes(&TaskbarPart::PlayPause.tag()));

    vehicle.tap(&TaskbarPart::Back.tag())?;
    assert!(!vehicle.composes(&FIELD));
    Ok(())
}

#[test]
fn a_side_taskbar_stays_visible_and_respected_when_the_keyboard_is_open() -> TestResult {
    let content = WIDE.content()?;
    let density = WIDE.projection()?.density();
    for driver_side in [DriverSide::Left, DriverSide::Right] {
        let display = side_bar(driver_side);
        let notes = Notes::new(None);
        let mut vehicle = vehicle_with_notes(
            &notes,
            WIDE,
            display.clone(),
            lavashell_test_fixtures::facts(),
        )?;
        let taskbar = vehicle.bounds(&VehiclePart::Taskbar.tag())?;

        vehicle.focus_field()?;
        assert_eq!(vehicle.bounds(&VehiclePart::Taskbar.tag())?, taskbar);
        let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
        assert_eq!(panel.intersection(taskbar), None, "{driver_side:?}");
        assert_eq!(panel.y + panel.height, content.y + content.height);
        match driver_side {
            DriverSide::Left => {
                assert_eq!(panel.x, taskbar.x + taskbar.width);
                assert_eq!(panel.x + panel.width, content.x + content.width);
            }
            DriverSide::Right => {
                assert_eq!(panel.x, content.x);
                assert_eq!(panel.x + panel.width, taskbar.x);
            }
            DriverSide::Automatic => unreachable!("only a fixed side is tested"),
        }
        let field = vehicle.bounds(&FIELD)?;
        assert_eq!(field.y + field.height, panel.y);

        let mut hosted = vehicle_listing_gallery_with(display)?;
        hosted.launch(&gallery())?;
        hosted.settle()?;
        let initial_insets = hosted
            .hosted_frames()?
            .first()
            .ok_or(TestError::NotListed(gallery_page().to_string()))?
            .insets
            .clone();
        assert_eq!(initial_insets.visible.bottom, 0);

        hosted.show_field(Some(search_field(9)))?;
        assert_eq!(hosted.bounds(&VehiclePart::Taskbar.tag())?, taskbar);
        let hosted_panel = hosted.panel().ok_or(TestError::NoKeyboard)?;
        let panel_pixels = density.to_px(hosted_panel.height).get().round();
        let open_insets = hosted
            .hosted_frames()?
            .first()
            .ok_or(TestError::NotListed(gallery_page().to_string()))?
            .insets
            .clone();
        assert_eq!(open_insets.visible.left, initial_insets.visible.left);
        assert_eq!(open_insets.visible.right, initial_insets.visible.right);
        assert!(
            (f64::from(open_insets.visible.bottom) - panel_pixels).abs() <= 1.0,
            "{driver_side:?}: {:?} vs {panel_pixels}",
            open_insets.visible
        );
        assert_eq!(open_insets.stable, initial_insets.stable);

        hosted.press_keys(&["Hide keyboard"])?;
        let restored = hosted
            .hosted_frames()?
            .first()
            .ok_or(TestError::NotListed(gallery_page().to_string()))?
            .insets
            .clone();
        assert_eq!(restored, initial_insets);
    }
    Ok(())
}

#[test]
fn a_docked_keyboard_on_bottom_bar_lifts_pages_and_hosted_window_insets_by_panel_and_margin()
-> TestResult {
    let position = SettingsChange::Keyboard(KeyboardChange::Position(KeyboardPosition::DriverSide));
    let content = WIDE.content()?;
    let density = WIDE.projection()?.density();

    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    vehicle.change_settings(position.clone())?;
    vehicle.focus_field()?;
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    let panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    assert_eq!(
        panel.y + panel.height + PAGE_MARGIN,
        content.y + content.height
    );
    let field = vehicle.bounds(&FIELD)?;
    assert_eq!(
        field.y + field.height,
        panel.y,
        "included page clears both the docked panel and its bottom margin"
    );

    let mut hosted = vehicle_listing_gallery()?;
    hosted.change_settings(position)?;
    hosted.launch(&gallery())?;
    hosted.settle()?;
    let resting_insets = hosted
        .hosted_frames()?
        .first()
        .ok_or(TestError::NotListed(gallery_page().to_string()))?
        .insets
        .clone();

    hosted.show_field(Some(search_field(11)))?;
    assert!(!hosted.composes(&TaskbarPart::Island.tag()));
    let hosted_panel = hosted.panel().ok_or(TestError::NoKeyboard)?;
    let expected_pixels = density
        .to_px(hosted_panel.height + PAGE_MARGIN)
        .get()
        .round();
    let open_insets = hosted
        .hosted_frames()?
        .first()
        .ok_or(TestError::NotListed(gallery_page().to_string()))?
        .insets
        .clone();
    assert!(
        (f64::from(open_insets.visible.bottom) - expected_pixels).abs() <= 1.0,
        "docked bottom inset {:?} vs {expected_pixels}",
        open_insets.visible
    );
    assert_eq!(open_insets.stable, resting_insets.stable);
    Ok(())
}

#[test]
fn taps_over_taskbar_spots_during_keyboard_closing_transition_do_not_trigger_taskbar_actions()
-> TestResult {
    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    show_music(&mut vehicle, MediaApp::OpensFullScreen)?;
    let island = vehicle.bounds(&TaskbarPart::Island.tag())?;
    let back_spot = vehicle.bounds(&TaskbarPart::Back.tag())?.center();
    let play_pause_spot = vehicle.bounds(&TaskbarPart::PlayPause.tag())?.center();

    vehicle.focus_field()?;
    let hide = vehicle.key("Hide keyboard")?.center();
    vehicle.shown.tap_at(hide);
    vehicle.shown.frame()?;
    assert!(vehicle.keyboard_shown());
    assert!(!vehicle.composes(&TaskbarPart::Island.tag()));
    assert!(!vehicle.composes(&TaskbarPart::Back.tag()));
    assert!(!vehicle.composes(&TaskbarPart::PlayPause.tag()));

    vehicle.shown.tap_at(back_spot);
    vehicle.shown.tap_at(play_pause_spot);

    let mut saw_returning = false;
    for _ in 0..ShownScreen::frames_in(MOTION) {
        vehicle.shown.frame()?;
        if vehicle.composes(&TaskbarPart::Island.tag()) {
            saw_returning = true;
            break;
        }
    }
    assert!(
        saw_returning,
        "closing keyboard must hand the shared glass back to the taskbar island"
    );
    assert!(
        !vehicle.keyboard_shown(),
        "keyboard must be in its hidden stage when the island reclaims the glass"
    );
    vehicle.shown.tap_at(back_spot);
    vehicle.shown.tap_at(play_pause_spot);
    vehicle.settle()?;

    assert!(
        vehicle.composes(&FIELD),
        "back must not fire during closing or returning"
    );
    assert_eq!(vehicle.backs.take(), []);
    assert_eq!(vehicle.transports.take(), []);
    assert_eq!(vehicle.now_playing_opened.get(), 0);
    assert_eq!(vehicle.bounds(&TaskbarPart::Island.tag())?, island);

    vehicle.shown.tap_at(play_pause_spot);
    vehicle.settle()?;
    assert_eq!(vehicle.transports.take(), [TransportAction::Pause]);
    Ok(())
}

#[test]
fn opening_and_closing_the_keyboard_on_bottom_bar_never_double_counts_or_dips_bottom_clearance()
-> TestResult {
    let notes = Notes::new(None);
    let mut vehicle =
        vehicle_with_notes(&notes, WIDE, bottom_bar(), lavashell_test_fixtures::facts())?;
    let content = WIDE.content()?;
    let content_bottom = content.y + content.height;
    let taskbar = vehicle.bounds(&VehiclePart::Taskbar.tag())?;
    let resting_island = vehicle.bounds(&TaskbarPart::Island.tag())?;
    let resting_bottom = vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height;
    assert_eq!(resting_bottom, taskbar.y);

    let check_frames = |vehicle: &mut Vehicle, phase: &str| -> TestResult {
        let mut saw_returning_island = false;
        for _ in 0..ShownScreen::frames_in(MOTION) {
            vehicle.shown.frame()?;
            let has_panel = vehicle.panel().is_some();
            let island = vehicle.shown.view().bounds_of(&TaskbarPart::Island.tag());
            assert!(
                !(has_panel && island.is_some()),
                "{phase}: taskbar island and keyboard panel must never coexist on the same frame"
            );
            assert!(
                has_panel || island.is_some(),
                "{phase}: either the keyboard panel or the taskbar island must hold the glass"
            );
            if phase == "closing"
                && let Some(island_rect) = island
            {
                saw_returning_island = true;
                assert!(
                    island_rect.y <= resting_island.y + Dp::new(0.01),
                    "{phase}: returning island {island_rect:?} slid in from below resting {resting_island:?}"
                );
            }
            let field = vehicle.bounds(&FIELD)?;
            let field_bottom = field.y + field.height;
            let keyboard_height = vehicle
                .shown
                .view()
                .bounds_of(&VehiclePart::Keyboard.tag())
                .map_or(Dp::ZERO, |rect| rect.height);
            let expected = (content_bottom - keyboard_height).min(taskbar.y);
            assert!(
                (field_bottom - expected).get().abs() <= 0.01,
                "{phase}: field bottom {field_bottom:?} diverged from {expected:?} (keyboard {keyboard_height:?})"
            );
            assert!(
                field_bottom <= taskbar.y + Dp::new(0.01),
                "{phase}: field dipped below taskbar ({field_bottom:?} > {:?})",
                taskbar.y
            );
        }
        if phase == "closing" {
            assert!(saw_returning_island, "taskbar island never returned");
        }
        Ok(())
    };

    vehicle.shown.tap(&FIELD)?;
    check_frames(&mut vehicle, "opening")?;
    let open_panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    let field_open = vehicle.bounds(&FIELD)?;
    assert_eq!(field_open.y + field_open.height, open_panel.y);

    let hide = vehicle.key("Hide keyboard")?.center();
    vehicle.shown.tap_at(hide);
    check_frames(&mut vehicle, "closing")?;
    let field_closed = vehicle.bounds(&FIELD)?;
    assert_eq!(field_closed.y + field_closed.height, resting_bottom);
    assert_eq!(vehicle.bounds(&TaskbarPart::Island.tag())?, resting_island);
    Ok(())
}

fn assert_content_motion(
    vehicle: &mut Vehicle,
    notes: &ContentPaddedNotes,
    resting_bottom: Dp,
    phase: &str,
) -> TestResult {
    vehicle.shown.frame()?;
    let compositions_after_start = notes.compositions();
    let mut previous = vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height;
    if phase == "opening" {
        let first_step = (previous - resting_bottom).get().abs();
        assert!(
            first_step < 12.0,
            "opening frame 1 jumped discontinuously by {first_step} dp"
        );
    }
    assert!(
        previous <= resting_bottom + Dp::new(0.01),
        "{phase} frame 1 dipped below resting bottom ({previous:?} > {resting_bottom:?})"
    );
    let mut max_step_at_handoff = 0.0_f64;
    let mut was_panel = vehicle.panel().is_some();
    for _ in 1..ShownScreen::frames_in(MOTION) {
        vehicle.shown.frame()?;
        let has_panel = vehicle.panel().is_some();
        let bottom = vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height;
        if was_panel && !has_panel {
            max_step_at_handoff = max_step_at_handoff.max((bottom - previous).get().abs());
        }
        assert!(
            bottom <= resting_bottom + Dp::new(0.01),
            "{phase}: content-padded field dipped below resting bottom ({bottom:?} > {resting_bottom:?})"
        );
        was_panel = has_panel;
        previous = bottom;
    }
    let compositions = notes.compositions() - compositions_after_start;
    assert!(
        compositions <= 4,
        "{phase} keyboard animation recomposed included page {compositions} times across {} frames",
        ShownScreen::frames_in(MOTION)
    );
    assert!(
        max_step_at_handoff < 12.0,
        "{phase} handoff frame jumped discontinuously by {max_step_at_handoff} dp"
    );
    Ok(())
}

#[test]
fn a_page_padded_by_area_content_clears_the_keyboard_smoothly_without_jumping_on_bottom_bar()
-> TestResult {
    let notes = ContentPaddedNotes::new();
    let mut vehicle = vehicle_with_app(
        content_padded_app(&notes)?,
        WIDE,
        bottom_bar(),
        lavashell_test_fixtures::facts(),
    )?;
    let resting_island = vehicle.bounds(&TaskbarPart::Island.tag())?;
    let resting_bottom = vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height;
    assert_eq!(
        resting_bottom,
        resting_island.y - PAGE_MARGIN,
        "at rest, area.content sits one gap above the bottom island glass"
    );

    vehicle.shown.tap(&FIELD)?;
    assert_content_motion(&mut vehicle, &notes, resting_bottom, "opening")?;

    let open_panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    let open_bottom = vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height;
    let content = WIDE.content()?;
    let content_bottom = content.y + content.height;
    let taskbar_depth = content_bottom - vehicle.bounds(&VehiclePart::Taskbar.tag())?.y;
    let resting_offset = content_bottom - resting_bottom;
    let expected_lifted_bottom = |panel_top: Dp| panel_top + (taskbar_depth - resting_offset);
    assert!(
        (open_bottom - expected_lifted_bottom(open_panel.y))
            .get()
            .abs()
            <= 0.01,
        "open content-padded field {open_bottom:?} did not lift by keyboard_extra above {open_panel:?}"
    );

    vehicle.change_settings(SettingsChange::Keyboard(KeyboardChange::Position(
        KeyboardPosition::DriverSide,
    )))?;
    let docked_panel = vehicle.panel().ok_or(TestError::NoKeyboard)?;
    let docked_bottom = vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height;
    assert!(
        (docked_bottom - expected_lifted_bottom(docked_panel.y))
            .get()
            .abs()
            <= 0.01,
        "docked content-padded field {docked_bottom:?} vs docked panel {docked_panel:?}"
    );
    vehicle.change_settings(SettingsChange::Keyboard(KeyboardChange::Position(
        KeyboardPosition::FullWidth,
    )))?;

    let hide = vehicle.key("Hide keyboard")?.center();
    vehicle.shown.tap_at(hide);
    assert_content_motion(&mut vehicle, &notes, resting_bottom, "closing")?;

    let closed_bottom = vehicle.bounds(&FIELD)?.y + vehicle.bounds(&FIELD)?.height;
    assert!(
        (closed_bottom - resting_bottom).get().abs() <= 0.01,
        "closed bottom {closed_bottom:?} did not return to {resting_bottom:?}"
    );
    Ok(())
}
