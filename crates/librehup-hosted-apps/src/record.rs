// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::mem;
use std::time::Duration;

use librehup_hosted_windows::ShownField;
use librehup_media_core::{FollowerId, MediaAction, MediaSessionId};
use librehup_projection_api::SessionId;
use librehup_shell_model::{
    CardError, CardName, CardNames, ProviderId, ShellWindow, WindowRequest,
};

use crate::{
    AppBinder, AppCards, AppPart, BindingId, CallFailure, CardSizeError, Change, Contract,
    DeclaredParts, HostedTrack, HostedWindow, ListedService, PartDeclaration, RequestedSize,
    ServiceName, TrackArrival, TrackOffer, Version, WindowId,
};

mod requests;
#[cfg(test)]
mod tests;

pub use requests::OpenAppRefusal;

const FIRST_REBIND_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_REBIND_PAUSE: Duration = Duration::from_secs(60);

pub struct HostedApps<B> {
    contract: Contract,
    vehicle: Option<ConnectedVehicle<B>>,
    last_binding: BindingId,
    last_window: WindowId,
}

struct ConnectedVehicle<B> {
    session: SessionId,
    binder: B,
    apps: Apps,
    changed_packages: BTreeSet<String>,
    requests: Vec<WindowRequest<ProviderId>>,
    text_fields: Vec<WindowTextField>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowTextField {
    pub window: ShellWindow<ProviderId>,
    pub field: Option<ShownField>,
}

#[derive(Default)]
struct Apps(BTreeMap<ServiceName, Hosted>);

struct Hosted {
    link: Link,
    deaths: u32,
    parts: DeclaredParts,
    cards: Option<AppCards>,
    home_window: Option<WindowId>,
}

impl Hosted {
    fn new(link: Link, deaths: u32, parts: DeclaredParts, last_window: &mut WindowId) -> Self {
        let mut hosted = Self {
            link,
            deaths,
            parts: DeclaredParts::default(),
            cards: None,
            home_window: None,
        };
        hosted.declare(parts, last_window);
        hosted
    }

    fn drop_cards(&mut self) {
        if let Some(cards) = &mut self.cards {
            *cards = AppCards::default();
        }
    }

