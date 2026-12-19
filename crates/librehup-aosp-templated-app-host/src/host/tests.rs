// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;

use std::num::NonZeroU32;

use librehup_templated_apps::{
    CatalogError, Header, Loadable, MessageBody, MessageTemplate, QuotaError, ScreenId,
    ScreenUpdate, SessionState, Template, TemplateKind, TemplatedAppApiLevel, TemplatedAppId,
    TemplatedAppInteraction, TemplatedAppKind, Toast, ToastLength, Trip, VehicleDisplay,
    VehicleHardwareData, VisibleArea,
};

use super::{HostNotice, TemplatedAppHost, TemplatedAppHostError};
use crate::{
    ListedTemplatedApp, SessionEnd, SessionToken, StartAnswer, StartKind, StartRequestId,
    TemplatedAppChange, TemplatedAppPlatform,
};

#[derive(Clone, Debug, PartialEq)]
enum Call {
    List,
    Bind(SessionToken, TemplatedAppId),
    Unbind(SessionToken),
    Resume(SessionToken),
    Pause(SessionToken),
    StartNewTask(SessionToken),
    StopNavigation(SessionToken),
    Interact(SessionToken, TemplatedAppInteraction),
    AnswerStart(StartRequestId, StartAnswer),
    ScheduleToastEnd(SessionToken, Duration),
    SetVehicle(VehicleHardwareData),
    SetDisplay(VehicleDisplay),
    Close,
}

#[derive(Debug, Eq, PartialEq)]
struct Refused;

#[derive(Clone, Default)]
struct FakePlatform {
    calls: Rc<RefCell<Vec<Call>>>,
}

impl FakePlatform {
    fn take(&self) -> Vec<Call> {
        self.calls.take()
    }

    fn forget_calls(&self) {
        self.calls.borrow_mut().clear();
    }

    fn record(&self, call: Call) {
        self.calls.borrow_mut().push(call);
    }
}

impl TemplatedAppPlatform for FakePlatform {
    type Error = Refused;

    fn list_apps(&mut self) -> Result<(), Refused> {
        self.record(Call::List);
        Ok(())
    }

    fn bind(&mut self, session: SessionToken, app: &TemplatedAppId) -> Result<(), Refused> {
        self.record(Call::Bind(session, app.clone()));
        Ok(())
    }

    fn unbind(&mut self, session: SessionToken) -> Result<(), Refused> {
        self.record(Call::Unbind(session));
        Ok(())
    }

    fn resume(&mut self, session: SessionToken) -> Result<(), Refused> {
        self.record(Call::Resume(session));
        Ok(())
    }

    fn pause(&mut self, session: SessionToken) -> Result<(), Refused> {
        self.record(Call::Pause(session));
        Ok(())
    }

    fn start_new_task(&mut self, session: SessionToken) -> Result<(), Refused> {
        self.record(Call::StartNewTask(session));
        Ok(())
    }

    fn stop_navigation(&mut self, session: SessionToken) -> Result<(), Refused> {
        self.record(Call::StopNavigation(session));
        Ok(())
    }

    fn interact(
        &mut self,
        session: SessionToken,
        interaction: &TemplatedAppInteraction,
    ) -> Result<(), Refused> {
        self.record(Call::Interact(session, interaction.clone()));
        Ok(())
    }

    fn answer_start(
        &mut self,
        request: StartRequestId,
        answer: StartAnswer,
    ) -> Result<(), Refused> {
        self.record(Call::AnswerStart(request, answer));
        Ok(())
    }

    fn schedule_toast_end(
        &mut self,
        session: SessionToken,
        shown_for: Duration,
    ) -> Result<(), Refused> {
        self.record(Call::ScheduleToastEnd(session, shown_for));
        Ok(())
    }

    fn set_vehicle(&mut self, data: &VehicleHardwareData) -> Result<(), Refused> {
        self.record(Call::SetVehicle(*data));
        Ok(())
    }

    fn set_display(&mut self, display: &VehicleDisplay) -> Result<(), Refused> {
        self.record(Call::SetDisplay(*display));
        Ok(())
    }

    fn close(self) -> Result<(), Refused> {
        self.record(Call::Close);
        Ok(())
    }
}

fn maps() -> TemplatedAppId {
    TemplatedAppId::new("org.example.maps", "org.example.maps.CarService")
}

fn weather() -> TemplatedAppId {
    TemplatedAppId::new("org.example.weather", "org.example.weather.CarService")
}

