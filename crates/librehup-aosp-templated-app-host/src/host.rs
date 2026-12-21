// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod error;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::mem;

use librehup_media_core::Picture;
use librehup_templated_apps::{
    CatalogError, ImageKey, MapViewport, SessionState, TemplatedApp, TemplatedAppCatalog,
    TemplatedAppId, TemplatedAppInteraction, TemplatedAppKind, VehicleDisplay, VehicleHardwareData,
};

pub use error::{PlatformCall, TemplatedAppHostError};

use crate::change::SessionTokens;
use crate::{
    ListedTemplatedApp, SessionEnd, SessionToken, StartAnswer, StartKind, StartRequestId,
    TemplatedAppChange, TemplatedAppPlatform,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HostNotice {
    OpenApp(TemplatedAppId),
    EndApp(TemplatedAppId),
}

pub struct TemplatedAppHost<P: TemplatedAppPlatform> {
    platform: P,
    catalog: TemplatedAppCatalog,
    links: BTreeMap<TemplatedAppId, Link>,
    images: HashMap<ImageKey, Picture>,
    tokens: SessionTokens,
    shown: BTreeSet<TemplatedAppId>,
    maps: BTreeSet<TemplatedAppId>,
    vehicle: Option<VehicleHardwareData>,
    display: Option<VehicleDisplay>,
    notices: Vec<HostNotice>,
    failures: Vec<TemplatedAppHostError<P::Error>>,
}

enum Link {
    Bound {
        session: SessionToken,
        accepted: bool,
        reached: bool,
    },
    Refused,
}

impl<P: TemplatedAppPlatform> TemplatedAppHost<P> {
    #[must_use]
    pub fn open(platform: P) -> (Self, Vec<TemplatedAppHostError<P::Error>>) {
        let mut host = Self {
            platform,
            catalog: TemplatedAppCatalog::new(),
            links: BTreeMap::new(),
            images: HashMap::new(),
            tokens: SessionTokens::default(),
            shown: BTreeSet::new(),
            maps: BTreeSet::new(),
            vehicle: None,
            display: None,
            notices: Vec::new(),
            failures: Vec::new(),
        };
        host.list_apps();
        let failures = host.take_failures();
        (host, failures)
    }

    #[must_use]
    pub const fn catalog(&self) -> &TemplatedAppCatalog {
        &self.catalog
    }

    pub fn images(&self) -> impl Iterator<Item = (ImageKey, &Picture)> {
        self.images.iter().map(|(key, picture)| (*key, picture))
    }

    pub fn maps(&self) -> impl Iterator<Item = (&TemplatedAppId, SessionToken)> {
        (self.maps.iter()).filter_map(|app| Some((app, self.hosted_session(app)?)))
    }

    pub fn take_notices(&mut self) -> Vec<HostNotice> {
        mem::take(&mut self.notices)
    }

    #[must_use]
    pub fn apply(
        &mut self,
        change: TemplatedAppChange<P::Error>,
    ) -> Vec<TemplatedAppHostError<P::Error>> {
        match change {
            TemplatedAppChange::Listed(apps) => self.listed(apps),
            TemplatedAppChange::ListingUnreadable(error) => {
                self.failures
                    .push(TemplatedAppHostError::Unreadable { app: None, error });
            }
            TemplatedAppChange::PackageChanged(package) => self.package_changed(&package),
            TemplatedAppChange::Image { key, picture } => {
                self.images.extend([(key, picture)]);
            }
            TemplatedAppChange::ImagesDropped(keys) => {
                self.images.retain(|key, _| !keys.contains(key));
            }
            TemplatedAppChange::Ended { session, end } => self.ended(session, end),
            TemplatedAppChange::StartRequested {
                session,
                request,
                kind,
            } => self.start_requested(session, request, kind),
            change => self.apply_to_session(change),
        }
        self.take_failures()
    }

    #[must_use]
    pub fn interact(
        &mut self,
        app: &TemplatedAppId,
        interaction: &TemplatedAppInteraction,
    ) -> Vec<TemplatedAppHostError<P::Error>> {
        if let Some(session) = self.require_hosted(app) {
            if interaction.comes_from_user() {
                self.mark_reached(app);
            }
            match interaction {
                TemplatedAppInteraction::VisibleAreaChanged(area) => {
                    let viewport = (self.catalog.app(app)).and_then(|shown| shown.map);
                    let map = viewport.map(|viewport| MapViewport {
                        visible_area: Some(*area),
                        ..viewport
                    });
                    let set = self.catalog.set_map(app, map);
                    self.record_catalog(set);
                }
                TemplatedAppInteraction::DismissAlert(alert) => {
                    let dismissed = self.catalog.dismiss_alert(app, *alert);
                    self.record_catalog(dismissed.map(drop));
                }
                _ => {}
            }
            let interacted = self.platform.interact(session, interaction);
            self.record(PlatformCall::Interact(app.clone()), interacted);
        }
        self.take_failures()
    }

    #[must_use]
    pub fn start_new_task(&mut self, app: &TemplatedAppId) -> Vec<TemplatedAppHostError<P::Error>> {
        if let Some(session) = self.require_hosted(app) {
            self.mark_reached(app);
            let restarted = self.catalog.restart_task(app);
            self.record_catalog(restarted);
            let started = self.platform.start_new_task(session);
            self.record(PlatformCall::StartNewTask(app.clone()), started);
        }
        self.take_failures()
    }

    #[must_use]
    pub fn show_apps(
        &mut self,
        shown: BTreeSet<TemplatedAppId>,
    ) -> Vec<TemplatedAppHostError<P::Error>> {
        let earlier = mem::replace(&mut self.shown, shown);
        let opened: Vec<TemplatedAppId> = self.shown.difference(&earlier).cloned().collect();
        for app in &opened {
            self.resume(app);
        }
        let closed: Vec<TemplatedAppId> = earlier.difference(&self.shown).cloned().collect();
        for app in closed {
            if let Some(session) = self.hosted_session(&app) {
                let paused = self.platform.pause(session);
                self.record(PlatformCall::Pause(app), paused);
            }
        }
        self.take_failures()
    }

    #[must_use]
    pub fn set_map(
        &mut self,
        app: &TemplatedAppId,
        map: Option<MapViewport>,
    ) -> Vec<TemplatedAppHostError<P::Error>> {
        if self.hosted_session(app).is_some() {
            let set = self.catalog.set_map(app, map);
            self.record_catalog(set);
        }
        self.take_failures()
    }

    #[must_use]
    pub fn set_vehicle(
        &mut self,
        data: VehicleHardwareData,
    ) -> Vec<TemplatedAppHostError<P::Error>> {
        if self.vehicle != Some(data) {
            self.vehicle = Some(data);
            let set = self.platform.set_vehicle(&data);
            self.record(PlatformCall::SetVehicle, set);
        }
        self.take_failures()
    }

    #[must_use]
    pub fn set_display(&mut self, display: VehicleDisplay) -> Vec<TemplatedAppHostError<P::Error>> {
        if self.display != Some(display) {
            self.display = Some(display);
            let set = self.platform.set_display(&display);
            self.record(PlatformCall::SetDisplay, set);
        }
        self.take_failures()
    }

    #[must_use]
    pub fn close(mut self) -> Vec<TemplatedAppHostError<P::Error>> {
        for (app, link) in mem::take(&mut self.links) {
            if let Link::Bound { session, .. } = link {
                let unbound = self.platform.unbind(session);
                self.record(PlatformCall::Unbind(app), unbound);
            }
        }
        let mut failures = self.take_failures();
        failures.extend((self.platform.close().err()).map(|error| {
            TemplatedAppHostError::Platform {
                call: PlatformCall::Close,
                error,
            }
        }));
        failures
    }

    fn apply_to_session(&mut self, change: TemplatedAppChange<P::Error>) {
        let Some(session) = session_of(&change) else {
            return;
        };
        let Some(app) = self.app_of(session) else {
            return;
        };
        match change {
            TemplatedAppChange::Handshook { api_level, .. } => {
                if let Some(Link::Bound { accepted, .. }) = self.links.get_mut(&app) {
                    *accepted = true;
                }
                self.set_session(&app, SessionState::Hosted { api_level });
                if self.shown.contains(&app) {
                    self.resume(&app);
                }
            }
            TemplatedAppChange::Refused(_) => self.refuse(&app, session),
            TemplatedAppChange::Disconnected(_) => {
                self.maps.retain(|drawing| *drawing != app);
                self.set_session(&app, SessionState::Binding);
            }
            TemplatedAppChange::Screen { update, .. } => match self.catalog.show(&app, *update) {
                Ok(_step) => {}
                Err(broken @ CatalogError::Quota(..)) => {
                    self.failures.push(TemplatedAppHostError::Catalog(broken));
                    self.finish(&app, session);
                }
                Err(error) => self.failures.push(TemplatedAppHostError::Catalog(error)),
            },
            TemplatedAppChange::NavigationStarted(_) => self.start_navigation(&app),
            TemplatedAppChange::NavigationEnded(_) => {
                let ended = self.catalog.end_navigation(&app);
                self.record_catalog(ended);
            }
            TemplatedAppChange::Trip { trip, .. } => {
                let updated = self.catalog.update_trip(&app, *trip);
                self.record_catalog(updated);
            }
            TemplatedAppChange::Alert { alert, .. } => {
                let shown = self.catalog.show_alert(&app, alert);
                self.record_catalog(shown);
            }
            TemplatedAppChange::AlertDismissed { alert, .. } => {
                let dismissed = self.catalog.dismiss_alert(&app, alert);
                self.record_catalog(dismissed.map(drop));
            }
            TemplatedAppChange::Toast { toast, .. } => {
                let shown_for = toast.length.duration();
                let shown = self.catalog.show_toast(&app, toast);
                self.record_catalog(shown);
                let scheduled = self.platform.schedule_toast_end(session, shown_for);
                self.record(PlatformCall::ScheduleToastEnd(app), scheduled);
            }
            TemplatedAppChange::ToastEnded(_) => {
                let cleared = self.catalog.clear_toast(&app);
                self.record_catalog(cleared);
            }
            TemplatedAppChange::Suggestions { suggestions, .. } => {
                let set = self.catalog.set_suggestions(&app, suggestions);
                self.record_catalog(set);
            }
            TemplatedAppChange::MapWanted(_) => {
                self.maps.extend([app]);
            }
            TemplatedAppChange::MapDropped(_) => {
                self.maps.retain(|drawing| *drawing != app);
                let dropped = self.catalog.set_map(&app, None);
                self.record_catalog(dropped);
            }
            TemplatedAppChange::CallFailed { error, .. } => {
                self.failures
                    .push(TemplatedAppHostError::App { app, error });
            }
            TemplatedAppChange::Unreadable { error, .. } => {
                (self.failures).push(TemplatedAppHostError::Unreadable {
                    app: Some(app),
                    error,
                });
            }
            TemplatedAppChange::Listed(_)
            | TemplatedAppChange::ListingUnreadable(_)
            | TemplatedAppChange::PackageChanged(_)
            | TemplatedAppChange::Image { .. }
            | TemplatedAppChange::ImagesDropped(_)
            | TemplatedAppChange::Ended { .. }
            | TemplatedAppChange::StartRequested { .. } => {}
        }
    }

    fn listed(&mut self, apps: Vec<ListedTemplatedApp>) {
        let listed: BTreeSet<TemplatedAppId> = apps.iter().map(|app| app.id.clone()).collect();
        let gone: Vec<TemplatedAppId> = (self.links.keys())
            .filter(|app| !listed.contains(*app))
            .cloned()
            .collect();
        for app in gone {
            self.forget(&app);
        }
        for listed in apps {
            if let Some(known) = self.catalog.app(&listed.id) {
                let relisted = TemplatedApp {
                    label: listed.label,
                    icon: listed.icon,
                    kinds: listed.kinds,
                    ..known.clone()
                };
                if relisted != *known {
                    self.catalog.add(relisted);
                }
            } else {
                let mut app = TemplatedApp::binding(listed.id.clone(), listed.label, listed.kinds);
                app.icon = listed.icon;
                self.catalog.add(app);
                self.bind(&listed.id);
            }
        }
    }

    fn package_changed(&mut self, package: &str) {
        let changed: Vec<TemplatedAppId> = (self.links.keys())
            .filter(|app| app.package() == package)
            .cloned()
            .collect();
        for app in changed {
            self.forget(&app);
        }
        self.list_apps();
    }

    fn ended(&mut self, session: SessionToken, end: SessionEnd) {
        let Some(app) = self.app_of(session) else {
            return;
        };
        let accepted = matches!(
            self.links.get(&app),
            Some(Link::Bound { accepted: true, .. })
        );
        match end {
            SessionEnd::BindingDied if accepted => {
                self.unbind(&app, session);
                self.drop_session(&app);
                self.bind(&app);
            }
            SessionEnd::BindingDied | SessionEnd::NoBinder | SessionEnd::BindRefused => {
                self.refuse(&app, session);
            }
            SessionEnd::Finished => self.finish(&app, session),
        }
    }

    fn start_requested(&mut self, session: SessionToken, request: StartRequestId, kind: StartKind) {
        let Some(asking) = self.app_of(session) else {
            return;
        };
        let target = match kind {
            StartKind::Navigate => (self.catalog.navigating())
                .or_else(|| {
                    self.catalog
                        .launcher_apps()
                        .find(|app| app.is(TemplatedAppKind::Navigation))
                })
                .map(|app| app.id.clone()),
            StartKind::OpenSelf => Some(asking),
            StartKind::Call => None,
        };
        let answer = match (kind, &target) {
            (StartKind::Call, _) => StartAnswer::Dial,
            (_, Some(target)) => self
                .hosted_session(target)
                .map_or(StartAnswer::Refuse, StartAnswer::Deliver),
            (_, None) => StartAnswer::Refuse,
        };
        if let (StartAnswer::Deliver(_), Some(target)) = (answer, target) {
            self.notices.push(HostNotice::OpenApp(target));
        }
        let answered = self.platform.answer_start(request, answer);
        self.record(PlatformCall::AnswerStart, answered);
    }

    fn start_navigation(&mut self, app: &TemplatedAppId) {
        match self.catalog.start_navigation(app) {
            Ok(Some(stopped)) => {
                if let Some(session) = self.hosted_session(&stopped) {
                    let told = self.platform.stop_navigation(session);
                    self.record(PlatformCall::StopNavigation(stopped), told);
                }
            }
            Ok(None) => {}
            Err(error) => self.failures.push(TemplatedAppHostError::Catalog(error)),
        }
    }

    fn list_apps(&mut self) {
        let listed = self.platform.list_apps();
        self.record(PlatformCall::List, listed);
    }

    fn bind(&mut self, app: &TemplatedAppId) {
        let session = self.tokens.take();
        match self.platform.bind(session, app) {
            Ok(()) => {
                let bound = Link::Bound {
                    session,
                    accepted: false,
                    reached: false,
                };
                self.links.extend([(app.clone(), bound)]);
                self.set_session(app, SessionState::Binding);
            }
            Err(error) => {
                self.failures.push(TemplatedAppHostError::Platform {
                    call: PlatformCall::Bind(app.clone()),
                    error,
                });
                self.links.extend([(app.clone(), Link::Refused)]);
                self.set_session(app, SessionState::Refused);
            }
        }
    }

    fn refuse(&mut self, app: &TemplatedAppId, session: SessionToken) {
        self.unbind(app, session);
        self.drop_session(app);
        self.links.extend([(app.clone(), Link::Refused)]);
        self.set_session(app, SessionState::Refused);
    }

    fn finish(&mut self, app: &TemplatedAppId, session: SessionToken) {
        let reached = matches!(self.links.get(app), Some(Link::Bound { reached: true, .. }));
        if reached {
            self.unbind(app, session);
            self.drop_session(app);
            self.bind(app);
        } else {
            self.refuse(app, session);
        }
    }

    fn mark_reached(&mut self, app: &TemplatedAppId) {
        if let Some(Link::Bound { reached, .. }) = self.links.get_mut(app) {
            *reached = true;
        }
    }

    fn forget(&mut self, app: &TemplatedAppId) {
        if let Some(Link::Bound { session, .. }) = self.links.remove(app) {
            self.unbind(app, session);
        }
        self.drop_session(app);
        self.catalog.remove(app);
    }

    fn unbind(&mut self, app: &TemplatedAppId, session: SessionToken) {
        let unbound = self.platform.unbind(session);
        self.record(PlatformCall::Unbind(app.clone()), unbound);
    }

    fn drop_session(&mut self, app: &TemplatedAppId) {
        self.maps.retain(|drawing| drawing != app);
        if self
            .catalog
            .app(app)
            .is_some_and(TemplatedApp::is_launcher_visible)
        {
            self.notices.push(HostNotice::EndApp(app.clone()));
        }
        if self.catalog.app(app).is_some() {
            self.set_session(app, SessionState::Binding);
        }
    }

    fn resume(&mut self, app: &TemplatedAppId) {
        if let Some(session) = self.hosted_session(app) {
            let resumed = self.platform.resume(session);
            self.record(PlatformCall::Resume(app.clone()), resumed);
        }
    }

    fn set_session(&mut self, app: &TemplatedAppId, session: SessionState) {
        let set = self.catalog.set_session(app, session);
        self.record_catalog(set);
    }

    fn require_hosted(&mut self, app: &TemplatedAppId) -> Option<SessionToken> {
        let session = self.hosted_session(app);
        if session.is_none() {
            (self.failures).push(TemplatedAppHostError::Catalog(CatalogError::NotHosted(
                app.clone(),
            )));
        }
        session
    }

    fn hosted_session(&self, app: &TemplatedAppId) -> Option<SessionToken> {
        let hosted = self
            .catalog
            .app(app)
            .is_some_and(TemplatedApp::is_launcher_visible);
        match self.links.get(app) {
            Some(Link::Bound { session, .. }) if hosted => Some(*session),
            Some(Link::Bound { .. } | Link::Refused) | None => None,
        }
    }

    fn app_of(&self, session: SessionToken) -> Option<TemplatedAppId> {
        (self.links.iter())
            .find(
                |(_, link)| matches!(link, Link::Bound { session: bound, .. } if *bound == session),
            )
            .map(|(app, _)| app.clone())
    }

    fn record(&mut self, call: PlatformCall, result: Result<(), P::Error>) {
        if let Err(error) = result {
            self.failures
                .push(TemplatedAppHostError::Platform { call, error });
        }
    }

    fn record_catalog(&mut self, result: Result<(), CatalogError>) {
        if let Err(error) = result {
            self.failures.push(TemplatedAppHostError::Catalog(error));
        }
    }

    fn take_failures(&mut self) -> Vec<TemplatedAppHostError<P::Error>> {
        mem::take(&mut self.failures)
    }
}

const fn session_of<E>(change: &TemplatedAppChange<E>) -> Option<SessionToken> {
    match change {
        TemplatedAppChange::Handshook { session, .. }
        | TemplatedAppChange::Refused(session)
        | TemplatedAppChange::Disconnected(session)
        | TemplatedAppChange::Ended { session, .. }
        | TemplatedAppChange::Screen { session, .. }
        | TemplatedAppChange::NavigationStarted(session)
        | TemplatedAppChange::NavigationEnded(session)
        | TemplatedAppChange::Trip { session, .. }
        | TemplatedAppChange::Alert { session, .. }
        | TemplatedAppChange::AlertDismissed { session, .. }
        | TemplatedAppChange::Toast { session, .. }
        | TemplatedAppChange::ToastEnded(session)
        | TemplatedAppChange::Suggestions { session, .. }
        | TemplatedAppChange::MapWanted(session)
        | TemplatedAppChange::MapDropped(session)
        | TemplatedAppChange::StartRequested { session, .. }
        | TemplatedAppChange::CallFailed { session, .. }
        | TemplatedAppChange::Unreadable { session, .. } => Some(*session),
        TemplatedAppChange::Listed(_)
        | TemplatedAppChange::ListingUnreadable(_)
        | TemplatedAppChange::PackageChanged(_)
        | TemplatedAppChange::Image { .. }
        | TemplatedAppChange::ImagesDropped(_) => None,
    }
}
