// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;
use std::rc::Rc;

use lavashell_aosp::{AospHost, RunEnded};
use lavashell_core::prelude::{ColorScheme, Size};
use librehup_aosp_host::clock::monotonic_now;
use librehup_aosp_hosted_apps::PlatformWindows;
use librehup_aosp_screen::ContextFacts;
use librehup_aosppriv_hosted_activities::{
    ActivityWindow, ActivityWindows, DisplayActivityForegrounded, DisplayEmptied, FieldReport,
};
use librehup_card_surfaces::{FenceWaiterError, LatchedWindows, WindowStreams};
use librehup_hosted_apps::HostedWindow;
use librehup_hosted_windows::{
    Appearance, Argb, FieldId, FieldRequest, HostedWindows, ScreenValues, ShownField, WindowPlace,
    WindowTouch, WindowValues,
};
use librehup_screens_launcher::ProjectedApp;
use librehup_screens_theme::VehicleTheme;
use librehup_screens_vehicle::HostedWindowFrame;
use librehup_shell_model::{ActivityName, HostedApp, ProviderId, Shell, ShellWindow};

use crate::VehicleScreenFailure;
use crate::offered_windows::OfferedWindows;
use crate::projected_icons::ProjectedIcons;

type WindowKey = ShellWindow<HostedApp>;

pub(crate) struct VehicleWindows {
    streams: WindowStreams,
    projected: Option<HostedWindows<WindowKey, PlatformWindows>>,
    activities: Option<HostedWindows<WindowKey, ActivityWindows>>,
    offered: OfferedWindows,
    icons: ProjectedIcons,
    screen: Rc<ScreenValues>,
    fit: Option<WindowFit>,
}

pub(crate) enum WindowHosts {
    Projected(PlatformWindows),
    Activities(ActivityWindows),
    Both(PlatformWindows, ActivityWindows),
}

impl WindowHosts {
    pub(crate) fn of(
        projected: Option<PlatformWindows>,
        activities: Option<ActivityWindows>,
    ) -> Option<Self> {
        match (projected, activities) {
            (Some(projected), Some(activities)) => Some(Self::Both(projected, activities)),
            (Some(projected), None) => Some(Self::Projected(projected)),
            (None, Some(activities)) => Some(Self::Activities(activities)),
            (None, None) => None,
        }
    }

    pub(crate) const fn hosts_activities(&self) -> bool {
        matches!(self, Self::Activities(_) | Self::Both(..))
    }

    fn split(self) -> (Option<PlatformWindows>, Option<ActivityWindows>) {
        match self {
            Self::Projected(projected) => (Some(projected), None),
            Self::Activities(activities) => (None, Some(activities)),
            Self::Both(projected, activities) => (Some(projected), Some(activities)),
        }
    }
}

pub(crate) struct ListedWindows {
    pub(crate) shell: Shell,
    pub(crate) homes: Vec<ProviderId>,
    pub(crate) windows: Vec<(WindowKey, Option<Size>)>,
    pub(crate) apps: Vec<ProjectedApp>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct WindowFit {
    pub(crate) frames: Vec<HostedWindowFrame>,
    pub(crate) density_dpi: NonZeroU32,
}

enum WindowHost {
    Projected(ShellWindow<ProviderId>),
    Activity(ActivityWindow),
}

impl WindowHost {
    fn of(window: &WindowKey) -> Option<Self> {
        match window {
            ShellWindow::Card(card) => Some(Self::Projected(ShellWindow::Card(card.clone()))),
            ShellWindow::Home(HostedApp::Projected(app)) => {
                Some(Self::Projected(ShellWindow::Home(app.clone())))
            }
            ShellWindow::Page {
                app: HostedApp::Projected(app),
                page,
            } => Some(Self::Projected(ShellWindow::Page {
                app: app.clone(),
                page: *page,
            })),
            ShellWindow::Home(HostedApp::Activity(activity)) => {
                Some(Self::Activity(ActivityWindow::Home(activity.clone())))
            }
            ShellWindow::Page {
                app: HostedApp::Activity(activity),
                ..
            } => Some(Self::Activity(ActivityWindow::Page(activity.clone()))),
            ShellWindow::Home(HostedApp::TemplatedApp(_))
            | ShellWindow::Page {
                app: HostedApp::TemplatedApp(_),
                ..
            } => None,
        }
    }
}

struct Places {
    projected: Vec<WindowPlace<WindowKey, HostedWindow>>,
    activities: Vec<WindowPlace<WindowKey, ActivityWindow>>,
}

impl VehicleWindows {
    pub(crate) fn new(
        hosts: WindowHosts,
        screen: ScreenValues,
        host: AospHost,
        on_frame: impl Fn(&WindowKey) + Send + Sync + 'static,
    ) -> Result<Self, FenceWaiterError> {
        let (projected, activities) = hosts.split();
        Ok(Self {
            streams: WindowStreams::new(host, on_frame)?,
            projected: projected.map(HostedWindows::new),
            activities: activities.map(HostedWindows::new),
            offered: OfferedWindows::default(),
            icons: ProjectedIcons::default(),
            screen: Rc::new(screen),
            fit: None,
        })
    }