    fn declare(&mut self, parts: DeclaredParts, last_window: &mut WindowId) {
        if parts.declares(AppPart::Card) != self.cards.is_some() {
            self.cards = parts.declares(AppPart::Card).then(AppCards::default);
        }
        if parts.declares(AppPart::Home) != self.home_window.is_some() {
            self.home_window = parts.declares(AppPart::Home).then(|| {
                *last_window = last_window.next();
                *last_window
            });
        }
        self.parts = parts;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HostedHome<'a> {
    pub app: &'a ServiceName,
    pub shown: Option<HostedWindow>,
}

#[derive(Clone, Copy, Debug)]
pub struct AppTrack<'a> {
    pub app: &'a ServiceName,
    pub binding: BindingId,
    pub track: &'a HostedTrack,
}

#[derive(Debug)]
pub enum Link {
    Binding(BindingId),
    Attaching {
        binding: BindingId,
        handed: Option<MediaSessionId>,
    },
    Attached {
        binding: BindingId,
        track: TrackFeed,
        handed: Option<MediaSessionId>,
    },
    Restarting(BindingId),
    Refused(Refusal),
}

impl Link {
    #[must_use]
    pub const fn binding(&self) -> Option<BindingId> {
        match self {
            Self::Binding(binding)
            | Self::Attaching { binding, .. }
            | Self::Attached { binding, .. }
            | Self::Restarting(binding) => Some(*binding),
            Self::Refused(_) => None,
        }
    }
}

#[derive(Debug)]
pub enum TrackFeed {
    Waiting,
    Newest(Box<HostedTrack>),
    NotOffered,
}

impl From<TrackOffer> for TrackFeed {
    fn from(offer: TrackOffer) -> Self {
        match offer {
            TrackOffer::Offered => Self::Waiting,
            TrackOffer::NotOffered => Self::NotOffered,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    BindDenied,
    NoBinder,
    Version(Version),
    BindFailed,
    AttachFailed,
    CallThrew,
}

impl<B: AppBinder> HostedApps<B> {
    #[must_use]
    pub const fn new(contract: Contract) -> Self {
        Self {
            contract,
            vehicle: None,
            last_binding: BindingId::new(0),
            last_window: WindowId::new(0),
        }
    }

    pub fn attached(&self) -> impl Iterator<Item = (&ServiceName, BindingId)> {
        (self.vehicle.iter()).flat_map(|vehicle| vehicle.apps.attached_bindings())
    }

    pub fn homes(&self) -> impl Iterator<Item = HostedHome<'_>> {
        (self.vehicle.iter())
            .flat_map(|vehicle| vehicle.apps.0.iter())
            .filter_map(|(app, hosted)| {
                let window = hosted.home_window?;
                let shown = match hosted.link {
                    Link::Attached { binding, .. } => Some(HostedWindow { binding, window }),
                    _ => None,
                };
                Some(HostedHome { app, shown })
            })
    }

    pub fn take_window_requests(&mut self) -> Vec<WindowRequest<ProviderId>> {
        (self.vehicle.as_mut())
            .map(|vehicle| mem::take(&mut vehicle.requests))
            .unwrap_or_default()
    }

    pub fn take_text_fields(&mut self) -> Vec<WindowTextField> {
        (self.vehicle.as_mut())
            .map(|vehicle| mem::take(&mut vehicle.text_fields))
            .unwrap_or_default()
    }

    pub fn apps(&self) -> impl Iterator<Item = (&ServiceName, &Link)> {
        self.vehicle.iter().flat_map(|vehicle| {
            vehicle
                .apps
                .0
                .iter()
                .map(|(app, hosted)| (app, &hosted.link))
        })
    }

    pub fn cards(&self) -> impl Iterator<Item = (&ServiceName, BindingId, &AppCards)> {
        (self.vehicle.iter())
            .flat_map(|vehicle| vehicle.apps.0.iter())
            .filter_map(|(app, hosted)| Some((app, hosted.link.binding()?, hosted.cards.as_ref()?)))
    }

    pub fn tracks(&self) -> impl Iterator<Item = AppTrack<'_>> {
        (self.vehicle.iter())
            .flat_map(|vehicle| vehicle.apps.0.iter())
            .filter_map(|(app, hosted)| match &hosted.link {
                Link::Attached {
                    binding,
                    track: TrackFeed::Newest(track),
                    ..
                } => Some(AppTrack {
                    app,
                    binding: *binding,
                    track,
                }),
                _ => None,
            })
    }

    pub fn handed_sessions(&self) -> impl Iterator<Item = (&ServiceName, MediaSessionId)> {
        (self.vehicle.iter())
            .flat_map(|vehicle| vehicle.apps.0.iter())
            .filter_map(|(app, hosted)| match hosted.link {
                Link::Attached {
                    handed: Some(session),
                    ..
                } => Some((app, session)),
                _ => None,
            })
    }

    pub fn open_app_of(&mut self, binding: BindingId) {
        if let Some(mut hosting) = self.hosting() {
            hosting.open_app_of(binding);
        }
    }

    pub fn full_screen_apps(&self) -> impl Iterator<Item = (&ServiceName, BindingId)> {
        (self.vehicle.iter())
            .flat_map(|vehicle| vehicle.apps.0.iter())
            .filter_map(|(app, hosted)| match hosted.link {
                Link::Attached { binding, .. } if hosted.parts.declares(AppPart::App) => {
                    Some((app, binding))
                }
                _ => None,
            })
    }

    /// # Errors
    /// Returns why `app` cannot open full screen. Without a vehicle no app is listed.
    pub fn open_full_screen(&mut self, app: &ProviderId) -> Result<(), OpenAppRefusal> {
        let mut hosting = self.hosting().ok_or(OpenAppRefusal::NotListed)?;
        hosting.open_full_screen(app)
    }

    /// # Errors
    /// Returns the platform failure that stopped the call.
    pub fn control_track(
        &mut self,
        binding: BindingId,
        action: MediaAction,
    ) -> Result<(), HostingError<B::Error>> {
        let Some(vehicle) = &mut self.vehicle else {
            return Ok(());
        };
        let Some(app) = (vehicle.apps.attached_bindings())
            .find_map(|(app, attached)| (attached == binding).then(|| app.clone()))
        else {
            return Ok(());
        };
        vehicle
            .binder
            .control_media(binding, action)
            .map_err(|error| HostingError::Control { app, error })
    }

