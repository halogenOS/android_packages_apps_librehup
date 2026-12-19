// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use jni::sys::jint;
use lavashell_aosp::{AospHost, RunEnded};
use lavashell_core::prelude::{PixelSize, StreamImage};
use librehup_card_surfaces::{
    FenceWaiterError, LatchedWindows, WindowStreamError, WindowStreams, WindowSurfaceError,
};
use librehup_hosted_windows::WindowSurfaces;
use librehup_shell_model::{HostedApp, ShellWindow};
use librehup_templated_apps::{MapViewport, TemplatedAppId};

use crate::SessionToken;
use crate::aosp::platform::{TemplatedAppsError, TemplatedAppsLink};

pub struct TemplatedAppMaps {
    streams: WindowStreams,
    glue: TemplatedAppsLink,
    shown: BTreeMap<TemplatedAppId, ShownMap>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShownMap {
    pub session: SessionToken,
    pub viewport: MapViewport,
}

pub struct LatchedMaps {
    pub frames: Vec<(TemplatedAppId, Option<StreamImage>)>,
    pub failures: Vec<MapStreamError>,
}

impl TemplatedAppMaps {
    /// # Errors
    /// Returns an error when the background fence waiter cannot be started.
    pub fn new(
        apps: TemplatedAppsLink,
        host: AospHost,
        on_frame: impl Fn(&ShellWindow<HostedApp>) + Send + Sync + 'static,
    ) -> Result<Self, FenceWaiterError> {
        Ok(Self {
            streams: WindowStreams::new(host, on_frame)?,
            glue: apps,
            shown: BTreeMap::new(),
        })
    }

    #[must_use]
    pub const fn shows(window: &ShellWindow<HostedApp>) -> bool {
        matches!(window, ShellWindow::Home(HostedApp::TemplatedApp(_)))
    }

    pub fn wake(&mut self, window: ShellWindow<HostedApp>) {
        self.streams.wake(window);
    }

    pub fn show(
        &mut self,
        wanted: &BTreeMap<TemplatedAppId, SessionToken>,
        viewport: MapViewport,
    ) -> (
        Vec<(TemplatedAppId, Option<MapViewport>)>,
        Vec<MapSurfaceError>,
    ) {
        let mut changed = Vec::new();
        let mut failures = Vec::new();
        let ended: Vec<TemplatedAppId> = (self.shown.keys())
            .filter(|app| !wanted.contains_key(*app))
            .cloned()
            .collect();
        for app in ended {
            failures.extend(self.hide(&app).err());
            changed.push((app, None));
        }
        for (app, session) in wanted {
            let map = ShownMap {
                session: *session,
                viewport,
            };
            if self.shown.get(app) == Some(&map) {
                continue;
            }
            if self.hand(app, map, &mut failures) {
                self.shown.extend([(app.clone(), map)]);
                changed.push((app.clone(), Some(viewport)));
            } else if self.shown.remove(app).is_some() {
                changed.push((app.clone(), None));
            }
        }
        (changed, failures)
    }

    /// # Errors
    /// Returns an error when the run that has the streams has ended.
    pub fn latch(&mut self) -> Result<LatchedMaps, RunEnded> {
        let LatchedWindows { frames, failures } = self.streams.latch()?;
        Ok(LatchedMaps {
            frames: (frames.into_iter())
                .filter_map(|(window, frame)| Some((app_of(window)?, frame)))
                .collect(),
            failures: failures.into_iter().map(MapStreamError).collect(),
        })
    }

    #[must_use]
    pub fn close(mut self) -> Vec<MapSurfaceError> {
        let shown: Vec<TemplatedAppId> = self.shown.keys().cloned().collect();
        (shown.iter())
            .filter_map(|app| self.hide(app).err())
            .collect()
    }

