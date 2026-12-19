// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::Arc;

use lavashell_core::prelude::Image;
use librehup_aosp_host::ApplicationError;
use librehup_aosp_permissions::current_abilities;
use librehup_aosppriv_hosted_activities::{
    ActivityIcon, ListedActivity, ListingError, launchable_activities,
};
use librehup_screens_launcher::LaunchableActivity;

#[derive(Clone)]
pub(crate) struct ActivityHosting {
    listed: Vec<ListedActivity>,
}

impl ActivityHosting {
    pub(crate) fn read() -> Result<Option<Self>, ActivityHostingFailure> {
        let abilities = current_abilities().map_err(ActivityHostingFailure::Abilities)?;
        if !abilities.hosted_display {
            return Ok(None);
        }
        let listed = launchable_activities().map_err(ActivityHostingFailure::List)?;
        Ok(Some(Self { listed }))
    }

    pub(crate) fn launchable(&self) -> Vec<LaunchableActivity> {
        (self.listed.iter())
            .map(|listed| LaunchableActivity {
                name: listed.name.clone(),
                label: listed.label.clone(),
                icon: listed.icon.as_ref().map(icon_image),
            })
            .collect()
    }
}

fn icon_image(icon: &ActivityIcon) -> Image {
    Image::encoded(Arc::clone(&icon.png), icon.width.get(), icon.height.get())
}

#[derive(Debug)]
pub enum ActivityHostingFailure {
    Abilities(ApplicationError<jni::errors::Error>),
    List(ListingError),
}

impl Display for ActivityHostingFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Abilities(_) => "cannot read whether this install may host any app",
            Self::List(_) => "cannot list the apps to host on the vehicle screen",
        })
    }
}

impl StdError for ActivityHostingFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Abilities(error) => Some(error),
            Self::List(error) => Some(error),
        }
    }
}