    #[must_use]
    pub fn vehicle_connected(
        &mut self,
        session: SessionId,
        binder: B,
    ) -> Vec<HostingError<B::Error>> {
        let mut failures = self.release_vehicle();
        let vehicle = self.vehicle.insert(ConnectedVehicle {
            session,
            binder,
            apps: Apps::default(),
            changed_packages: BTreeSet::new(),
            requests: Vec::new(),
            text_fields: Vec::new(),
        });
        failures.extend(vehicle.list());
        failures
    }

    #[must_use]
    pub fn vehicle_disconnected(&mut self, session: SessionId) -> Vec<HostingError<B::Error>> {
        if self
            .vehicle
            .as_ref()
            .is_some_and(|vehicle| vehicle.session == session)
        {
            self.release_vehicle()
        } else {
            Vec::new()
        }
    }

    #[must_use]
    pub fn apply(&mut self, change: Change<B::Error>) -> Vec<HostingError<B::Error>> {
        let Some(mut hosting) = self.hosting() else {
            return Vec::new();
        };
        let attached_before: BTreeSet<(ServiceName, BindingId)> =
            (hosting.vehicle.apps.attached_bindings())
                .map(|(app, binding)| (app.clone(), binding))
                .collect();
        hosting.apply(change);
        let vehicle = &mut *hosting.vehicle;
        let attached_after: BTreeSet<(&ServiceName, BindingId)> =
            vehicle.apps.attached_bindings().collect();
        let ended = (attached_before.iter())
            .filter(|(app, binding)| !attached_after.contains(&(app, *binding)))
            .map(|(app, _)| WindowRequest::AppEnded(ProviderId::from(app)));
        vehicle.requests.extend(ended);
        hosting.failures
    }

    fn hosting(&mut self) -> Option<Hosting<'_, B>> {
        Some(Hosting {
            vehicle: self.vehicle.as_mut()?,
            contract: &self.contract,
            last_binding: &mut self.last_binding,
            last_window: &mut self.last_window,
            failures: Vec::new(),
        })
    }

    fn release_vehicle(&mut self) -> Vec<HostingError<B::Error>> {
        let Some(mut vehicle) = self.vehicle.take() else {
            return Vec::new();
        };
        let mut failures = Vec::new();
        for (app, hosted) in mem::take(&mut vehicle.apps.0) {
            if let Some(binding) = hosted.link.binding() {
                failures.extend(vehicle.unbind(&app, binding));
            }
        }
        failures.extend(vehicle.binder.close().err().map(HostingError::Close));
        failures
    }
}

impl<B: AppBinder> ConnectedVehicle<B> {
    fn list(&mut self) -> Option<HostingError<B::Error>> {
        self.binder.list_apps().err().map(HostingError::List)
    }

    fn unbind(&mut self, app: &ServiceName, binding: BindingId) -> Option<HostingError<B::Error>> {
        let error = self.binder.unbind(binding).err()?;
        Some(HostingError::Unbind {
            app: app.clone(),
            error,
        })
    }
}

impl Apps {
    fn attached_bindings(&self) -> impl Iterator<Item = (&ServiceName, BindingId)> {
        self.0.iter().filter_map(|(app, hosted)| match hosted.link {
            Link::Attached { binding, .. } => Some((app, binding)),
            _ => None,
        })
    }

    fn entry_of(&mut self, binding: BindingId) -> Option<(&ServiceName, &mut Hosted)> {
        self.0
            .iter_mut()
            .find(|(_, hosted)| hosted.link.binding() == Some(binding))
    }

    fn attachment_of(&mut self, binding: BindingId) -> Option<(&ServiceName, &mut Hosted)> {
        let (app, hosted) = self.entry_of(binding)?;
        matches!(hosted.link, Link::Attaching { .. } | Link::Attached { .. })
            .then_some((app, hosted))
    }
}

