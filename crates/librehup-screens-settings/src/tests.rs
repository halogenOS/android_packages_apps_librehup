// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;
use std::time::Duration;

use lavashell_core::prelude::{
    ColorScheme, Density, Dp, InputEvent, Insets, LayoutDirection, Point, Rect, Size, State, View,
    Viewport,
};
use librehup_language::Language;
use librehup_screens_controls::{STATE_CHANGE, Taps};
use librehup_screens_test_support::{Screen, SupportError, Wallpaper, encloses, nearly_equal};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{
    AppearanceMode, ClockFormat, DisplayChoice, DisplaySetting, DisplaySettings, DriverSide,
    IntegrationsStatus, KeyboardChange, KeyboardSettings, LayoutError, MediaAccess, Settings,
    SettingsChange, TaskbarEdge, ThemedIconsReport,
};
use librehup_shell_model::HomeApps;

use crate::action::SettingsAction;
use crate::choice::{ChoiceOption, ChoiceSetting, SwitchSetting};
use crate::metrics::{BUTTON_HORIZONTAL, LEADING, SWITCH_HEIGHT, SWITCH_THUMB, SWITCH_WIDTH};
use crate::part::Part;
use crate::tab::{SettingsTab, ShownPage};
use crate::words::Words;
use crate::{HomeState, SettingsScreen, SettingsScreenError, SettingsState};

mod state_layers;
mod tabs;

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Screen(SettingsScreenError),
    Layouts(LayoutError),
    NoLayout,
}

impl From<LayoutError> for TestError {
    fn from(error: LayoutError) -> Self {
        Self::Layouts(error)
    }
}

impl From<SupportError> for TestError {
    fn from(error: SupportError) -> Self {
        Self::Support(error)
    }
}

impl From<SettingsScreenError> for TestError {
    fn from(error: SettingsScreenError) -> Self {
        Self::Screen(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Support(_) => formatter.write_str("the view under test cannot be checked"),
            Self::Screen(_) => formatter.write_str("the settings page cannot be built"),
            Self::Layouts(_) => formatter.write_str("the keyboard layouts are refused"),
            Self::NoLayout => formatter.write_str("no shipped layout fits the test"),
        }
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Screen(error) => Some(error),
            Self::Layouts(error) => Some(error),
            Self::NoLayout => None,
        }
    }
}

type TestResult = Result<(), TestError>;

const VEHICLE: Size = Size::new(Dp::new(600.0), Dp::new(360.0));
const TALL: Size = Size::new(Dp::new(800.0), Dp::new(1200.0));
const NARROW: Size = Size::new(Dp::new(360.0), Dp::new(720.0));
const UNDER_TASKBAR: Insets = Insets {
    top: Dp::ZERO,
    right: Dp::ZERO,
    bottom: Dp::new(96.0),
    left: Dp::ZERO,
};
const BESIDE_TASKBAR: Insets = Insets {
    top: Dp::ZERO,
    right: Dp::ZERO,
    bottom: Dp::ZERO,
    left: Dp::new(96.0),
};

struct Shown {
    screen: Screen,
    sent: Rc<RefCell<Vec<SettingsAction>>>,
    theme: VehicleTheme,
}

fn keyboard() -> Result<KeyboardSettings, TestError> {
    Ok(KeyboardSettings::offering(
        crate::shipped_keyboard_layouts(),
    )?)
}

fn display_state(kept_free: Insets) -> Result<SettingsState, TestError> {
    Ok(SettingsState {
        settings: Settings::new(DisplaySettings::default(), keyboard()?),
        themed_icons: ThemedIconsReport::Launcher { themed: false },
        home: HomeState {
            apps: HomeApps::new(),
            available: Vec::new(),
            cards: Vec::new(),
        },
        integrations: IntegrationsStatus::default(),
        shown: ShownPage::Tab(SettingsTab::Display),
        kept_free,
    })
}

impl Shown {
    fn new(kept_free: Insets, size: Size) -> Result<Self, TestError> {
        Self::in_scheme(kept_free, size, ColorScheme::Light)
    }

    fn in_scheme(
        kept_free: Insets,
        size: Size,
        color_scheme: ColorScheme,
    ) -> Result<Self, TestError> {
        Self::showing(display_state(kept_free)?, size, color_scheme)
    }

    fn showing(
        state: SettingsState,
        size: Size,
        color_scheme: ColorScheme,
    ) -> Result<Self, TestError> {
        Self::showing_in_direction(state, size, color_scheme, LayoutDirection::LeftToRight)
    }

