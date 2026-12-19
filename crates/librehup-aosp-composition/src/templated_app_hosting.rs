// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use lavashell_core::prelude::Image;
use librehup_aosp_host::ApplicationError;
use librehup_aosp_templated_app_host::{
    HostNotice, PlatformTemplatedApps, SessionToken, TemplatedAppHost, TemplatedAppHostError,
    TemplatedAppsError, TemplatedAppsHostId, TemplatedAppsLink,
};
use librehup_media_core::Picture;
use librehup_projection_api::SessionId;
use librehup_screens_templated_apps::TemplateImages;
use librehup_templated_apps::{ImageKey, TemplatedAppCatalog, TemplatedAppId, VehicleHardwareData};
use librehup_vehicle_data::{
    VehicleDataState, VehicleDataSubscriber, VehicleDataWatch, VehicleReadings,
};

use crate::inbox::Inbox;
use crate::now_playing::image_of;
use crate::worker::{TemplatedAppMessage, WorkerMessage};

type HostFailures = Vec<TemplatedAppHostError<TemplatedAppsError>>;

pub(crate) struct TemplatedAppHosting {
    id: SessionId,
    host_id: TemplatedAppsHostId,
    host: TemplatedAppHost<PlatformTemplatedApps>,
    images: HashMap<ImageKey, (Picture, Image)>,
    vehicle_data: VehicleDataSubscriber,
    _vehicle_data_watch: VehicleDataWatch,
}

pub(crate) struct OpenedTemplatedApps {
    pub(crate) hosting: TemplatedAppHosting,
    pub(crate) link: TemplatedAppsLink,
    pub(crate) failures: HostFailures,
}

#[derive(Clone, PartialEq)]
pub(crate) struct TemplatedAppsShown {
    pub(crate) on_screen: TemplatedAppsOnScreen,
    pub(crate) maps: BTreeMap<TemplatedAppId, SessionToken>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct TemplatedAppsOnScreen {
    pub(crate) catalog: TemplatedAppCatalog,
    pub(crate) images: TemplateImages,
}

impl TemplatedAppsShown {
    pub(crate) fn split(
        shown: Option<Self>,
    ) -> (
        Option<TemplatedAppsOnScreen>,
        BTreeMap<TemplatedAppId, SessionToken>,
    ) {
        shown.map_or_else(
            || (None, BTreeMap::new()),
            |Self { on_screen, maps }| (Some(on_screen), maps),
        )
    }
}

pub(crate) struct TemplatedAppsChange {
    pub(crate) shown: TemplatedAppsShown,
    pub(crate) notices: Vec<HostNotice>,
}

impl TemplatedAppHosting {
    pub(crate) fn open(
        id: SessionId,
        vehicle_data: VehicleDataSubscriber,
        worker: &Inbox<WorkerMessage>,
    ) -> Result<OpenedTemplatedApps, ApplicationError<jni::errors::Error>> {
        let platform = PlatformTemplatedApps::open()?;
        let (host_id, link) = (platform.host(), platform.link());
        let (host, mut failures) = TemplatedAppHost::open(platform);
        let woken = worker.clone();
        let watch = vehicle_data.on_publish(move || {
            let changed = TemplatedAppMessage::VehicleDataChanged(id);
            woken.post(WorkerMessage::TemplatedApps(changed));
        });
        let mut hosting = Self {
            id,
            host_id,
            host,
            images: HashMap::new(),
            vehicle_data,
            _vehicle_data_watch: watch,
        };
        failures.extend(hosting.follow_vehicle_data());
        Ok(OpenedTemplatedApps {
            hosting,
            link,
            failures,
        })
    }

    pub(crate) const fn id(&self) -> SessionId {
        self.id
    }

    pub(crate) const fn host_id(&self) -> TemplatedAppsHostId {
        self.host_id
    }

    pub(crate) const fn host(&mut self) -> &mut TemplatedAppHost<PlatformTemplatedApps> {
        &mut self.host
    }

    pub(crate) fn launcher_app_ids(&self) -> Vec<TemplatedAppId> {
        self.host
            .catalog()
            .launcher_apps()
            .map(|app| app.id.clone())
            .collect()
    }

    #[must_use]
    pub(crate) fn follow_vehicle_data(&mut self) -> HostFailures {
        match self.vehicle_data.changed() {
            Some(VehicleReadings {
                vitals: VehicleDataState::Latest(data),
                ..
            }) => self.host.set_vehicle(VehicleHardwareData::of(&data)),
            Some(VehicleReadings {
                vitals: VehicleDataState::NothingSent,
                ..
            })
            | None => Vec::new(),
        }
    }

    pub(crate) fn take_change(&mut self) -> TemplatedAppsChange {
        let earlier = std::mem::take(&mut self.images);
        self.images = (self.host.images())
            .map(|(key, picture)| {
                let image = match earlier.get(&key) {
                    Some((made_of, image)) if Arc::ptr_eq(made_of.encoded(), picture.encoded()) => {
                        image.clone()
                    }
                    Some(_) | None => image_of(picture),
                };
                (key, (picture.clone(), image))
            })
            .collect();
        let shown = TemplatedAppsShown {
            on_screen: TemplatedAppsOnScreen {
                catalog: self.host.catalog().clone(),
                images: (self.images.iter())
                    .map(|(key, (_, image))| (*key, image.clone()))
                    .collect(),
            },
            maps: (self.host.maps())
                .map(|(app, session)| (app.clone(), session))
                .collect(),
        };
        TemplatedAppsChange {
            shown,
            notices: self.host.take_notices(),
        }
    }

    #[must_use]
    pub(crate) fn close(self) -> HostFailures {
        self.host.close()
    }
}
