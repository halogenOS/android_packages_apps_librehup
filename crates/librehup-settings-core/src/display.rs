// SPDX-License-Identifier: GPL-3.0-only
use crate::clock::HourCycle;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskbarEdge {
    Bottom,
    Side,
}

impl TaskbarEdge {
    const ALL: [Self; 2] = [Self::Bottom, Self::Side];

    const fn rank(self) -> usize {
        match self {
            Self::Bottom => 0,
            Self::Side => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DriverSide {
    Automatic,
    Left,
    Right,
}

impl DriverSide {
    const ALL: [Self; 3] = [Self::Automatic, Self::Left, Self::Right];

    const fn rank(self) -> usize {
        match self {
            Self::Automatic => 0,
            Self::Left => 1,
            Self::Right => 2,
        }
    }

    #[must_use]
    pub fn side(self, reported: Option<Side>) -> Side {
        match self {
            Self::Automatic => reported.unwrap_or(Side::Left),
            Self::Left => Side::Left,
            Self::Right => Side::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClockFormat {
    Automatic,
    TwelveHour,
    TwentyFourHour,
}

impl ClockFormat {
    const ALL: [Self; 3] = [Self::Automatic, Self::TwelveHour, Self::TwentyFourHour];

    const fn rank(self) -> usize {
        match self {
            Self::Automatic => 0,
            Self::TwelveHour => 1,
            Self::TwentyFourHour => 2,
        }
    }

    #[must_use]
    pub const fn hour_cycle(self, device: HourCycle) -> HourCycle {
        match self {
            Self::Automatic => device,
            Self::TwelveHour => HourCycle::TwelveHour,
            Self::TwentyFourHour => HourCycle::TwentyFourHour,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppearanceMode {
    Automatic,
    Light,
    Dark,
}

impl AppearanceMode {
    const ALL: [Self; 3] = [Self::Automatic, Self::Light, Self::Dark];

    const fn rank(self) -> usize {
        match self {
            Self::Automatic => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisplaySetting {
    TaskbarEdge,
    DriverSide,
    ClockFormat,
    AppearanceMode,
}

impl DisplaySetting {
    const ALL: [Self; 4] = [
        Self::TaskbarEdge,
        Self::DriverSide,
        Self::ClockFormat,
        Self::AppearanceMode,
    ];

    const fn rank(self) -> usize {
        match self {
            Self::TaskbarEdge => 0,
            Self::DriverSide => 1,
            Self::ClockFormat => 2,
            Self::AppearanceMode => 3,
        }
    }

    #[must_use]
    pub fn values(self) -> Vec<DisplayChoice> {
        let mut values: Vec<DisplayChoice> = match self {
            Self::TaskbarEdge => TaskbarEdge::ALL.map(DisplayChoice::TaskbarEdge).to_vec(),
            Self::DriverSide => DriverSide::ALL.map(DisplayChoice::DriverSide).to_vec(),
            Self::ClockFormat => ClockFormat::ALL.map(DisplayChoice::ClockFormat).to_vec(),
            Self::AppearanceMode => AppearanceMode::ALL
                .map(DisplayChoice::AppearanceMode)
                .to_vec(),
        };
        values.sort_by_key(|value| value.rank());
        values
    }

    #[must_use]
    pub fn ranked() -> [Self; 4] {
        let mut settings = Self::ALL;
        settings.sort_by_key(|setting| setting.rank());
        settings
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisplayChoice {
    TaskbarEdge(TaskbarEdge),
    DriverSide(DriverSide),
    ClockFormat(ClockFormat),
    AppearanceMode(AppearanceMode),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisplayChange {
    Choice(DisplayChoice),
    ThemedIcons(bool),
}

impl From<DisplayChoice> for DisplayChange {
    fn from(choice: DisplayChoice) -> Self {
        Self::Choice(choice)
    }
}

impl DisplayChoice {
    #[must_use]
    pub const fn setting(self) -> DisplaySetting {
        match self {
            Self::TaskbarEdge(_) => DisplaySetting::TaskbarEdge,
            Self::DriverSide(_) => DisplaySetting::DriverSide,
            Self::ClockFormat(_) => DisplaySetting::ClockFormat,
            Self::AppearanceMode(_) => DisplaySetting::AppearanceMode,
        }
    }

    const fn rank(self) -> usize {
        match self {
            Self::TaskbarEdge(edge) => edge.rank(),
            Self::DriverSide(side) => side.rank(),
            Self::ClockFormat(format) => format.rank(),
            Self::AppearanceMode(mode) => mode.rank(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisplaySettings {
    taskbar_edge: TaskbarEdge,
    driver_side: DriverSide,
    clock_format: ClockFormat,
    appearance_mode: AppearanceMode,
    themed_icons: bool,
}

impl DisplaySettings {
    #[must_use]
    pub fn taskbar_edge(&self) -> TaskbarEdge {
        self.taskbar_edge
    }

    pub fn set_taskbar_edge(&mut self, edge: TaskbarEdge) {
        self.taskbar_edge = edge;
    }

    #[must_use]
    pub fn driver_side(&self) -> DriverSide {
        self.driver_side
    }

    pub fn set_driver_side(&mut self, side: DriverSide) {
        self.driver_side = side;
    }

    #[must_use]
    pub fn clock_format(&self) -> ClockFormat {
        self.clock_format
    }

    pub fn set_clock_format(&mut self, format: ClockFormat) {
        self.clock_format = format;
    }

    #[must_use]
    pub const fn appearance_mode(&self) -> AppearanceMode {
        self.appearance_mode
    }

    pub fn set_appearance_mode(&mut self, mode: AppearanceMode) {
        self.appearance_mode = mode;
    }

    #[must_use]
    pub const fn themed_icons(&self) -> bool {
        self.themed_icons
    }

    pub fn set_themed_icons(&mut self, enabled: bool) {
        self.themed_icons = enabled;
    }

    #[must_use]
    pub fn value_of(&self, setting: DisplaySetting) -> DisplayChoice {
        match setting {
            DisplaySetting::TaskbarEdge => DisplayChoice::TaskbarEdge(self.taskbar_edge),
            DisplaySetting::DriverSide => DisplayChoice::DriverSide(self.driver_side),
            DisplaySetting::ClockFormat => DisplayChoice::ClockFormat(self.clock_format),
            DisplaySetting::AppearanceMode => DisplayChoice::AppearanceMode(self.appearance_mode),
        }
    }

    #[must_use]
    pub fn with(&self, change: impl Into<DisplayChange>) -> Self {
        let mut changed = self.clone();
        match change.into() {
            DisplayChange::Choice(DisplayChoice::TaskbarEdge(edge)) => {
                changed.set_taskbar_edge(edge);
            }
            DisplayChange::Choice(DisplayChoice::DriverSide(side)) => changed.set_driver_side(side),
            DisplayChange::Choice(DisplayChoice::ClockFormat(format)) => {
                changed.set_clock_format(format);
            }
            DisplayChange::Choice(DisplayChoice::AppearanceMode(mode)) => {
                changed.set_appearance_mode(mode);
            }
            DisplayChange::ThemedIcons(on) => changed.set_themed_icons(on),
        }
        changed
    }
}

impl DisplaySettings {
    #[must_use]
    pub fn restored(remembered: RememberedDisplay) -> Self {
        let default = Self::default();
        Self {
            taskbar_edge: remembered.taskbar_edge.unwrap_or(default.taskbar_edge),
            driver_side: remembered.driver_side.unwrap_or(default.driver_side),
            clock_format: remembered.clock_format.unwrap_or(default.clock_format),
            appearance_mode: remembered
                .appearance_mode
                .unwrap_or(default.appearance_mode),
            themed_icons: remembered.themed_icons.unwrap_or(default.themed_icons),
        }
    }
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            taskbar_edge: TaskbarEdge::Bottom,
            driver_side: DriverSide::Automatic,
            clock_format: ClockFormat::Automatic,
            appearance_mode: AppearanceMode::Automatic,
            themed_icons: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RememberedDisplay {
    pub taskbar_edge: Option<TaskbarEdge>,
    pub driver_side: Option<DriverSide>,
    pub clock_format: Option<ClockFormat>,
    pub appearance_mode: Option<AppearanceMode>,
    pub themed_icons: Option<bool>,
}