fn listed(id: &TemplatedAppId, kind: TemplatedAppKind) -> ListedTemplatedApp {
    ListedTemplatedApp {
        id: id.clone(),
        label: "App".to_owned(),
        icon: None,
        kinds: vec![kind],
    }
}

const fn token(token: i64) -> SessionToken {
    SessionToken::new(token)
}

struct Hosting {
    host: TemplatedAppHost<FakePlatform>,
    platform: FakePlatform,
}

impl Hosting {
    fn with_both_apps() -> Self {
        let platform = FakePlatform::default();
        let (host, failures) = TemplatedAppHost::open(platform.clone());
        assert!(failures.is_empty());
        let mut hosting = Self { host, platform };
        hosting.apply(TemplatedAppChange::Listed(vec![
            listed(&maps(), TemplatedAppKind::Navigation),
            listed(&weather(), TemplatedAppKind::Weather),
        ]));
        hosting.handshake(1);
        hosting.handshake(2);
        hosting.platform.forget_calls();
        hosting
    }

    fn apply(&mut self, change: TemplatedAppChange<Refused>) {
        let failures = self.host.apply(change);
        assert!(failures.is_empty(), "{failures:?}");
    }

    fn handshake(&mut self, session: i64) {
        self.apply(TemplatedAppChange::Handshook {
            session: token(session),
            api_level: TemplatedAppApiLevel::new(7),
        });
    }

    fn launch(&mut self, app: &TemplatedAppId) {
        let failures = self.host.start_new_task(app);
        assert!(failures.is_empty(), "{failures:?}");
    }

    fn session(&self, app: &TemplatedAppId) -> Option<SessionState> {
        self.host.catalog().app(app).map(|app| app.session)
    }
}

fn message(id: &str) -> Box<ScreenUpdate> {
    Box::new(ScreenUpdate {
        id: ScreenId::new(id),
        stack_depth: 1,
        template: Template::Message(MessageTemplate {
            header: Header {
                title: Some(id.to_owned()),
                start: None,
                end: Vec::new(),
            },
            body: Loadable::Loaded(MessageBody {
                icon: None,
                message: id.to_owned(),
                debug_message: None,
            }),
            actions: Vec::new(),
            action_strip: None,
        }),
    })
}

#[test]
fn binds_every_listed_app_and_lists_the_accepting_ones() {
    let platform = FakePlatform::default();
    let (mut host, failures) = TemplatedAppHost::open(platform.clone());
    assert!(failures.is_empty());
    let listing = vec![
        listed(&maps(), TemplatedAppKind::Navigation),
        listed(&weather(), TemplatedAppKind::Weather),
    ];
    assert!(host.apply(TemplatedAppChange::Listed(listing)).is_empty());
    assert_eq!(
        platform.take(),
        [
            Call::List,
            Call::Bind(token(1), maps()),
            Call::Bind(token(2), weather()),
        ]
    );
    assert_eq!(host.catalog().launcher_apps().count(), 0);
    let hosted = TemplatedAppChange::Handshook {
        session: token(1),
        api_level: TemplatedAppApiLevel::new(7),
    };
    assert!(host.apply(hosted).is_empty());
    let launcher: Vec<TemplatedAppId> = (host.catalog().launcher_apps())
        .map(|app| app.id.clone())
        .collect();
    assert_eq!(launcher, [maps()]);
}

#[test]
fn a_refusing_app_stays_off_the_launcher_until_its_package_changes() {
    let mut hosting = Hosting::with_both_apps();
    hosting.apply(TemplatedAppChange::Refused(token(2)));
    assert_eq!(hosting.session(&weather()), Some(SessionState::Refused));
    assert_eq!(hosting.platform.take(), [Call::Unbind(token(2))]);
    hosting.apply(TemplatedAppChange::PackageChanged(
        "org.example.weather".to_owned(),
    ));
    assert_eq!(hosting.session(&weather()), None);
    assert_eq!(hosting.platform.take(), [Call::List]);
    hosting.apply(TemplatedAppChange::Listed(vec![
        listed(&maps(), TemplatedAppKind::Navigation),
        listed(&weather(), TemplatedAppKind::Weather),
    ]));
    assert_eq!(hosting.platform.take(), [Call::Bind(token(3), weather())]);
    assert_eq!(hosting.session(&weather()), Some(SessionState::Binding));
}