    pub(crate) fn show(&mut self, offered: OfferedWindows) -> ListedWindows {
        let cards = (offered.cards.iter())
            .map(|(card, offered)| (ShellWindow::Card(card.clone()), offered.requested));
        let homes = (offered.home_windows()).map(|home| (home.map_app(HostedApp::Projected), None));
        let listed = ListedWindows {
            shell: offered.shell.clone(),
            homes: offered.homes.iter().map(|home| home.app.clone()).collect(),
            windows: cards.chain(homes).collect(),
            apps: self.icons.apps(&offered),
        };
        self.offered = offered;
        listed
    }

    pub(crate) fn place(&mut self, fit: &WindowFit) -> Vec<VehicleScreenFailure> {
        let Places {
            projected,
            activities,
        } = self.build_places(fit);
        self.fit = Some(fit.clone());
        let mut failures = Vec::new();
        if let Some(windows) = &mut self.projected {
            let placed = windows.place(&mut self.streams, projected);
            failures.extend(placed.into_iter().map(VehicleScreenFailure::HostedWindow));
        }
        if let Some(windows) = &mut self.activities {
            let placed = windows.place(&mut self.streams, activities);
            failures.extend(placed.into_iter().map(VehicleScreenFailure::ActivityWindow));
        }
        failures
    }

    pub(crate) fn show_theme(&mut self, theme: &VehicleTheme) -> Vec<VehicleScreenFailure> {
        let screen = ScreenValues {
            appearance: appearance_of(theme),
            accent: accent_of(theme),
            ..(*self.screen).clone()
        };
        if screen == *self.screen {
            return Vec::new();
        }
        self.screen = Rc::new(screen);
        match self.fit.clone() {
            Some(fit) => self.place(&fit),
            None => Vec::new(),
        }
    }

    pub(crate) fn wake(&mut self, window: WindowKey) {
        self.streams.wake(window);
    }

    pub(crate) fn latch(&mut self) -> Result<LatchedWindows, RunEnded> {
        self.streams.latch()
    }

    pub(crate) fn touch(
        &mut self,
        window: &WindowKey,
        touch: WindowTouch,
    ) -> Option<VehicleScreenFailure> {
        let at = match monotonic_now() {
            Ok(at) => at,
            Err(error) => return Some(VehicleScreenFailure::WindowTouchTime(error)),
        };
        match WindowHost::of(window)? {
            WindowHost::Projected(_) => {
                let touched = self.projected.as_mut()?.touch(window, touch, at);
                touched.err().map(VehicleScreenFailure::HostedWindow)
            }
            WindowHost::Activity(_) => {
                let touched = self.activities.as_mut()?.touch(window, touch, at);
                touched.err().map(VehicleScreenFailure::ActivityWindow)
            }
        }
    }

    pub(crate) fn back(&mut self, window: &WindowKey) -> Option<VehicleScreenFailure> {
        match WindowHost::of(window)? {
            WindowHost::Projected(_) => {
                let passed = self.projected.as_mut()?.back(window);
                passed.err().map(VehicleScreenFailure::HostedWindow)
            }
            WindowHost::Activity(_) => {
                let passed = self.activities.as_mut()?.back(window);
                passed.err().map(VehicleScreenFailure::ActivityWindow)
            }
        }
    }

    pub(crate) fn activity_ended(&mut self, emptied: DisplayEmptied) -> Option<ActivityName> {
        let activities = self.activities.as_mut()?.apps_mut();
        (activities.emptied(emptied)).map(|window| window.activity().clone())
    }