    fn hand(
        &mut self,
        app: &TemplatedAppId,
        map: ShownMap,
        failures: &mut Vec<MapSurfaceError>,
    ) -> bool {
        let failed = |cause| MapSurfaceError {
            app: app.clone(),
            cause,
        };
        let java_int = |value: u32| jint::try_from(value).map_err(MapSurfaceCause::Size);
        let sizes = (java_int(map.viewport.width))
            .and_then(|width| Ok((width, java_int(map.viewport.height)?)))
            .and_then(|(width, height)| Ok((width, height, java_int(map.viewport.dpi)?)));
        let (width, height, dpi) = match sizes {
            Ok(sizes) => sizes,
            Err(cause) => {
                failures.push(failed(cause));
                return false;
            }
        };
        let window = window_of(app);
        let pixels = PixelSize::new(map.viewport.width, map.viewport.height);
        let surface = match self.streams.surface(&window, pixels) {
            Ok(surface) => surface,
            Err(error) => {
                failures.push(failed(MapSurfaceCause::Surface(Box::new(error))));
                return false;
            }
        };
        let session = map.session.get();
        let handed =
            (self.glue).call(|env, glue| glue.show_map(env, session, &surface, width, height, dpi));
        let Err(error) = handed else {
            return true;
        };
        failures.push(failed(MapSurfaceCause::Kotlin(Box::new(error))));
        if let Err(error) = self.streams.release(&window) {
            failures.push(failed(MapSurfaceCause::Surface(Box::new(error))));
        }
        false
    }

    fn hide(&mut self, app: &TemplatedAppId) -> Result<(), MapSurfaceError> {
        let Some(shown) = self.shown.remove(app) else {
            return Ok(());
        };
        let failed = |cause| MapSurfaceError {
            app: app.clone(),
            cause,
        };
        let session = shown.session.get();
        let hidden = (self.glue).call(|env, glue| glue.hide_map(env, session));
        let released = self.streams.release(&window_of(app));
        hidden.map_err(|error| failed(MapSurfaceCause::Kotlin(Box::new(error))))?;
        released.map_err(|error| failed(MapSurfaceCause::Surface(Box::new(error))))
    }
}

fn window_of(app: &TemplatedAppId) -> ShellWindow<HostedApp> {
    ShellWindow::Home(HostedApp::TemplatedApp(app.clone()))
}

fn app_of(window: ShellWindow<HostedApp>) -> Option<TemplatedAppId> {
    match window {
        ShellWindow::Home(HostedApp::TemplatedApp(app)) => Some(app),
        ShellWindow::Home(_) | ShellWindow::Card(_) | ShellWindow::Page { .. } => None,
    }
}

#[derive(Debug)]
pub struct MapSurfaceError {
    pub app: TemplatedAppId,
    pub cause: MapSurfaceCause,
}

#[derive(Debug)]
pub enum MapSurfaceCause {
    Surface(Box<WindowSurfaceError>),
    Size(TryFromIntError),
    Kotlin(Box<TemplatedAppsError>),
}

impl Display for MapSurfaceError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        let app = &self.app;
        match self.cause {
            MapSurfaceCause::Surface(_) => {
                write!(
                    formatter,
                    "cannot make the map surface of the templated app {app}"
                )
            }
            MapSurfaceCause::Size(_) => {
                write!(
                    formatter,
                    "the map surface of the templated app {app} does not fit a Java int"
                )
            }
            MapSurfaceCause::Kotlin(_) => {
                write!(
                    formatter,
                    "cannot pass the map surface to the templated app {app}"
                )
            }
        }
    }
}

impl StdError for MapSurfaceError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match &self.cause {
            MapSurfaceCause::Surface(error) => Some(error.as_ref()),
            MapSurfaceCause::Size(error) => Some(error),
            MapSurfaceCause::Kotlin(error) => Some(error.as_ref()),
        }
    }
}

#[derive(Debug)]
pub struct MapStreamError(WindowStreamError);

impl Display for MapStreamError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the stream of the map of a templated app failed")
    }
}

impl StdError for MapStreamError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.0)
    }
}
