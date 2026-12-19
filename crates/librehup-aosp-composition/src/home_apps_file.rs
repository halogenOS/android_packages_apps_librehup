// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use librehup_shell_model::{
    ActivityName, HomeApp, HomeApps, HostedApp, IncludedAppKey, ProviderId, RememberedHomeApps,
};
use librehup_templated_apps::TemplatedAppId;
use librehup_vehicle_apps::HomeAppsChoice;
use serde::{Deserialize, Serialize};

use crate::file_keeper::{Kept, Saver};
use crate::private_file::PrivateFile;
#[cfg(target_os = "android")]
use crate::storage::StorageError;

#[cfg(test)]
mod tests;

pub(crate) struct HomeAppsFile(PrivateFile);

pub(crate) struct LoadedHomeApps {
    pub(crate) home_apps: HomeApps<HomeApp>,
    pub(crate) failures: Vec<HomeAppsFailure>,
    pub(crate) saver: HomeAppsSaver,
}

impl HomeAppsFile {
    #[cfg(target_os = "android")]
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("home-apps").map(Self)
    }

    pub(crate) fn load(self) -> LoadedHomeApps {
        let stored = match self.0.read() {
            Ok(Some(text)) => toml::from_str(&text).map_err(HomeAppsFailure::Malformed),
            Ok(None) => Ok(StoredHomeApps::default()),
            Err(error) => Err(HomeAppsFailure::Read(error)),
        };
        let unread = stored.is_err();
        let ReadHomeApps {
            remembered,
            failures,
        } = match stored {
            Ok(stored) => ReadHomeApps::from(stored),
            Err(failure) => ReadHomeApps {
                remembered: HomeApps::new(),
                failures: vec![failure],
            },
        };
        LoadedHomeApps {
            home_apps: remembered,
            failures,
            saver: HomeAppsSaver {
                file: self.0,
                unread,
            },
        }
    }
}

pub(crate) fn home_apps_choice(kept: Kept<HomeApps<HomeApp>>) -> HomeAppsChoice {
    let apps = kept.current();
    HomeAppsChoice::new(apps, move |apps| kept.keep(apps))
}

pub(crate) struct HomeAppsSaver {
    file: PrivateFile,
    unread: bool,
}

impl Saver for HomeAppsSaver {
    type Value = HomeApps<HomeApp>;
    type Failure = HomeAppsFailure;

    fn save(&mut self, apps: &HomeApps<HomeApp>) -> Result<(), HomeAppsFailure> {
        if self.unread {
            return Err(HomeAppsFailure::SaveRefused);
        }
        let text = toml::to_string(&StoredHomeApps::from(apps)).map_err(HomeAppsFailure::Encode)?;
        self.file.replace(&text).map_err(HomeAppsFailure::Write)
    }

    fn stopped() -> HomeAppsFailure {
        HomeAppsFailure::SavingStopped
    }
}

struct ReadHomeApps {
    remembered: HomeApps<HomeApp>,
    failures: Vec<HomeAppsFailure>,
}

#[derive(Deserialize, Serialize)]
struct StoredHomeApps<App> {
    #[serde(default)]
    hidden: bool,
    active: Option<App>,
    #[serde(default = "Vec::new")]
    app: Vec<App>,
    #[serde(default = "Vec::new")]
    removed: Vec<App>,
}

impl<App> Default for StoredHomeApps<App> {
    fn default() -> Self {
        Self {
            hidden: false,
            active: None,
            app: Vec::new(),
            removed: Vec::new(),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum StoredApp {
    Projected {
        provider: StoredName,
    },
    Activity {
        package: StoredName,
        class: StoredName,
    },
    TemplatedApp {
        package: StoredName,
        service: StoredName,
    },
    Included {
        key: StoredName,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(try_from = "String")]
struct StoredName(String);

impl TryFrom<String> for StoredName {
    type Error = EmptyName;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        if name.is_empty() {
            Err(EmptyName)
        } else {
            Ok(Self(name))
        }
    }
}

#[derive(Debug)]
struct EmptyName;

impl Display for EmptyName {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the name is empty")
    }
}

impl From<&HomeApp> for StoredApp {
    fn from(app: &HomeApp) -> Self {
        match app {
            HomeApp::Hosted(HostedApp::Projected(provider)) => Self::Projected {
                provider: StoredName(provider.as_str().to_owned()),
            },
            HomeApp::Hosted(HostedApp::Activity(activity)) => Self::Activity {
                package: StoredName(activity.package().to_owned()),
                class: StoredName(activity.class().to_owned()),
            },
            HomeApp::Hosted(HostedApp::TemplatedApp(app)) => Self::TemplatedApp {
                package: StoredName(app.package().to_owned()),
                service: StoredName(app.service().to_owned()),
            },
            HomeApp::Included(key) => Self::Included {
                key: StoredName(key.as_str().to_owned()),
            },
        }
    }
}

impl From<StoredApp> for HomeApp {
    fn from(stored: StoredApp) -> Self {
        match stored {
            StoredApp::Projected { provider } => {
                Self::Hosted(HostedApp::Projected(ProviderId::new(provider.0)))
            }
            StoredApp::Activity { package, class } => {
                Self::Hosted(HostedApp::Activity(ActivityName::new(package.0, class.0)))
            }
            StoredApp::TemplatedApp { package, service } => Self::Hosted(HostedApp::TemplatedApp(
                TemplatedAppId::new(package.0, service.0),
            )),
            StoredApp::Included { key } => Self::Included(IncludedAppKey::new(key.0)),
        }
    }
}

impl From<&HomeApps<HomeApp>> for StoredHomeApps<StoredApp> {
    fn from(apps: &HomeApps<HomeApp>) -> Self {
        Self {
            hidden: apps.is_hidden(),
            active: apps.active().map(StoredApp::from),
            app: apps.listed().iter().map(StoredApp::from).collect(),
            removed: apps.removed().iter().map(StoredApp::from).collect(),
        }
    }
}

impl From<StoredHomeApps<toml::Value>> for ReadHomeApps {
    fn from(stored: StoredHomeApps<toml::Value>) -> Self {
        let mut failures = Vec::new();
        let mut read_app = |value: toml::Value| match value.try_into::<StoredApp>() {
            Ok(app) => Some(HomeApp::from(app)),
            Err(error) => {
                failures.push(HomeAppsFailure::Malformed(error));
                None
            }
        };
        let listed = (stored.app.into_iter()).filter_map(&mut read_app).collect();
        let removed = (stored.removed.into_iter())
            .filter_map(&mut read_app)
            .collect();
        let active = stored.active.and_then(&mut read_app);
        let remembered = HomeApps::restored(RememberedHomeApps {
            listed,
            removed,
            active,
            hidden: stored.hidden,
        });
        Self {
            remembered,
            failures,
        }
    }
}

#[derive(Debug)]
pub enum HomeAppsFailure {
    Read(io::Error),
    Malformed(toml::de::Error),
    Encode(toml::ser::Error),
    Write(io::Error),
    SaveRefused,
    SavingStopped,
}

impl Display for HomeAppsFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "Failed to read saved home apps",
            Self::Malformed(_) => "Saved home apps file is invalid",
            Self::Encode(_) => "Failed to encode home apps",
            Self::Write(_) => "Failed to save home apps",
            Self::SaveRefused => {
                "Cannot save home apps without replacing the saved home apps that could not be read"
            }
            Self::SavingStopped => "Saving home apps stopped",
        })
    }
}

impl StdError for HomeAppsFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed(error) => Some(error),
            Self::Encode(error) => Some(error),
            Self::SaveRefused | Self::SavingStopped => None,
        }
    }
}
