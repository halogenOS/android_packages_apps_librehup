// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod entries;
mod maps;
mod platform;

pub use entries::{HostedTemplatedAppChange, TemplatedAppEntryError, observe};
pub use maps::{
    LatchedMaps, MapStreamError, MapSurfaceCause, MapSurfaceError, ShownMap, TemplatedAppMaps,
};
pub use platform::{
    PlatformTemplatedApps, TemplatedAppsError, TemplatedAppsGlue, TemplatedAppsHostId,
    TemplatedAppsLink,
};