struct Hosting<'a, B: AppBinder> {
    vehicle: &'a mut ConnectedVehicle<B>,
    contract: &'a Contract,
    last_binding: &'a mut BindingId,
    last_window: &'a mut WindowId,
    failures: Vec<HostingError<B::Error>>,
}

impl<B: AppBinder> Hosting<'_, B> {
    fn apply(&mut self, change: Change<B::Error>) {
        match change {
            Change::Listed(services) => self.listed(services),
            Change::PackageChanged(package) => self.package_changed(package),
            Change::Connected { binding, version } => self.connected(binding, version),
            Change::Attached { binding, track } => self.attached(binding, track),
            Change::Disconnected(binding) => self.disconnected(binding),
            Change::Died(binding) => self.died(binding),
            Change::NoBinder(binding) => self.refuse(binding, Refusal::NoBinder),
            Change::BindDenied(binding) => self.refuse(binding, Refusal::BindDenied),
            Change::CallFailed { binding, failure } => self.call_failed(binding, failure),
            Change::Track(arrival) => self.track(arrival),
            Change::SessionHanded { binding, session } => self.hand(binding, session),
            Change::SessionWithdrawn { binding, follower } => self.withdraw(binding, follower),
            Change::Cards { binding, names } => self.cards(binding, names),
            Change::CardSize {
                binding,
                window,
                width,
                height,
            } => self.card_size(binding, window, width, height),
            Change::OpenApp { binding, app } => self.open_app(binding, &app),
            Change::OpenPage {
                binding,
                window,
                page,
            } => self.open_page(binding, window, page),
            Change::ShowLauncher(binding) => self.show_launcher(binding),
            Change::RequestClose { binding, window } => self.request_close(binding, window),
            Change::HandlesBack {
                binding,
                window,
                handles,
            } => self.handles_back(binding, window, handles),
            Change::Passthrough {
                binding,
                window,
                passthrough,
            } => self.passthrough(binding, window, passthrough),
            Change::BackAnswered {
                binding,
                window,
                taken,
            } => self.back_answered(binding, window, taken),
            Change::TextField {
                binding,
                window,
                field,
            } => self.text_field(binding, window, field),
        }
    }

    fn listed(&mut self, services: Vec<ListedService<B::Error>>) {
        let permitted: Vec<ListedService<B::Error>> = services
            .into_iter()
            .filter(|service| service.permission.as_ref() == Some(&self.contract.bind_permission))
            .collect();
        let listed: BTreeMap<ServiceName, DeclaredParts> = (permitted.into_iter())
            .map(|service| {
                let parts = self.declared_parts(&service.name, service.parts);
                (service.name, parts)
            })
            .collect();
        let changed = mem::take(&mut self.vehicle.changed_packages);
        let removed: Vec<(ServiceName, Hosted)> = self
            .vehicle
            .apps
            .0
            .extract_if(.., |app, _| !listed.contains_key(app))
            .collect();
        for (app, hosted) in removed {
            if let Some(binding) = hosted.link.binding() {
                self.failures.extend(self.vehicle.unbind(&app, binding));
            }
        }
        for (app, parts) in listed {
            match self.vehicle.apps.0.get_mut(&app) {
                Some(hosted)
                    if !(matches!(hosted.link, Link::Refused(_))
                        && changed.contains(app.package())) =>
                {
                    hosted.declare(parts, self.last_window);
                }
                _ => self.bind(app, 0, parts),
            }
        }
    }

    fn declared_parts(
        &mut self,
        app: &ServiceName,
        declaration: PartDeclaration<B::Error>,
    ) -> DeclaredParts {
        match declaration {
            PartDeclaration::Read(parts) => parts,
            PartDeclaration::Unreadable(error) => {
                let app = app.clone();
                self.failures.push(HostingError::Manifest { app, error });
                DeclaredParts::default()
            }
        }
    }

    fn package_changed(&mut self, package: String) {
        let _package_already_changed_since_the_listing =
            self.vehicle.changed_packages.insert(package);
        self.failures.extend(self.vehicle.list());
    }

    fn connected(&mut self, binding: BindingId, version: Version) {
        if version != self.contract.version {
            self.refuse(binding, Refusal::Version(version));
            return;
        }
        let Some((app, hosted)) = self.vehicle.apps.entry_of(binding) else {
            return;
        };
        match self.vehicle.binder.attach(binding) {
            Ok(()) => {
                hosted.link = Link::Attaching {
                    binding,
                    handed: None,
                };
            }
            Err(error) => {
                self.failures.push(HostingError::Attach {
                    app: app.clone(),
                    error,
                });
                self.refuse(binding, Refusal::AttachFailed);
            }
        }
    }

    fn attached(&mut self, binding: BindingId, track: TrackOffer) {
        if let Some((_, hosted)) = self.vehicle.apps.entry_of(binding)
            && let Link::Attaching { handed, .. } = hosted.link
        {
            hosted.link = Link::Attached {
                binding,
                track: track.into(),
                handed,
            };
            hosted.deaths = 0;
        }
    }

    fn disconnected(&mut self, binding: BindingId) {
        if let Some((_, hosted)) = self.vehicle.apps.entry_of(binding) {
            hosted.link = Link::Restarting(binding);
            hosted.drop_cards();
        }
    }

    fn died(&mut self, binding: BindingId) {
        let Some((app, hosted)) = self.vehicle.apps.entry_of(binding) else {
            return;
        };
        let (app, deaths) = (app.clone(), hosted.deaths.saturating_add(1));
        let parts = hosted.parts.clone();
        self.failures.extend(self.vehicle.unbind(&app, binding));
        self.bind(app, deaths, parts);
    }

    fn call_failed(&mut self, binding: BindingId, failure: CallFailure<B::Error>) {
        match failure {
            CallFailure::ProcessGone => {}
            CallFailure::Threw(error) => {
                let Some((app, _)) = self.vehicle.apps.entry_of(binding) else {
                    return;
                };
                self.failures.push(HostingError::Call {
                    app: app.clone(),
                    error,
                });
                self.refuse(binding, Refusal::CallThrew);
            }
        }
    }

    fn track(&mut self, arrival: TrackArrival) {
        let Some((_, hosted)) = self.vehicle.apps.entry_of(arrival.binding()) else {
            return;
        };
        if let Link::Attached { track: feed, .. } = &mut hosted.link
            && !matches!(feed, TrackFeed::NotOffered)
            && let Some(track) = arrival.take()
        {
            *feed = TrackFeed::Newest(Box::new(track));
        }
    }

    fn hand(&mut self, binding: BindingId, session: MediaSessionId) {
        if let Some(handed) = self.handed_slot(binding) {
            *handed = Some(session);
        }
    }

    fn withdraw(&mut self, binding: BindingId, follower: FollowerId) {
        if let Some(handed) = self.handed_slot(binding)
            && handed.is_some_and(|session| session.follower() == follower)
        {
            *handed = None;
        }
    }

    fn handed_slot(&mut self, binding: BindingId) -> Option<&mut Option<MediaSessionId>> {
        let (_, hosted) = self.vehicle.apps.entry_of(binding)?;
        match &mut hosted.link {
            Link::Attaching { handed, .. } | Link::Attached { handed, .. } => Some(handed),
            Link::Binding(_) | Link::Restarting(_) | Link::Refused(_) => None,
        }
    }

    fn cards(&mut self, binding: BindingId, names: Vec<CardName>) {
        let Some((app, hosted)) = self.vehicle.apps.attachment_of(binding) else {
            return;
        };
        let app = app.clone();
        let Some(cards) = &mut hosted.cards else {
            if !names.is_empty() {
                self.failures.push(HostingError::Undeclared {
                    app,
                    part: AppPart::Card,
                });
            }
            return;
        };
        match CardNames::new(names) {
            Ok(names) => cards.list(names, self.last_window),
            Err(error) => self.failures.push(HostingError::Cards { app, error }),
        }
    }

    fn card_size(&mut self, binding: BindingId, window: WindowId, width: f32, height: f32) {
        let Some((app, hosted)) = self.vehicle.apps.attachment_of(binding) else {
            return;
        };
        let Some(cards) = &mut hosted.cards else {
            return;
        };
        match RequestedSize::new(width, height) {
            Ok(size) => cards.request_size(window, size),
            Err(error) => self.failures.push(HostingError::CardSize {
                app: app.clone(),
                error,
            }),
        }
    }

    fn bind(&mut self, app: ServiceName, deaths: u32, parts: DeclaredParts) {
        let binding = self.last_binding.next();
        *self.last_binding = binding;
        let link = match self
            .vehicle
            .binder
            .bind(binding, &app, rebind_pause(deaths))
        {
            Ok(()) => Link::Binding(binding),
            Err(error) => {
                self.failures.push(HostingError::Bind {
                    app: app.clone(),
                    error,
                });
                Link::Refused(Refusal::BindFailed)
            }
        };
        let hosted = Hosted::new(link, deaths, parts, self.last_window);
        let _earlier_link_of_the_app_is_replaced = self.vehicle.apps.0.insert(app, hosted);
    }

    fn refuse(&mut self, binding: BindingId, refusal: Refusal) {
        let Some((app, hosted)) = self.vehicle.apps.entry_of(binding) else {
            return;
        };
        hosted.link = Link::Refused(refusal);
        hosted.drop_cards();
        let app = app.clone();
        self.failures.extend(self.vehicle.unbind(&app, binding));
    }
}

