// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{Display, Formatter};

use crate::{
    Alert, AlertId, MapViewport, QuotaError, Screen, ScreenId, SessionState, Suggestion, Template,
    TemplateTask, TemplatedApp, TemplatedAppId, Toast, Trip,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenUpdate {
    pub id: ScreenId,
    pub stack_depth: u8,
    pub template: Template,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TemplatedAppCatalog {
    apps: Vec<TemplatedApp>,
    tasks: BTreeMap<TemplatedAppId, TemplateTask>,
}

impl TemplatedAppCatalog {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            apps: Vec::new(),
            tasks: BTreeMap::new(),
        }
    }

    pub fn add(&mut self, app: TemplatedApp) {
        match self.apps.iter_mut().find(|known| known.id == app.id) {
            Some(known) => *known = app,
            None => self.apps.push(app),
        }
    }

    pub fn remove(&mut self, id: &TemplatedAppId) {
        self.apps.retain(|app| app.id != *id);
        self.tasks.retain(|tasked, _| tasked != id);
    }

    #[must_use]
    pub fn app(&self, id: &TemplatedAppId) -> Option<&TemplatedApp> {
        self.apps.iter().find(|app| app.id == *id)
    }

    pub fn apps(&self) -> impl Iterator<Item = &TemplatedApp> {
        self.apps.iter()
    }

    pub fn launcher_apps(&self) -> impl Iterator<Item = &TemplatedApp> {
        self.apps.iter().filter(|app| app.is_launcher_visible())
    }

    pub fn home_apps(&self) -> impl Iterator<Item = &TemplatedApp> {
        self.apps.iter().filter(|app| app.can_be_home())
    }

    #[must_use]
    pub fn navigating(&self) -> Option<&TemplatedApp> {
        self.apps.iter().find(|app| app.is_navigating())
    }

    pub fn suggestions(&self) -> impl Iterator<Item = (&TemplatedApp, &Suggestion)> {
        (self.apps.iter())
            .filter(|app| app.is_launcher_visible())
            .flat_map(|app| {
                app.suggestions
                    .iter()
                    .map(move |suggestion| (app, suggestion))
            })
    }

    /// # Errors
    /// Returns an error when the app is not in the catalog.
    pub fn set_session(
        &mut self,
        id: &TemplatedAppId,
        session: SessionState,
    ) -> Result<(), CatalogError> {
        let app = self.app_mut(id)?;
        app.session = session;
        if !session.is_launcher_visible() {
            app.screen = None;
            app.map = None;
            app.trip = None;
            app.alert = None;
            app.toast = None;
            app.suggestions.clear();
            self.tasks.retain(|tasked, _| tasked != id);
        }
        Ok(())
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn restart_task(&mut self, id: &TemplatedAppId) -> Result<(), CatalogError> {
        self.require_hosted(id)?;
        self.tasks.entry(id.clone()).or_default().restart();
        Ok(())
    }

    /// # Errors
    /// Returns an error when the app is not hosted or the template breaks the quota, after which
    /// the host closes the app.
    pub fn show(&mut self, id: &TemplatedAppId, update: ScreenUpdate) -> Result<u8, CatalogError> {
        let app = hosted_in(&mut self.apps, id)?;
        let task = self.tasks.entry(id.clone()).or_default();
        let shown = app.screen.as_ref().map(|screen| &screen.template);
        let step = (task.take(shown, &update.id, &update.template))
            .map_err(|refused| CatalogError::Quota(id.clone(), refused))?;
        app.screen = Some(Screen {
            id: update.id,
            step,
            stack_depth: update.stack_depth,
            template: update.template,
        });
        Ok(step)
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn start_navigation(
        &mut self,
        id: &TemplatedAppId,
    ) -> Result<Option<TemplatedAppId>, CatalogError> {
        self.require_hosted(id)?;
        let stopped = (self.apps.iter_mut())
            .find(|app| app.id != *id && app.is_navigating())
            .map(|app| {
                app.trip = None;
                app.id.clone()
            });
        let app = self.hosted_mut(id)?;
        if app.trip.is_none() {
            app.trip = Some(Trip::loading());
        }
        Ok(stopped)
    }

    /// # Errors
    /// Returns an error when the app is not hosted or does not guide.
    pub fn update_trip(&mut self, id: &TemplatedAppId, trip: Trip) -> Result<(), CatalogError> {
        let app = self.hosted_mut(id)?;
        match &mut app.trip {
            Some(guiding) => {
                *guiding = trip;
                Ok(())
            }
            None => Err(CatalogError::NotNavigating(id.clone())),
        }
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn end_navigation(&mut self, id: &TemplatedAppId) -> Result<(), CatalogError> {
        self.hosted_mut(id)?.trip = None;
        Ok(())
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn show_alert(&mut self, id: &TemplatedAppId, alert: Alert) -> Result<(), CatalogError> {
        self.hosted_mut(id)?.alert = Some(alert);
        Ok(())
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn dismiss_alert(
        &mut self,
        id: &TemplatedAppId,
        alert: AlertId,
    ) -> Result<bool, CatalogError> {
        let app = self.hosted_mut(id)?;
        let shown = app.alert.as_ref().is_some_and(|shown| shown.id == alert);
        if shown {
            app.alert = None;
        }
        Ok(shown)
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn show_toast(&mut self, id: &TemplatedAppId, toast: Toast) -> Result<(), CatalogError> {
        self.hosted_mut(id)?.toast = Some(toast);
        Ok(())
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn clear_toast(&mut self, id: &TemplatedAppId) -> Result<(), CatalogError> {
        self.hosted_mut(id)?.toast = None;
        Ok(())
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn set_suggestions(
        &mut self,
        id: &TemplatedAppId,
        suggestions: Vec<Suggestion>,
    ) -> Result<(), CatalogError> {
        self.hosted_mut(id)?.suggestions = suggestions;
        Ok(())
    }

    /// # Errors
    /// Returns an error when the app is not hosted.
    pub fn set_map(
        &mut self,
        id: &TemplatedAppId,
        map: Option<MapViewport>,
    ) -> Result<(), CatalogError> {
        self.hosted_mut(id)?.map = map;
        Ok(())
    }

    fn app_mut(&mut self, id: &TemplatedAppId) -> Result<&mut TemplatedApp, CatalogError> {
        (self.apps.iter_mut())
            .find(|app| app.id == *id)
            .ok_or_else(|| CatalogError::UnknownApp(id.clone()))
    }

    fn hosted_mut(&mut self, id: &TemplatedAppId) -> Result<&mut TemplatedApp, CatalogError> {
        hosted_in(&mut self.apps, id)
    }

    fn require_hosted(&self, id: &TemplatedAppId) -> Result<(), CatalogError> {
        match self.app(id) {
            Some(app) if app.is_launcher_visible() => Ok(()),
            Some(_) => Err(CatalogError::NotHosted(id.clone())),
            None => Err(CatalogError::UnknownApp(id.clone())),
        }
    }
}

fn hosted_in<'a>(
    apps: &'a mut [TemplatedApp],
    id: &TemplatedAppId,
) -> Result<&'a mut TemplatedApp, CatalogError> {
    let app = (apps.iter_mut())
        .find(|app| app.id == *id)
        .ok_or_else(|| CatalogError::UnknownApp(id.clone()))?;
    if app.is_launcher_visible() {
        Ok(app)
    } else {
        Err(CatalogError::NotHosted(id.clone()))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogError {
    UnknownApp(TemplatedAppId),
    NotHosted(TemplatedAppId),
    NotNavigating(TemplatedAppId),
    Quota(TemplatedAppId, QuotaError),
}

impl Display for CatalogError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownApp(id) => write!(formatter, "the templated app {id} is not known"),
            Self::NotHosted(id) => write!(formatter, "the templated app {id} is not hosted"),
            Self::NotNavigating(id) => {
                write!(
                    formatter,
                    "the templated app {id} sent a trip while it does not navigate"
                )
            }
            Self::Quota(id, _) => {
                write!(formatter, "the templated app {id} broke the template quota")
            }
        }
    }
}

impl Error for CatalogError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Quota(_, refused) => Some(refused),
            Self::UnknownApp(_) | Self::NotHosted(_) | Self::NotNavigating(_) => None,
        }
    }
}
