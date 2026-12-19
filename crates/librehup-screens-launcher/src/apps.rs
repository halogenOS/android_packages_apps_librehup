// SPDX-License-Identifier: GPL-3.0-only
use librehup_shell_model::IncludedAppKey;
use librehup_vehicle_apps::VehicleApp;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AppId(usize);

impl AppId {
    pub(crate) const fn place(self) -> usize {
        self.0
    }
}

pub struct Apps(Vec<VehicleApp>);

impl Apps {
    #[must_use]
    pub fn new(mut apps: Vec<VehicleApp>) -> Self {
        apps.sort_by_key(|app| app.name);
        Self(apps)
    }

    #[must_use]
    pub fn get(&self, id: AppId) -> Option<&VehicleApp> {
        self.0.get(id.0)
    }

    pub fn iter(&self) -> impl Iterator<Item = (AppId, &VehicleApp)> {
        self.0
            .iter()
            .enumerate()
            .map(|(place, app)| (AppId(place), app))
    }

    pub fn homes(&self) -> impl Iterator<Item = (AppId, &IncludedAppKey, &VehicleApp)> {
        (self.iter()).filter_map(|(id, app)| app.home.as_ref().map(|key| (id, key, app)))
    }
}
