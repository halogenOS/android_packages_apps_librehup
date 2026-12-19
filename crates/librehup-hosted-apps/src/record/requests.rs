// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_hosted_windows::ShownField;
use librehup_shell_model::{CardId, PageName, ProviderId, ShellWindow, WindowRequest};

use super::{Hosted, Hosting, HostingError, Link, WindowTextField};
use crate::{AppBinder, AppPart, BackTaken, BindingId, NotAServiceName, ServiceName, WindowId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenAppRefusal {
    NotAServiceName,
    NotListed,
    NotAttached,
    NoAppWindow,
}

impl Display for OpenAppRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotAServiceName => "the app is not named as package/class",
            Self::NotListed => "no hosted app has that name",
            Self::NotAttached => "the app is not attached",
            Self::NoAppWindow => "the manifest of the app declares no full-screen window",
        })
    }
}

impl StdError for OpenAppRefusal {}

impl From<NotAServiceName> for OpenAppRefusal {
    fn from(_: NotAServiceName) -> Self {
        Self::NotAServiceName
    }
}

impl<B: AppBinder> Hosting<'_, B> {
    pub(super) fn open_app(&mut self, binding: BindingId, target: &str) {
        let Some((caller, _)) = self.vehicle.apps.attachment_of(binding) else {
            return;
        };
        let caller = caller.clone();
        let opened = (target.parse().map_err(OpenAppRefusal::from))
            .and_then(|target| self.app_to_open(&target));
        match opened {
            Ok(app) => self.request_app(app),
            Err(refusal) => self.failures.push(HostingError::OpenApp {
                app: caller,
                target: target.to_owned(),
                refusal,
            }),
        }
    }

    pub(super) fn open_app_of(&mut self, binding: BindingId) {
        let Some((app, _)) = self.vehicle.apps.attachment_of(binding) else {
            return;
        };
        let app = app.clone();
        if let Ok(app) = self.app_to_open(&app) {
            self.request_app(app);
        }
    }

    pub(super) fn open_full_screen(&mut self, app: &ProviderId) -> Result<(), OpenAppRefusal> {
        let provider = self.app_to_open(&app.as_str().parse()?)?;
        self.request_app(provider);
        Ok(())
    }

    fn app_to_open(&self, target: &ServiceName) -> Result<ProviderId, OpenAppRefusal> {
        let hosted = (self.vehicle.apps.0.get(target)).ok_or(OpenAppRefusal::NotListed)?;
        if !matches!(hosted.link, Link::Attached { .. }) {
            return Err(OpenAppRefusal::NotAttached);
        }
        if !hosted.parts.declares(AppPart::App) {
            return Err(OpenAppRefusal::NoAppWindow);
        }
        Ok(ProviderId::from(target))
    }

    fn request_app(&mut self, app: ProviderId) {
        let first_page = self.new_window().into();
        (self.vehicle.requests).push(WindowRequest::OpenApp { app, first_page });
    }

    pub(super) fn open_page(&mut self, binding: BindingId, window: WindowId, name: String) {
        let Some((app, hosted)) = self.vehicle.apps.attachment_of(binding) else {
            return;
        };
        if !hosted.parts.declares(AppPart::App) {
            let app = app.clone();
            let part = AppPart::App;
            self.failures.push(HostingError::Undeclared { app, part });
            return;
        }
        let from = shell_window(app, hosted, window);
        let page = self.new_window().into();
        let name = PageName::new(name);
        self.vehicle
            .requests
            .push(WindowRequest::OpenPage { from, name, page });
    }

    pub(super) fn show_launcher(&mut self, binding: BindingId) {
        if self.vehicle.apps.attachment_of(binding).is_some() {
            self.vehicle.requests.push(WindowRequest::ShowLauncher);
        }
    }

    pub(super) fn request_close(&mut self, binding: BindingId, window: WindowId) {
        self.on_window(binding, window, WindowRequest::Close);
    }

    pub(super) fn handles_back(&mut self, binding: BindingId, window: WindowId, handles: bool) {
        self.on_window(binding, window, |window| WindowRequest::HandleBack {
            window,
            handles,
        });
    }

    pub(super) fn passthrough(&mut self, binding: BindingId, window: WindowId, passthrough: bool) {
        self.on_window(binding, window, |window| WindowRequest::Passthrough {
            window,
            passthrough,
        });
    }

    pub(super) fn back_answered(&mut self, binding: BindingId, window: WindowId, taken: BackTaken) {
        match taken {
            BackTaken::ByApp => {}
            BackTaken::Declined => self.on_window(binding, window, WindowRequest::BackDeclined),
        }
    }

    pub(super) fn text_field(
        &mut self,
        binding: BindingId,
        window: WindowId,
        field: Option<ShownField>,
    ) {
        if let Some((app, hosted)) = self.vehicle.apps.attachment_of(binding) {
            let window = shell_window(app, hosted, window);
            (self.vehicle.text_fields).push(WindowTextField { window, field });
        }
    }

    fn on_window(
        &mut self,
        binding: BindingId,
        window: WindowId,
        request: impl FnOnce(ShellWindow<ProviderId>) -> WindowRequest<ProviderId>,
    ) {
        if let Some((app, hosted)) = self.vehicle.apps.attachment_of(binding) {
            let window = shell_window(app, hosted, window);
            self.vehicle.requests.push(request(window));
        }
    }

    fn new_window(&mut self) -> WindowId {
        *self.last_window = self.last_window.next();
        *self.last_window
    }
}

fn shell_window(app: &ServiceName, hosted: &Hosted, window: WindowId) -> ShellWindow<ProviderId> {
    let provider = ProviderId::from(app);
    if hosted.home_window == Some(window) {
        return ShellWindow::Home(provider);
    }
    let card = (hosted.cards.as_ref()).and_then(|cards| cards.name_of(window));
    match card {
        Some(name) => ShellWindow::Card(CardId::new(provider, name.clone())),
        None => ShellWindow::Page {
            app: provider,
            page: window.into(),
        },
    }
}