    fn showing_in_direction(
        state: SettingsState,
        size: Size,
        color_scheme: ColorScheme,
        direction: LayoutDirection,
    ) -> Result<Self, TestError> {
        let page = SettingsScreen::new(Language::En)?;
        let theme = VehicleTheme::vehicle(&Wallpaper::default().palettes(), color_scheme);
        let shown_theme = theme.clone();
        let sent = Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&sent);
        let state = State::new(state);
        let shown_state = state.clone();
        let taps = Taps::new(move |action| {
            if let SettingsAction::Show(page) = &action {
                shown_state.update(|state| state.shown = *page);
            }
            record.borrow_mut().push(action);
        });
        let mut facts = lavashell_test_fixtures::facts();
        facts.layout_direction = direction;
        let view = View::new(facts, move |ui| {
            state.with(|state| page.compose(ui, &shown_theme, state, &taps));
        });
        let mut screen = Screen::new(view, Viewport::new(size, Density::ONE));
        screen.settle(Duration::ZERO)?;
        Ok(Self {
            screen,
            sent,
            theme,
        })
    }

    fn bounds(&self, part: &Part) -> Result<Rect, TestError> {
        Ok(self.screen.bounds(&part.tag())?)
    }

    fn texts(&self) -> Vec<String> {
        (self.screen.view().accessibility().nodes.values())
            .filter_map(|node| node.name.clone())
            .collect()
    }

    fn scroll_rows_to_end(&mut self) -> TestResult {
        let rows = self.bounds(&Part::Rows)?;
        let delta = Point::new(Dp::ZERO, rows.height);
        self.screen.input(InputEvent::Scroll {
            at: rows.center(),
            delta,
        });
        Ok(self.screen.settle(STATE_CHANGE)?)
    }
}

fn bottom(rect: Rect) -> Dp {
    rect.y + rect.height
}

#[test]
fn a_tap_on_an_option_sends_its_change() -> TestResult {
    for (taskbar, size) in [(Insets::default(), TALL), (BESIDE_TASKBAR, NARROW)] {
        taps_on_each_option_send_its_change(taskbar, size)?;
    }
    Ok(())
}