#[test]
fn a_binding_that_dies_before_the_handshake_counts_as_a_refusal() {
    let platform = FakePlatform::default();
    let (mut host, failures) = TemplatedAppHost::open(platform.clone());
    assert!(failures.is_empty());
    let listing = vec![listed(&maps(), TemplatedAppKind::Navigation)];
    assert!(host.apply(TemplatedAppChange::Listed(listing)).is_empty());
    platform.forget_calls();
    let died = TemplatedAppChange::Ended {
        session: token(1),
        end: SessionEnd::BindingDied,
    };
    assert!(host.apply(died).is_empty());
    assert_eq!(platform.take(), [Call::Unbind(token(1))]);
    let state = host.catalog().app(&maps()).map(|app| app.session);
    assert_eq!(state, Some(SessionState::Refused));
}

#[test]
fn a_hosted_binding_that_dies_is_bound_again_under_a_new_session() {
    let mut hosting = Hosting::with_both_apps();
    hosting.apply(TemplatedAppChange::Ended {
        session: token(1),
        end: SessionEnd::BindingDied,
    });
    assert_eq!(
        hosting.platform.take(),
        [Call::Unbind(token(1)), Call::Bind(token(3), maps())]
    );
    assert_eq!(hosting.host.take_notices(), [HostNotice::EndApp(maps())]);
    hosting.apply(TemplatedAppChange::Screen {
        session: token(1),
        update: message("stale"),
    });
    assert!(
        hosting
            .host
            .catalog()
            .app(&maps())
            .is_some_and(|app| app.screen.is_none())
    );
}

fn finished(session: i64) -> TemplatedAppChange<Refused> {
    TemplatedAppChange::Ended {
        session: token(session),
        end: SessionEnd::Finished,
    }
}

#[test]
fn a_finished_app_that_the_user_reached_closes_and_comes_back_on_the_launcher() {
    let mut hosting = Hosting::with_both_apps();
    hosting.launch(&weather());
    hosting.platform.forget_calls();
    hosting.apply(finished(2));
    assert_eq!(
        hosting.platform.take(),
        [Call::Unbind(token(2)), Call::Bind(token(3), weather())]
    );
    assert_eq!(hosting.host.take_notices(), [HostNotice::EndApp(weather())]);
    hosting.handshake(3);
    assert!(
        hosting
            .session(&weather())
            .is_some_and(SessionState::is_launcher_visible)
    );
}

#[test]
fn an_app_that_finishes_on_its_own_is_not_bound_again() {
    let mut hosting = Hosting::with_both_apps();
    hosting.apply(finished(2));
    assert_eq!(hosting.platform.take(), [Call::Unbind(token(2))]);
    assert_eq!(hosting.host.take_notices(), [HostNotice::EndApp(weather())]);
    assert_eq!(hosting.session(&weather()), Some(SessionState::Refused));
}

#[test]
fn an_app_that_finishes_as_it_starts_is_bound_again_once_per_launch() {
    let mut hosting = Hosting::with_both_apps();
    hosting.launch(&weather());
    hosting.platform.forget_calls();
    hosting.apply(finished(2));
    assert_eq!(
        hosting.platform.take(),
        [Call::Unbind(token(2)), Call::Bind(token(3), weather())]
    );
    hosting.handshake(3);
    hosting.apply(finished(3));
    assert_eq!(hosting.platform.take(), [Call::Unbind(token(3))]);
    assert_eq!(hosting.session(&weather()), Some(SessionState::Refused));
}

#[test]
fn a_change_of_the_visible_area_does_not_count_as_reaching_the_app() {
    let mut hosting = Hosting::with_both_apps();
    let area = TemplatedAppInteraction::VisibleAreaChanged(VisibleArea {
        left: 0,
        top: 0,
        right: 100,
        bottom: 100,
    });
    assert!(hosting.host.interact(&maps(), &area).is_empty());
    hosting.platform.forget_calls();
    hosting.apply(finished(1));
    assert_eq!(hosting.platform.take(), [Call::Unbind(token(1))]);
}

fn overrun_quota(hosting: &mut Hosting, session: i64) -> Vec<TemplatedAppHostError<Refused>> {
    for step in ["1", "2", "3", "4", "5"] {
        hosting.apply(TemplatedAppChange::Screen {
            session: token(session),
            update: message(step),
        });
    }
    hosting.host.apply(TemplatedAppChange::Screen {
        session: token(session),
        update: message("6"),
    })
}

