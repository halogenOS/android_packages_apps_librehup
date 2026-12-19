// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_screens_settings::shipped_keyboard_layouts;
use librehup_settings_core::{CardsOnHome, Settings};
use librehup_shell_model::{HomeApp, HomeApps};

use crate::VehicleVideoError;
use crate::cards_on_home::{CardsOnHomeFile, CardsOnHomeSaver, LoadedCardsOnHome};
use crate::file_keeper::{FileKeeper, Kept};
use crate::home_apps_file::{HomeAppsFile, HomeAppsSaver, LoadedHomeApps};
use crate::inbox::Inbox;
use crate::settings_file::{LoadedSettings, SettingsFile, SettingsSaver};
use crate::worker::WorkerMessage;

pub(crate) struct SessionFiles {
    settings: FileKeeper<SettingsSaver>,
    home_apps: FileKeeper<HomeAppsSaver>,
    cards_on_home: FileKeeper<CardsOnHomeSaver>,
}

pub(crate) struct KeptFiles {
    pub(crate) settings: Kept<Settings>,
    pub(crate) home_apps: Kept<HomeApps<HomeApp>>,
    pub(crate) cards_on_home: Kept<CardsOnHome>,
}

impl SessionFiles {
    pub(crate) fn open(worker: &Inbox<WorkerMessage>) -> Result<Self, VehicleVideoError> {
        Ok(Self {
            settings: keep_settings(worker)?,
            home_apps: keep_home_apps(worker)?,
            cards_on_home: keep_cards_on_home(worker)?,
        })
    }

    pub(crate) fn kept(&self) -> KeptFiles {
        KeptFiles {
            settings: self.settings.kept(),
            home_apps: self.home_apps.kept(),
            cards_on_home: self.cards_on_home.kept(),
        }
    }
}

fn keep_settings(
    worker: &Inbox<WorkerMessage>,
) -> Result<FileKeeper<SettingsSaver>, VehicleVideoError> {
    let file = SettingsFile::locate().map_err(VehicleVideoError::LocateSettings)?;
    let LoadedSettings {
        settings,
        failures,
        saver,
    } = file
        .load(shipped_keyboard_layouts())
        .map_err(VehicleVideoError::KeyboardLayouts)?;
    for failure in failures {
        worker.post(WorkerMessage::SettingsFailed(failure));
    }
    let report = worker.poster(WorkerMessage::SettingsFailed);
    FileKeeper::start("settings", settings, saver, report)
        .map_err(VehicleVideoError::StartSettingsSaving)
}

fn keep_home_apps(
    worker: &Inbox<WorkerMessage>,
) -> Result<FileKeeper<HomeAppsSaver>, VehicleVideoError> {
    let file = HomeAppsFile::locate().map_err(VehicleVideoError::LocateHomeApps)?;
    let LoadedHomeApps {
        home_apps,
        failures,
        saver,
    } = file.load();
    for failure in failures {
        worker.post(WorkerMessage::HomeAppsFailed(failure));
    }
    let report = worker.poster(WorkerMessage::HomeAppsFailed);
    FileKeeper::start("home-apps", home_apps, saver, report)
        .map_err(VehicleVideoError::StartHomeAppsSaving)
}

fn keep_cards_on_home(
    worker: &Inbox<WorkerMessage>,
) -> Result<FileKeeper<CardsOnHomeSaver>, VehicleVideoError> {
    let file = CardsOnHomeFile::locate().map_err(VehicleVideoError::LocateCardsOnHome)?;
    let LoadedCardsOnHome {
        cards,
        failure,
        saver,
    } = file.load();
    if let Some(failure) = failure {
        worker.post(WorkerMessage::CardsOnHomeFailed(failure));
    }
    let report = worker.poster(WorkerMessage::CardsOnHomeFailed);
    FileKeeper::start("cards-on-home", cards, saver, report)
        .map_err(VehicleVideoError::StartCardsOnHomeSaving)
}