fn taps_on_each_option_send_its_change(taskbar: Insets, size: Size) -> TestResult {
    let mut shown = Shown::new(taskbar, size)?;
    for setting in DisplaySetting::ranked() {
        for option in setting.values() {
            if bottom(shown.bounds(&Part::Option(ChoiceOption::Display(option)))?)
                > bottom(shown.bounds(&Part::Rows)?)
            {
                shown.scroll_rows_to_end()?;
            }
            shown
                .screen
                .tap(&Part::Option(ChoiceOption::Display(option)).tag())?;
            assert_eq!(
                shown.sent.take(),
                [SettingsAction::Change(SettingsChange::Display(
                    option.into()
                ))],
                "{size:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn rows_and_their_options_follow_the_order_of_the_display_settings() -> TestResult {
    let shown = Shown::new(Insets::default(), TALL)?;
    let rows = DisplaySetting::ranked()
        .map(|setting| shown.bounds(&Part::Row(ChoiceSetting::Display(setting))));
    let tops = rows.into_iter().map(|row| row.map(|row| row.y));

    let tops = tops.collect::<Result<Vec<_>, _>>()?;
    assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");
    for setting in DisplaySetting::ranked() {
        let starts = (setting.values().into_iter())
            .map(|option| {
                shown
                    .bounds(&Part::Option(ChoiceOption::Display(option)))
                    .map(|option| option.x)
            })
            .collect::<Result<Vec<_>, _>>()?;
        assert!(
            starts.windows(2).all(|pair| pair[0] < pair[1]),
            "{setting:?}: {starts:?}"
        );
    }
    Ok(())
}

#[test]
fn scrolled_to_the_end_the_last_row_ends_above_the_covered_bottom() -> TestResult {
    let mut shown = Shown::new(UNDER_TASKBAR, VEHICLE)?;
    let [.., last] =
        DisplaySetting::ranked().map(|setting| Part::Row(ChoiceSetting::Display(setting)));
    let clear = VEHICLE.height - UNDER_TASKBAR.bottom;

    assert!(bottom(shown.bounds(&last)?) > clear);
    shown.scroll_rows_to_end()?;
    assert!(bottom(shown.bounds(&last)?) <= clear);
    Ok(())
}

#[test]
fn the_page_keeps_the_top_and_sides_free_and_runs_on_under_the_bottom() -> TestResult {
    let kept_free = Insets {
        top: Dp::new(20.0),
        right: Dp::new(30.0),
        bottom: Dp::new(96.0),
        left: Dp::new(40.0),
    };
    let shown = Shown::new(kept_free, VEHICLE)?;
    let tabs = shown.bounds(&Part::Tabs)?;
    let rows = shown.bounds(&Part::Rows)?;

    assert!(tabs.x >= kept_free.left);
    assert!(tabs.y >= kept_free.top);
    assert!(rows.x >= kept_free.left);
    assert!(rows.x + rows.width <= VEHICLE.width - kept_free.right);
    assert!(bottom(rows) > VEHICLE.height - kept_free.bottom);
    Ok(())
}

#[test]
fn the_scroll_thumb_shows_only_while_the_rows_overflow() -> TestResult {
    let roomy = Shown::new(UNDER_TASKBAR, TALL)?;
    let cramped = Shown::new(UNDER_TASKBAR, VEHICLE)?;

    assert!(
        roomy
            .screen
            .view()
            .bounds_of(&Part::ScrollThumb.tag())
            .is_none()
    );
    assert!(
        cramped
            .screen
            .view()
            .bounds_of(&Part::ScrollThumb.tag())
            .is_some()
    );
    Ok(())
}

#[test]
fn on_a_narrow_screen_the_options_lie_inside_the_list_under_the_label() -> TestResult {
    for taskbar in [UNDER_TASKBAR, BESIDE_TASKBAR] {
        options_lie_inside_the_list_under_the_label(taskbar)?;
    }
    Ok(())
}

fn options_lie_inside_the_list_under_the_label(taskbar: Insets) -> TestResult {
    let narrow = Shown::new(taskbar, NARROW)?;
    let wide = Shown::new(taskbar, TALL)?;
    let list = narrow.bounds(&Part::Rows)?;
    for setting in DisplaySetting::ranked() {
        let row = narrow.bounds(&Part::Row(ChoiceSetting::Display(setting)))?;
        assert!(
            row.height
                > wide
                    .bounds(&Part::Row(ChoiceSetting::Display(setting)))?
                    .height,
            "{setting:?}"
        );
        for option in setting.values() {
            let option = narrow.bounds(&Part::Option(ChoiceOption::Display(option)))?;
            assert!(option.x >= list.x, "{setting:?}");
            assert!(
                option.x + option.width <= list.x + list.width,
                "{setting:?}"
            );
            assert!(
                option.y > row.y && bottom(option) <= bottom(row),
                "{setting:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn options_too_wide_to_lie_side_by_side_lie_one_under_the_other() -> TestResult {
    let narrow = Shown::new(BESIDE_TASKBAR, NARROW)?;
    let wide = Shown::new(BESIDE_TASKBAR, TALL)?;
    for setting in DisplaySetting::ranked() {
        let side_by_side = wide.bounds(&Part::Choice(ChoiceSetting::Display(setting)))?;
        let row = narrow.bounds(&Part::Row(ChoiceSetting::Display(setting)))?;
        assert!(side_by_side.width > row.width, "{setting:?}: {row:?}");
        let options = (setting.values().into_iter())
            .map(|option| narrow.bounds(&Part::Option(ChoiceOption::Display(option))))
            .collect::<Result<Vec<_>, _>>()?;
        assert!(
            (options.windows(2)).all(|pair| bottom(pair[0]) <= pair[1].y),
            "{setting:?}: {options:?}"
        );
    }
    Ok(())
}

#[test]
fn an_option_lying_under_another_spans_the_inner_width_of_the_well() -> TestResult {
    let shown = Shown::new(BESIDE_TASKBAR, NARROW)?;
    for setting in DisplaySetting::ranked() {
        let well = shown.bounds(&Part::Choice(ChoiceSetting::Display(setting)))?;
        let options = (setting.values().into_iter())
            .map(|option| shown.bounds(&Part::Option(ChoiceOption::Display(option))))
            .collect::<Result<Vec<_>, _>>()?;
        let [first, ..] = options[..] else {
            panic!("{setting:?} has no options");
        };
        let inset = first.y - well.y;
        for option in options {
            assert_eq!(
                option.x - well.x,
                inset,
                "{setting:?}: {option:?} in {well:?}"
            );
            assert_eq!(
                well.x + well.width - (option.x + option.width),
                inset,
                "{setting:?}: {option:?} in {well:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn options_that_fit_side_by_side_lie_at_their_recorded_bounds() -> TestResult {
    for (size, recorded) in [(VEHICLE, VEHICLE_OPTIONS), (TALL, TALL_OPTIONS)] {
        let shown = Shown::new(UNDER_TASKBAR, size)?;
        for (option, [x, y, width, height]) in recorded {
            let at = Rect::new(Dp::new(x), Dp::new(y), Dp::new(width), Dp::new(height));
            assert_eq!(
                shown.bounds(&Part::Option(ChoiceOption::Display(option)))?,
                at,
                "{size:?}: {option:?}"
            );
        }
    }
    Ok(())
}

const VEHICLE_OPTIONS: [(DisplayChoice, [f64; 4]); 11] = [
    (TASKBAR_BOTTOM, [372.0, 90.0, 100.0, 40.0]),
    (TASKBAR_SIDE, [472.0, 90.0, 88.0, 40.0]),
    (DRIVER_AUTOMATIC, [294.0, 167.0, 88.0, 40.0]),
    (DRIVER_LEFT, [382.0, 167.0, 88.0, 40.0]),
    (DRIVER_RIGHT, [470.0, 167.0, 90.0, 40.0]),
    (CLOCK_AUTOMATIC, [252.0, 244.0, 88.0, 40.0]),
    (CLOCK_TWELVE_HOUR, [340.0, 244.0, 110.0, 40.0]),
    (CLOCK_TWENTY_FOUR_HOUR, [450.0, 244.0, 110.0, 40.0]),
    (APPEARANCE_AUTOMATIC, [294.0, 321.0, 88.0, 40.0]),
    (APPEARANCE_LIGHT, [382.0, 321.0, 90.0, 40.0]),
    (APPEARANCE_DARK, [472.0, 321.0, 88.0, 40.0]),
];

const TALL_OPTIONS: [(DisplayChoice, [f64; 4]); 11] = [
    (TASKBAR_BOTTOM, [572.0, 90.0, 100.0, 40.0]),
    (TASKBAR_SIDE, [672.0, 90.0, 88.0, 40.0]),
    (DRIVER_AUTOMATIC, [494.0, 167.0, 88.0, 40.0]),
    (DRIVER_LEFT, [582.0, 167.0, 88.0, 40.0]),
    (DRIVER_RIGHT, [670.0, 167.0, 90.0, 40.0]),
    (CLOCK_AUTOMATIC, [452.0, 244.0, 88.0, 40.0]),
    (CLOCK_TWELVE_HOUR, [540.0, 244.0, 110.0, 40.0]),
    (CLOCK_TWENTY_FOUR_HOUR, [650.0, 244.0, 110.0, 40.0]),
    (APPEARANCE_AUTOMATIC, [494.0, 321.0, 88.0, 40.0]),
    (APPEARANCE_LIGHT, [582.0, 321.0, 90.0, 40.0]),
    (APPEARANCE_DARK, [672.0, 321.0, 88.0, 40.0]),
];

const TASKBAR_BOTTOM: DisplayChoice = DisplayChoice::TaskbarEdge(TaskbarEdge::Bottom);
const TASKBAR_SIDE: DisplayChoice = DisplayChoice::TaskbarEdge(TaskbarEdge::Side);
const DRIVER_AUTOMATIC: DisplayChoice = DisplayChoice::DriverSide(DriverSide::Automatic);
const DRIVER_LEFT: DisplayChoice = DisplayChoice::DriverSide(DriverSide::Left);
const DRIVER_RIGHT: DisplayChoice = DisplayChoice::DriverSide(DriverSide::Right);
const CLOCK_AUTOMATIC: DisplayChoice = DisplayChoice::ClockFormat(ClockFormat::Automatic);
const CLOCK_TWELVE_HOUR: DisplayChoice = DisplayChoice::ClockFormat(ClockFormat::TwelveHour);
const CLOCK_TWENTY_FOUR_HOUR: DisplayChoice =
    DisplayChoice::ClockFormat(ClockFormat::TwentyFourHour);
const APPEARANCE_AUTOMATIC: DisplayChoice =
    DisplayChoice::AppearanceMode(AppearanceMode::Automatic);
const APPEARANCE_LIGHT: DisplayChoice = DisplayChoice::AppearanceMode(AppearanceMode::Light);
const APPEARANCE_DARK: DisplayChoice = DisplayChoice::AppearanceMode(AppearanceMode::Dark);

#[test]
fn switch_row_label_and_switch_do_not_overlap_and_knob_stays_inside_track() -> TestResult {
    let words = Words::of(Language::En);
    let switch = SwitchSetting::AutomaticCapitals;
    let label_text = words.switch(switch);

    for direction in [LayoutDirection::LeftToRight, LayoutDirection::RightToLeft] {
        let mut knob_x = Vec::new();
        for on in [false, true] {
            let mut state = display_state(Insets::default())?;
            state.shown = ShownPage::Tab(SettingsTab::Keyboard);
            state.settings = state.settings.with(SettingsChange::Keyboard(
                KeyboardChange::AutomaticCapitals(on),
            ))?;
            let shown = Shown::showing_in_direction(state, TALL, ColorScheme::Light, direction)?;
            let row = shown.bounds(&Part::Switch(switch))?;
            let Some(label) = shown.screen.text_bounds_inside(label_text, row) else {
                panic!("text {label_text:?} was not drawn inside {row:?}");
            };
            let fills = shown.screen.fill_bounds_inside(row);
            let tracks: Vec<Rect> = fills
                .iter()
                .copied()
                .filter(|rect| rect.size() == Size::new(SWITCH_WIDTH, SWITCH_HEIGHT))
                .collect();
            let thumbs: Vec<Rect> = fills
                .iter()
                .copied()
                .filter(|rect| rect.size() == Size::new(SWITCH_THUMB, SWITCH_THUMB))
                .collect();
            let [track] = tracks[..] else {
                panic!("{direction:?} on={on}: expected 1 switch track in {row:?}, got {tracks:?}");
            };
            let [thumb] = thumbs[..] else {
                panic!("{direction:?} on={on}: expected 1 switch thumb in {row:?}, got {thumbs:?}");
            };
            match direction {
                LayoutDirection::LeftToRight => {
                    assert!(
                        label.x + label.width <= track.x,
                        "LTR label {label:?} overlaps track {track:?}"
                    );
                }
                LayoutDirection::RightToLeft => {
                    assert!(
                        track.x + track.width <= label.x,
                        "RTL track {track:?} overlaps label {label:?}"
                    );
                }
            }
            assert!(
                encloses(track, thumb),
                "{direction:?} on={on}: thumb {thumb:?} outside track {track:?}"
            );
            knob_x.push(thumb.x);
        }
        match direction {
            LayoutDirection::LeftToRight => assert!(knob_x[0] < knob_x[1], "LTR {knob_x:?}"),
            LayoutDirection::RightToLeft => assert!(knob_x[1] < knob_x[0], "RTL {knob_x:?}"),
        }
    }
    Ok(())
}

#[test]
fn leading_glyph_is_centered_inside_its_leading_slot() -> TestResult {
    let mut state = display_state(Insets::default())?;
    state.shown = ShownPage::Tab(SettingsTab::Keyboard);
    for direction in [LayoutDirection::LeftToRight, LayoutDirection::RightToLeft] {
        let shown =
            Shown::showing_in_direction(state.clone(), TALL, ColorScheme::Light, direction)?;
        let row = shown.bounds(&Part::AddLayout)?;
        let slot_x = match direction {
            LayoutDirection::LeftToRight => row.x,
            LayoutDirection::RightToLeft => row.x + row.width - LEADING,
        };
        let slot = Rect::new(
            slot_x,
            row.y + (row.height - LEADING) / 2.0,
            LEADING,
            LEADING,
        );
        let Some(icon) = shown.screen.path_bounds_inside(slot) else {
            panic!("{direction:?}: no leading glyph drawn inside {slot:?}");
        };
        assert!(
            nearly_equal(icon.center().x, slot.center().x),
            "{direction:?}: glyph {icon:?} is not horizontally centered in {slot:?}"
        );
        assert!(
            nearly_equal(icon.center().y, slot.center().y),
            "{direction:?}: glyph {icon:?} is not vertically centered in {slot:?}"
        );
    }
    Ok(())
}

#[test]
fn trailing_text_button_pill_includes_horizontal_padding_around_its_label() -> TestResult {
    let words = Words::of(Language::En);
    let mut state = display_state(Insets::default())?;
    state.shown = ShownPage::Tab(SettingsTab::Integrations);
    state.integrations = IntegrationsStatus {
        media_access: Some(MediaAccess::NotGranted),
        ..IntegrationsStatus::default()
    };
    let shown = Shown::showing(state, TALL, ColorScheme::Light)?;
    let button = shown.bounds(&Part::NotifyDevice)?;
    let Some(label) = shown.screen.text_bounds_inside(words.notify_device, button) else {
        panic!(
            "button label {:?} not drawn inside {button:?}",
            words.notify_device
        );
    };
    let has_full_pill = shown
        .screen
        .fill_bounds_inside(button)
        .into_iter()
        .any(|fill| fill.size() == button.size());
    assert!(
        has_full_pill,
        "button {button:?} has no pill background fill matching its outer bounds"
    );
    assert_eq!(label.x - button.x, BUTTON_HORIZONTAL);
    assert_eq!(
        (button.x + button.width) - (label.x + label.width),
        BUTTON_HORIZONTAL
    );
    Ok(())
}

#[test]
fn choice_well_does_not_overlap_label_and_options_stay_inside_well_in_both_directions() -> TestResult
{
    let words = Words::of(Language::En);
    for direction in [LayoutDirection::LeftToRight, LayoutDirection::RightToLeft] {
        let shown = Shown::showing_in_direction(
            display_state(Insets::default())?,
            TALL,
            ColorScheme::Light,
            direction,
        )?;
        for setting in DisplaySetting::ranked() {
            let choice = ChoiceSetting::Display(setting);
            let row = shown.bounds(&Part::Row(choice))?;
            let well = shown.bounds(&Part::Choice(choice))?;
            let Some(label) = shown.screen.text_bounds_inside(words.choice(choice), row) else {
                panic!("label for {setting:?} was not drawn inside {row:?}");
            };
            match direction {
                LayoutDirection::LeftToRight => {
                    assert!(
                        label.x + label.width <= well.x,
                        "LTR {setting:?}: label {label:?} overlaps well {well:?}"
                    );
                }
                LayoutDirection::RightToLeft => {
                    assert!(
                        well.x + well.width <= label.x,
                        "RTL {setting:?}: well {well:?} overlaps label {label:?}"
                    );
                }
            }
            let options = (setting.values().into_iter())
                .map(|option| shown.bounds(&Part::Option(ChoiceOption::Display(option))))
                .collect::<Result<Vec<_>, _>>()?;
            for option in &options {
                assert!(
                    encloses(well, *option),
                    "{direction:?} {setting:?}: option {option:?} outside well {well:?}"
                );
            }
            match direction {
                LayoutDirection::LeftToRight => assert!(
                    options
                        .windows(2)
                        .all(|pair| pair[0].x + pair[0].width <= pair[1].x),
                    "LTR {setting:?}: {options:?}"
                ),
                LayoutDirection::RightToLeft => assert!(
                    options
                        .windows(2)
                        .all(|pair| pair[1].x + pair[1].width <= pair[0].x),
                    "RTL {setting:?}: {options:?}"
                ),
            }
        }
    }
    Ok(())
}

#[test]
fn on_a_narrow_rtl_screen_the_choice_well_stacks_under_the_label_with_options_inside() -> TestResult
{
    let words = Words::of(Language::En);
    let mut shown = Shown::showing_in_direction(
        display_state(BESIDE_TASKBAR)?,
        NARROW,
        ColorScheme::Light,
        LayoutDirection::RightToLeft,
    )?;
    let list = shown.bounds(&Part::Rows)?;
    for setting in DisplaySetting::ranked() {
        let choice = ChoiceSetting::Display(setting);
        if bottom(shown.bounds(&Part::Row(choice))?) > bottom(list) {
            shown.scroll_rows_to_end()?;
        }
        let row = shown.bounds(&Part::Row(choice))?;
        let well = shown.bounds(&Part::Choice(choice))?;
        let Some(label) = shown.screen.text_bounds_inside(words.choice(choice), row) else {
            panic!("RTL narrow label for {setting:?} not drawn inside {row:?}");
        };
        assert!(
            encloses(list, well),
            "RTL narrow {setting:?}: {well:?} outside {list:?}"
        );
        assert!(
            bottom(label) <= well.y,
            "RTL narrow {setting:?}: label {label:?} overlaps well {well:?}"
        );
        let options = (setting.values().into_iter())
            .map(|option| shown.bounds(&Part::Option(ChoiceOption::Display(option))))
            .collect::<Result<Vec<_>, _>>()?;
        for option in &options {
            assert!(
                encloses(well, *option),
                "RTL narrow {setting:?}: option {option:?} outside {well:?}"
            );
        }
        assert!(
            options.windows(2).all(|pair| bottom(pair[0]) <= pair[1].y),
            "RTL narrow {setting:?}: {options:?}"
        );
    }
    Ok(())
}