    pub(crate) fn activity_foregrounded(
        &self,
        foregrounded: DisplayActivityForegrounded,
    ) -> Option<(ActivityName, String)> {
        let activities = self.activities.as_ref()?.apps();
        (activities.foregrounded(foregrounded))
            .map(|(activity, top_package)| (activity.clone(), top_package))
    }

    pub(crate) fn discard_parked_activity(
        &mut self,
        activity: &ActivityName,
    ) -> Option<VehicleScreenFailure> {
        let activities = self.activities.as_mut()?.apps_mut();
        activities
            .discard_parked(activity)
            .err()
            .map(VehicleScreenFailure::ParkedActivityClose)
    }

    pub(crate) fn field_shown(
        &self,
        report: FieldReport,
    ) -> Option<(WindowKey, Option<ShownField>)> {
        let activities = self.activities.as_ref()?;
        let (window, field) = activities.apps().shown_field(report)?;
        Some((activities.key_of(window)?.clone(), field))
    }

    pub(crate) fn edit_field(
        &self,
        window: &WindowKey,
        field: FieldId,
        request: FieldRequest,
    ) -> Option<VehicleScreenFailure> {
        match WindowHost::of(window)? {
            WindowHost::Projected(projected) => {
                let open = self.offered.window_of(&projected)?;
                let edited = self
                    .projected
                    .as_ref()?
                    .apps()
                    .edit_text(&open, field, request);
                edited.err().map(VehicleScreenFailure::ProjectedTextField)
            }
            WindowHost::Activity(_) => {
                let activities = self.activities.as_ref()?;
                let open = activities.window_of(window)?;
                let edited = activities.apps().edit_field(open, field, request);
                edited.err().map(VehicleScreenFailure::ActivityTextField)
            }
        }
    }

    pub(crate) fn close(mut self) -> Vec<VehicleScreenFailure> {
        let mut failures = Vec::new();
        if let Some(windows) = &mut self.projected {
            let closed = windows.close_all(&mut self.streams);
            failures.extend(closed.into_iter().map(VehicleScreenFailure::HostedWindow));
        }
        if let Some(windows) = &mut self.activities {
            let closed = windows.close_all(&mut self.streams);
            failures.extend(closed.into_iter().map(VehicleScreenFailure::ActivityWindow));
        }
        failures
    }

    fn build_places(&self, fit: &WindowFit) -> Places {
        let mut places = Places {
            projected: Vec::new(),
            activities: Vec::new(),
        };
        for (frame, host) in
            (fit.frames.iter()).filter_map(|frame| Some((frame, WindowHost::of(&frame.window)?)))
        {
            match host {
                WindowHost::Projected(window) => {
                    if let Some(window) = self.offered.window_of(&window) {
                        places.projected.push(self.place_of(frame, fit, window));
                    }
                }
                WindowHost::Activity(window) => {
                    places.activities.push(self.place_of(frame, fit, window));
                }
            }
        }
        places
    }

    fn place_of<W>(
        &self,
        frame: &HostedWindowFrame,
        fit: &WindowFit,
        window: W,
    ) -> WindowPlace<WindowKey, W> {
        WindowPlace {
            key: frame.window.clone(),
            window,
            role: frame.role.clone(),
            values: WindowValues {
                size: frame.frame.pixels,
                density_dpi: fit.density_dpi,
                insets: frame.insets.clone(),
                screen: Rc::clone(&self.screen),
            },
            shown: frame.shown,
        }
    }
}

pub(crate) fn screen_values(facts: &ContextFacts, theme: &VehicleTheme) -> ScreenValues {
    ScreenValues {
        font_scale: facts.font_scale.factor(),
        locale: Some(facts.locale.id.clone()),
        layout_direction: facts.layout_direction,
        appearance: appearance_of(theme),
        accent: accent_of(theme),
        reduce_motion: facts.reduces_motion(),
    }
}

fn appearance_of(theme: &VehicleTheme) -> Appearance {
    match theme.color_scheme() {
        ColorScheme::Light => Appearance::Light,
        ColorScheme::Dark => Appearance::Dark,
    }
}

fn accent_of(theme: &VehicleTheme) -> Argb {
    Argb(theme.colors.primary.to_argb8())
}