#[test]
fn an_app_that_overruns_the_quota_on_its_own_is_not_bound_again() {
    let mut hosting = Hosting::with_both_apps();
    hosting.launch(&weather());
    let failures = overrun_quota(&mut hosting, 2);
    assert!(matches!(
        failures.as_slice(),
        [TemplatedAppHostError::Catalog(CatalogError::Quota(..))]
    ));
    hosting.handshake(3);
    hosting.platform.forget_calls();
    let failures = overrun_quota(&mut hosting, 3);
    assert!(matches!(
        failures.as_slice(),
        [TemplatedAppHostError::Catalog(CatalogError::Quota(..))]
    ));
    assert_eq!(hosting.platform.take(), [Call::Unbind(token(3))]);
    assert_eq!(hosting.session(&weather()), Some(SessionState::Refused));
}

#[test]
fn a_template_past_the_quota_finishes_the_app() {
    let mut hosting = Hosting::with_both_apps();
    hosting.launch(&weather());
    hosting.platform.forget_calls();
    for step in ["1", "2", "3", "4"] {
        hosting.apply(TemplatedAppChange::Screen {
            session: token(2),
            update: message(step),
        });
    }
    let failures = hosting.host.apply(TemplatedAppChange::Screen {
        session: token(2),
        update: message("5"),
    });
    assert!(
        failures.is_empty(),
        "a message may end a task: {failures:?}"
    );
    let failures = hosting.host.apply(TemplatedAppChange::Screen {
        session: token(2),
        update: message("6"),
    });
    assert!(matches!(
        failures.as_slice(),
        [TemplatedAppHostError::Catalog(CatalogError::Quota(
            _,
            QuotaError::Exhausted(TemplateKind::Message)
        ))]
    ));
    assert_eq!(
        hosting.platform.take(),
        [Call::Unbind(token(2)), Call::Bind(token(3), weather())]
    );
}

#[test]
fn one_app_navigates_at_a_time() {
    let mut hosting = Hosting::with_both_apps();
    hosting.apply(TemplatedAppChange::NavigationStarted(token(1)));
    hosting.apply(TemplatedAppChange::NavigationStarted(token(2)));
    assert_eq!(hosting.platform.take(), [Call::StopNavigation(token(1))]);
    let navigating = hosting
        .host
        .catalog()
        .navigating()
        .map(|app| app.id.clone());
    assert_eq!(navigating, Some(weather()));
    hosting.apply(TemplatedAppChange::Trip {
        session: token(2),
        trip: Box::new(Trip::loading()),
    });
    hosting.apply(TemplatedAppChange::NavigationEnded(token(2)));
    assert!(hosting.host.catalog().navigating().is_none());
}

#[test]
fn a_navigate_intent_goes_to_the_navigating_app_and_a_call_to_the_dialer() {
    let mut hosting = Hosting::with_both_apps();
    hosting.apply(TemplatedAppChange::StartRequested {
        session: token(2),
        request: StartRequestId::new(9),
        kind: StartKind::Navigate,
    });
    hosting.apply(TemplatedAppChange::StartRequested {
        session: token(2),
        request: StartRequestId::new(10),
        kind: StartKind::Call,
    });
    assert_eq!(
        hosting.platform.take(),
        [
            Call::AnswerStart(StartRequestId::new(9), StartAnswer::Deliver(token(1))),
            Call::AnswerStart(StartRequestId::new(10), StartAnswer::Dial),
        ]
    );
    assert_eq!(hosting.host.take_notices(), [HostNotice::OpenApp(maps())]);
}

#[test]
fn a_navigate_intent_without_a_navigation_app_is_refused() {
    let mut hosting = Hosting::with_both_apps();
    hosting.apply(TemplatedAppChange::Refused(token(1)));
    hosting.platform.forget_calls();
    assert_eq!(hosting.host.take_notices(), [HostNotice::EndApp(maps())]);
    hosting.apply(TemplatedAppChange::StartRequested {
        session: token(2),
        request: StartRequestId::new(4),
        kind: StartKind::Navigate,
    });
    assert_eq!(
        hosting.platform.take(),
        [Call::AnswerStart(
            StartRequestId::new(4),
            StartAnswer::Refuse
        )]
    );
    assert_eq!(hosting.host.take_notices(), []);
}

#[test]
fn shown_apps_resume_and_hidden_apps_pause() {
    let mut hosting = Hosting::with_both_apps();
    let failures = hosting.host.show_apps(BTreeSet::from([maps()]));
    assert!(failures.is_empty());
    let failures = hosting.host.show_apps(BTreeSet::from([weather()]));
    assert!(failures.is_empty());
    assert_eq!(
        hosting.platform.take(),
        [
            Call::Resume(token(1)),
            Call::Resume(token(2)),
            Call::Pause(token(1)),
        ]
    );
}

