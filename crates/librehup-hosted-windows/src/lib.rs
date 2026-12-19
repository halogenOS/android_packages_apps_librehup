// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

#[cfg(test)]
mod tests;
mod text_field;
mod touch;
mod values;

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::mem;
use std::time::Duration;

use lavashell_core::prelude::PixelSize;

pub use text_field::{FieldEdit, FieldId, FieldRequest, ShownField, UnhostedEdit};
pub use touch::{Finger, TimedTouch, TouchPhase, WindowTouch};
pub use values::{
    Appearance, Argb, LayoutDirection, ScreenValues, WindowPlace, WindowRole, WindowValues,
};

pub trait WindowSurfaces<K> {
    type Surface;
    type Error;

    /// # Errors
    /// Returns the platform failure that stopped the Surface.
    fn surface(&mut self, key: &K, size: PixelSize) -> Result<Self::Surface, Self::Error>;

    /// # Errors
    /// Returns the platform failure that kept the Surface from being released.
    fn release(&mut self, key: &K) -> Result<(), Self::Error>;
}

pub trait AppWindows {
    type Window: Clone + Eq;
    type Surface;
    type Error;

    /// # Errors
    /// Returns the platform failure that stopped the call.
    fn call(
        &mut self,
        window: &Self::Window,
        call: WindowCall<'_, Self::Surface>,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum WindowCall<'a, S> {
    Open {
        role: &'a WindowRole,
        surface: &'a S,
        values: &'a WindowValues,
        shown: bool,
    },
    Resize {
        surface: &'a S,
        values: &'a WindowValues,
    },
    Update(&'a WindowValues),
    Show,
    Stop,
    Close,
    Touch(TimedTouch),
    Back,
}

struct OpenWindow<W, S> {
    window: W,
    role: WindowRole,
    surface: S,
    values: WindowValues,
    shown: bool,
    pressed: BTreeMap<Finger, TimedTouch>,
}

pub struct HostedWindows<K, A: AppWindows> {
    apps: A,
    open: BTreeMap<K, OpenWindow<A::Window, A::Surface>>,
}

impl<K: Ord + Clone, A: AppWindows> HostedWindows<K, A> {
    #[must_use]
    pub const fn new(apps: A) -> Self {
        Self {
            apps,
            open: BTreeMap::new(),
        }
    }

    #[must_use]
    pub const fn apps(&self) -> &A {
        &self.apps
    }

    #[must_use]
    pub const fn apps_mut(&mut self) -> &mut A {
        &mut self.apps
    }

    #[must_use]
    pub fn window_of(&self, key: &K) -> Option<&A::Window> {
        self.open.get(key).map(|open| &open.window)
    }

    #[must_use]
    pub fn key_of(&self, window: &A::Window) -> Option<&K> {
        (self.open.iter())
            .find(|(_, open)| open.window == *window)
            .map(|(key, _)| key)
    }

    pub fn place<S: WindowSurfaces<K, Surface = A::Surface>>(
        &mut self,
        surfaces: &mut S,
        placed: Vec<WindowPlace<K, A::Window>>,
    ) -> Vec<HostedWindowError<K, S::Error, A::Error>> {
        let mut failures = Vec::new();
        let (mut earlier, unplaced): (BTreeMap<_, _>, BTreeMap<_, _>) = mem::take(&mut self.open)
            .into_iter()
            .partition(|(key, _)| placed.iter().any(|place| place.key == *key));
        for (key, closed) in unplaced {
            failures.extend(self.close(surfaces, &key, closed));
        }
        for place in placed {
            if self.open.contains_key(&place.key) {
                failures.push(HostedWindowError::PlacedTwice(place.key));
                continue;
            }
            let now_open = match earlier.remove(&place.key) {
                Some(open) if open.window == place.window && open.role == place.role => {
                    self.change(surfaces, open, &place, &mut failures)
                }
                replaced => {
                    if let Some(replaced) = replaced {
                        failures.extend(self.close(surfaces, &place.key, replaced));
                    }
                    self.open(surfaces, &place, &mut failures)
                }
            };
            self.open.extend(now_open.map(|open| (place.key, open)));
        }
        failures
    }

    /// # Errors
    /// Returns the failure of the call.
    pub fn touch<E>(
        &mut self,
        key: &K,
        touch: WindowTouch,
        at: Duration,
    ) -> Result<(), HostedWindowError<K, E, A::Error>> {
        let Some(open) = self.open.get_mut(key) else {
            return Ok(());
        };
        let earlier = open.pressed.get(&touch.finger).copied();
        let Some(timed) = TimedTouch::next(earlier, touch, at) else {
            return Ok(());
        };
        if timed.is_down() {
            *open.pressed.entry(touch.finger).or_insert(timed) = timed;
        } else {
            open.pressed.retain(|finger, _| *finger != touch.finger);
        }
        self.apps
            .call(&open.window, WindowCall::Touch(timed))
            .map_err(|error| HostedWindowError::Call {
                key: key.clone(),
                error,
            })
    }

    /// # Errors
    /// Returns an error when the window is not open, or the failure of the call.
    pub fn back<E>(&mut self, key: &K) -> Result<(), HostedWindowError<K, E, A::Error>> {
        let open = (self.open.get(key)).ok_or_else(|| HostedWindowError::NotOpen(key.clone()))?;
        self.apps
            .call(&open.window, WindowCall::Back)
            .map_err(|error| HostedWindowError::Call {
                key: key.clone(),
                error,
            })
    }

    pub fn close_all<S: WindowSurfaces<K, Surface = A::Surface>>(
        &mut self,
        surfaces: &mut S,
    ) -> Vec<HostedWindowError<K, S::Error, A::Error>> {
        let open = mem::take(&mut self.open);
        (open.into_iter())
            .flat_map(|(key, closed)| self.close(surfaces, &key, closed))
            .collect()
    }

    fn open<S: WindowSurfaces<K, Surface = A::Surface>>(
        &mut self,
        surfaces: &mut S,
        place: &WindowPlace<K, A::Window>,
        failures: &mut Vec<HostedWindowError<K, S::Error, A::Error>>,
    ) -> Option<OpenWindow<A::Window, A::Surface>> {
        let key = &place.key;
        let surface = match surfaces.surface(key, place.values.size) {
            Ok(surface) => surface,
            Err(error) => {
                let key = key.clone();
                failures.push(HostedWindowError::Surface { key, error });
                return None;
            }
        };
        let open = OpenWindow {
            window: place.window.clone(),
            role: place.role.clone(),
            surface,
            values: place.values.clone(),
            shown: place.shown,
            pressed: BTreeMap::new(),
        };
        let call = WindowCall::Open {
            role: &open.role,
            surface: &open.surface,
            values: &open.values,
            shown: open.shown,
        };
        if let Some(failure) = self.call(key, &open.window, call) {
            failures.push(failure);
            failures.extend(release_surface(surfaces, key));
            return None;
        }
        if open.shown {
            failures.extend(self.call(key, &open.window, WindowCall::Show));
        }
        Some(open)
    }

    fn change<S: WindowSurfaces<K, Surface = A::Surface>>(
        &mut self,
        surfaces: &mut S,
        mut open: OpenWindow<A::Window, A::Surface>,
        place: &WindowPlace<K, A::Window>,
        failures: &mut Vec<HostedWindowError<K, S::Error, A::Error>>,
    ) -> Option<OpenWindow<A::Window, A::Surface>> {
        let (key, values) = (&place.key, &place.values);
        let resized =
            open.values.size != values.size || open.values.density_dpi != values.density_dpi;
        if resized {
            match surfaces.surface(key, values.size) {
                Ok(surface) => open.surface = surface,
                Err(error) => {
                    let failed = key.clone();
                    failures.push(HostedWindowError::Surface { key: failed, error });
                    failures.extend(self.close(surfaces, key, open));
                    return None;
                }
            }
            open.values = values.clone();
            let call = WindowCall::Resize {
                surface: &open.surface,
                values: &open.values,
            };
            failures.extend(self.call(key, &open.window, call));
        } else if open.values != *values {
            open.values = values.clone();
            let call = WindowCall::Update(&open.values);
            failures.extend(self.call(key, &open.window, call));
        }
        if open.shown != place.shown {
            open.shown = place.shown;
            let call = if place.shown {
                WindowCall::Show
            } else {
                failures.extend(self.cancel_touches(key, &mut open));
                WindowCall::Stop
            };
            failures.extend(self.call(key, &open.window, call));
        }
        Some(open)
    }

    fn close<S: WindowSurfaces<K, Surface = A::Surface>>(
        &mut self,
        surfaces: &mut S,
        key: &K,
        mut closed: OpenWindow<A::Window, A::Surface>,
    ) -> impl Iterator<Item = HostedWindowError<K, S::Error, A::Error>> + use<K, S, A> {
        let cancelled = self.cancel_touches(key, &mut closed);
        let failure = self.call(key, &closed.window, WindowCall::Close);
        let released = release_surface(surfaces, key);
        cancelled.into_iter().chain(failure).chain(released)
    }

    fn cancel_touches<E>(
        &mut self,
        key: &K,
        open: &mut OpenWindow<A::Window, A::Surface>,
    ) -> Vec<HostedWindowError<K, E, A::Error>> {
        (mem::take(&mut open.pressed).into_values())
            .filter_map(|pressed| {
                let cancelled = WindowCall::Touch(pressed.cancelled());
                self.call(key, &open.window, cancelled)
            })
            .collect()
    }

    fn call<E>(
        &mut self,
        key: &K,
        window: &A::Window,
        call: WindowCall<'_, A::Surface>,
    ) -> Option<HostedWindowError<K, E, A::Error>> {
        let error = self.apps.call(window, call).err()?;
        Some(HostedWindowError::Call {
            key: key.clone(),
            error,
        })
    }
}

fn release_surface<K: Clone, S: WindowSurfaces<K>, A>(
    surfaces: &mut S,
    key: &K,
) -> Option<HostedWindowError<K, S::Error, A>> {
    let error = surfaces.release(key).err()?;
    Some(HostedWindowError::Release {
        key: key.clone(),
        error,
    })
}

#[derive(Debug)]
pub enum HostedWindowError<K, S, A> {
    Surface { key: K, error: S },
    Release { key: K, error: S },
    Call { key: K, error: A },
    NotOpen(K),
    PlacedTwice(K),
}

impl<K: Display, S, A> Display for HostedWindowError<K, S, A> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Surface { key, .. } => write!(formatter, "cannot make a Surface for {key}"),
            Self::Release { key, .. } => write!(formatter, "cannot release the Surface of {key}"),
            Self::Call { key, .. } => write!(formatter, "a call to {key} failed"),
            Self::NotOpen(key) => write!(formatter, "{key} is not open"),
            Self::PlacedTwice(key) => write!(formatter, "{key} is placed twice at once"),
        }
    }
}

impl<K: Display + std::fmt::Debug, S: Error + 'static, A: Error + 'static> Error
    for HostedWindowError<K, S, A>
{
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Surface { error, .. } | Self::Release { error, .. } => Some(error),
            Self::Call { error, .. } => Some(error),
            Self::NotOpen(_) | Self::PlacedTwice(_) => None,
        }
    }
}