fn rebind_pause(deaths: u32) -> Duration {
    let Some(doublings) = deaths.checked_sub(1) else {
        return Duration::ZERO;
    };
    2_u32
        .checked_pow(doublings)
        .and_then(|factor| FIRST_REBIND_PAUSE.checked_mul(factor))
        .map_or(LONGEST_REBIND_PAUSE, |pause| {
            pause.min(LONGEST_REBIND_PAUSE)
        })
}

#[derive(Debug)]
pub enum HostingError<E> {
    List(E),
    Bind {
        app: ServiceName,
        error: E,
    },
    Attach {
        app: ServiceName,
        error: E,
    },
    Call {
        app: ServiceName,
        error: E,
    },
    Control {
        app: ServiceName,
        error: E,
    },
    Unbind {
        app: ServiceName,
        error: E,
    },
    Manifest {
        app: ServiceName,
        error: E,
    },
    Cards {
        app: ServiceName,
        error: CardError,
    },
    CardSize {
        app: ServiceName,
        error: CardSizeError,
    },
    OpenApp {
        app: ServiceName,
        target: String,
        refusal: OpenAppRefusal,
    },
    Undeclared {
        app: ServiceName,
        part: AppPart,
    },
    Close(E),
}

impl<E> Display for HostingError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::List(_) => formatter.write_str("cannot list the hosted apps"),
            Self::Bind { app, .. } => write!(formatter, "cannot bind {app}"),
            Self::Attach { app, .. } => write!(formatter, "cannot attach to {app}"),
            Self::Call { app, .. } => write!(formatter, "a call to {app} failed"),
            Self::Control { app, .. } => write!(formatter, "cannot control the player of {app}"),
            Self::Unbind { app, .. } => write!(formatter, "cannot unbind {app}"),
            Self::Manifest { app, .. } => write!(formatter, "cannot read the manifest of {app}"),
            Self::Cards { app, .. } => write!(formatter, "the cards listed by {app} are not valid"),
            Self::CardSize { app, .. } => {
                write!(formatter, "the card size requested by {app} is not valid")
            }
            Self::OpenApp {
                app,
                target,
                refusal,
            } => {
                write!(formatter, "{app} cannot open {target}: {refusal}")
            }
            Self::Undeclared { app, part } => write!(
                formatter,
                "{app} asked for a {} window that its manifest does not declare",
                part.window_kind()
            ),
            Self::Close(_) => formatter.write_str("cannot close the binder of the hosted apps"),
        }
    }
}

impl<E: StdError + 'static> StdError for HostingError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::List(error)
            | Self::Bind { error, .. }
            | Self::Attach { error, .. }
            | Self::Call { error, .. }
            | Self::Control { error, .. }
            | Self::Unbind { error, .. }
            | Self::Manifest { error, .. }
            | Self::Close(error) => Some(error),
            Self::Cards { error, .. } => Some(error),
            Self::OpenApp { .. } | Self::Undeclared { .. } => None,
            Self::CardSize { error, .. } => Some(error),
        }
    }
}