#[test]
fn interactions_reach_the_session_of_the_app() {
    let mut hosting = Hosting::with_both_apps();
    let search = TemplatedAppInteraction::SearchSubmitted("coffee".to_owned());
    assert!(hosting.host.interact(&weather(), &search).is_empty());
    assert!(hosting.host.start_new_task(&maps()).is_empty());
    assert_eq!(
        hosting.platform.take(),
        [
            Call::Interact(token(2), search),
            Call::StartNewTask(token(1)),
        ]
    );
    hosting.apply(TemplatedAppChange::Refused(token(2)));
    let refused = hosting
        .host
        .interact(&weather(), &TemplatedAppInteraction::Back);
    assert!(matches!(
        refused.as_slice(),
        [TemplatedAppHostError::Catalog(CatalogError::NotHosted(_))]
    ));
}

#[test]
fn a_toast_ends_after_its_length() {
    let mut hosting = Hosting::with_both_apps();
    let toast = Toast {
        text: "Saved".to_owned(),
        length: ToastLength::Long,
    };
    hosting.apply(TemplatedAppChange::Toast {
        session: token(1),
        toast,
    });
    assert_eq!(
        hosting.platform.take(),
        [Call::ScheduleToastEnd(
            token(1),
            ToastLength::Long.duration()
        )]
    );
    assert!(
        hosting
            .host
            .catalog()
            .app(&maps())
            .is_some_and(|app| app.toast.is_some())
    );
    hosting.apply(TemplatedAppChange::ToastEnded(token(1)));
    assert!(
        hosting
            .host
            .catalog()
            .app(&maps())
            .is_some_and(|app| app.toast.is_none())
    );
}

#[test]
fn vehicle_data_reaches_the_platform_once_per_change() {
    let mut hosting = Hosting::with_both_apps();
    let data = VehicleHardwareData {
        speed: None,
        fuel: None,
        position: None,
    };
    assert!(hosting.host.set_vehicle(data).is_empty());
    assert!(hosting.host.set_vehicle(data).is_empty());
    assert_eq!(hosting.platform.take(), [Call::SetVehicle(data)]);
}

#[test]
fn maps_follow_the_sessions_that_want_them() {
    let mut hosting = Hosting::with_both_apps();
    hosting.apply(TemplatedAppChange::MapWanted(token(1)));
    let wanted: Vec<(TemplatedAppId, SessionToken)> = (hosting.host.maps())
        .map(|(app, session)| (app.clone(), session))
        .collect();
    assert_eq!(wanted, [(maps(), token(1))]);
    hosting.apply(TemplatedAppChange::Disconnected(token(1)));
    assert_eq!(hosting.host.maps().count(), 0);
}

#[test]
fn closing_unbinds_every_app() {
    let hosting = Hosting::with_both_apps();
    let platform = hosting.platform.clone();
    assert!(hosting.host.close().is_empty());
    assert_eq!(
        platform.take(),
        [Call::Unbind(token(1)), Call::Unbind(token(2)), Call::Close]
    );
}

#[test]
fn a_rebound_app_that_dies_again_before_the_handshake_is_not_bound_once_more() {
    let mut hosting = Hosting::with_both_apps();
    let died = |session| TemplatedAppChange::Ended {
        session: token(session),
        end: SessionEnd::BindingDied,
    };
    hosting.apply(died(1));
    assert_eq!(
        hosting.platform.take(),
        [Call::Unbind(token(1)), Call::Bind(token(3), maps())]
    );
    hosting.apply(died(3));
    assert_eq!(hosting.platform.take(), [Call::Unbind(token(3))]);
    assert_eq!(hosting.session(&maps()), Some(SessionState::Refused));
}

#[test]
fn the_vehicle_display_reaches_the_platform_once_per_change() {
    let mut hosting = Hosting::with_both_apps();
    let day = VehicleDisplay {
        width_dp: NonZeroU32::MIN.saturating_add(1279),
        height_dp: NonZeroU32::MIN.saturating_add(719),
        density_dpi: NonZeroU32::MIN.saturating_add(159),
        night_mode: false,
    };
    let night = VehicleDisplay {
        night_mode: true,
        ..day
    };
    assert!(hosting.host.set_display(day).is_empty());
    assert!(hosting.host.set_display(day).is_empty());
    assert!(hosting.host.set_display(night).is_empty());
    assert_eq!(
        hosting.platform.take(),
        [Call::SetDisplay(day), Call::SetDisplay(night)]
    );
}
