// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod battery;
mod copy;
mod discs;
mod error;
mod fit;
mod icons;
mod island;
mod media;
mod menu;
mod metrics;
mod part;
mod slots;
mod status;
mod taskbar_menu;
#[cfg(test)]
mod tests;
mod touch_target;

use std::collections::BTreeSet;
use std::hash::Hash;
use std::time::Duration;

pub use error::TaskbarError;
use lavashell_core::prelude::{Dp, Image, Insets, Spring, Ui};
use librehup_media_core::{MediaAction, NowPlaying, PlaybackState, TransportAction};
use librehup_screens_controls::{AppBadge, AppFace, Taps, same_face};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{DeviceStatus, HourCycle, Side, TaskbarEdge, TimeOfDay};
#[cfg(feature = "test-parts")]
pub use part::Part;
pub use taskbar_menu::TaskbarMenu;

use icons::Icons;
use island::Island;
use metrics::{DEPTH, MARGIN, THICKNESS};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TaskbarDock {
    Floating,
    Docked,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TaskbarMode<A> {
    Interactive {
        media: Option<ShownTrack>,
        back: BackButton,
        launcher: LauncherButton,
        home_slots: Vec<HomeSlot<A>>,
        dock: TaskbarDock,
    },
    Locked {
        label: String,
    },
}

impl<A> TaskbarMode<A> {
    #[must_use]
    pub const fn is_locked(&self) -> bool {
        matches!(self, Self::Locked { .. })
    }

    #[must_use]
    pub const fn dock(&self) -> TaskbarDock {
        match self {
            Self::Interactive { dock, .. } => *dock,
            Self::Locked { .. } => TaskbarDock::Floating,
        }
    }

    #[must_use]
    pub fn home_slots(&self) -> &[HomeSlot<A>] {
        match self {
            Self::Interactive { home_slots, .. } => home_slots,
            Self::Locked { .. } => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskbarState<A> {
    pub time: TimeOfDay,
    pub device: DeviceStatus,
    pub mode: TaskbarMode<A>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackButton {
    Hidden,
    Shown,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum LauncherButton {
    ShowLauncher,
    HideLauncher,
    ShowHome,
}

#[derive(Clone, Debug)]
pub struct HomeSlot<A> {
    pub app: A,
    pub name: String,
    pub icon: Option<AppFace>,
    pub badge: Option<AppBadge>,
    pub presence: SlotPresence,
}

impl<A: PartialEq> PartialEq for HomeSlot<A> {
    fn eq(&self, other: &Self) -> bool {
        self.app == other.app
            && self.name == other.name
            && same_face(self.icon.as_ref(), other.icon.as_ref())
            && self.badge == other.badge
            && self.presence == other.presence
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotPresence {
    Focused,
    Covered,
    Away,
}

impl SlotPresence {
    pub(crate) const fn keep_priority(self) -> u8 {
        match self {
            Self::Focused => 0,
            Self::Covered => 1,
            Self::Away => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TaskbarSettings {
    pub edge: TaskbarEdge,
    pub driver_side: Side,
    pub hour_cycle: HourCycle,
    pub show_clock: bool,
}

impl TaskbarSettings {
    pub(crate) const fn screen_edge(self) -> ScreenEdge {
        ScreenEdge::of(self.edge, self.driver_side)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScreenEdge {
    Bottom,
    Left,
    Right,
}

impl ScreenEdge {
    #[must_use]
    pub const fn of(edge: TaskbarEdge, driver_side: Side) -> Self {
        match (edge, driver_side) {
            (TaskbarEdge::Bottom, _) => Self::Bottom,
            (TaskbarEdge::Side, Side::Left) => Self::Left,
            (TaskbarEdge::Side, Side::Right) => Self::Right,
        }
    }

    #[must_use]
    pub const fn docks(self, dock: TaskbarDock) -> bool {
        matches!((self, dock), (Self::Bottom, TaskbarDock::Docked))
    }

    #[must_use]
    pub fn covered(self, dock: TaskbarDock) -> Insets {
        let uncovered = Insets::default();
        let depth = if self.docks(dock) { THICKNESS } else { DEPTH };
        match self {
            Self::Bottom => Insets {
                bottom: depth,
                ..uncovered
            },
            Self::Left => Insets {
                left: depth,
                ..uncovered
            },
            Self::Right => Insets {
                right: depth,
                ..uncovered
            },
        }
    }

    #[must_use]
    pub fn content_insets(self, dock: TaskbarDock, gap: Dp, margin: Dp) -> Insets {
        let open = Insets::all(margin);
        let outer = if self.docks(dock) { Dp::ZERO } else { MARGIN };
        let beside = THICKNESS + outer + gap;
        match self {
            Self::Bottom => Insets {
                bottom: beside,
                ..open
            },
            Self::Left => Insets {
                left: beside,
                ..open
            },
            Self::Right => Insets {
                right: beside,
                ..open
            },
        }
    }

    #[must_use]
    pub const fn shares_glass_with_keyboard(self) -> bool {
        matches!(self, Self::Bottom)
    }

    #[must_use]
    pub fn keyboard_insets(self) -> Insets {
        if self.shares_glass_with_keyboard() {
            Insets::default()
        } else {
            self.covered(TaskbarDock::Floating)
        }
    }
}

pub const ISLAND_GLASS_KEY: &str = "taskbar-island";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IslandGlass {
    Own,
    Shared,
    HandedOff,
    Returning {
        motion: Spring,
        content_after: Duration,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShownTrack {
    title: String,
    app_name: String,
    app: MediaApp,
    artist: Option<String>,
    state: Option<PlaybackState>,
    actions: BTreeSet<MediaAction>,
    identity: Identity,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MediaApp {
    OpensFullScreen,
    StaysOnDevice,
}

#[derive(Clone, Debug, PartialEq)]
enum Identity {
    Cover(Image),
    AppIcon(Image),
    MusicGlyph,
}

impl ShownTrack {
    #[must_use]
    pub fn of(
        playing: NowPlaying<'_>,
        cover: Option<Image>,
        app_icon: Option<Image>,
        app: MediaApp,
    ) -> Option<Self> {
        match playing {
            NowPlaying::NoMedia => None,
            NowPlaying::Loaded {
                state,
                media,
                actions,
                source,
            } => Some(Self {
                title: (media.title.clone()).unwrap_or_else(|| source.label.clone()),
                app_name: source.label.clone(),
                app,
                artist: media.artist.clone(),
                state,
                actions: actions.clone(),
                identity: (cover.map(Identity::Cover))
                    .or_else(|| app_icon.map(Identity::AppIcon))
                    .unwrap_or(Identity::MusicGlyph),
            }),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskbarAction<A> {
    Back,
    Launcher(LauncherButton),
    ShowHomeApp(A),
    RemoveHomeApp(A),
    OpenMediaApp,
    Media(TransportAction),
}

pub struct TaskbarFrame<'a, A> {
    pub theme: &'a VehicleTheme,
    pub state: &'a TaskbarState<A>,
    pub menu: &'a TaskbarMenu<A>,
    pub taps: &'a Taps<TaskbarAction<A>>,
}

impl<A> Clone for TaskbarFrame<'_, A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A> Copy for TaskbarFrame<'_, A> {}

pub struct TaskbarMenuFrame<'a, A> {
    pub theme: &'a VehicleTheme,
    pub home_slots: &'a [HomeSlot<A>],
    pub menu: &'a TaskbarMenu<A>,
    pub taps: &'a Taps<TaskbarAction<A>>,
}

impl<A> Clone for TaskbarMenuFrame<'_, A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A> Copy for TaskbarMenuFrame<'_, A> {}

pub struct Taskbar {
    icons: Icons,
}

impl Taskbar {
    /// # Errors
    /// Returns an error when the icons of the taskbar cannot be decoded.
    pub fn new() -> Result<Self, TaskbarError> {
        let icons = Icons::decode().map_err(TaskbarError::DecodeIcons)?;
        Ok(Self { icons })
    }

    pub fn compose<A: Clone + Eq + Hash + 'static>(
        &self,
        ui: &mut Ui,
        frame: TaskbarFrame<'_, A>,
        settings: TaskbarSettings,
        glass: IslandGlass,
    ) {
        let island = Island {
            theme: frame.theme,
            icons: &self.icons,
            menu: frame.menu,
            taps: frame.taps,
        };
        island.compose(ui, frame.state, settings, glass);
    }
}
