// SPDX-License-Identifier: GPL-3.0-only
mod window;

use std::error::Error;
use std::fmt::{Debug, Display, Formatter};
use std::mem;

use crate::CardId;

use window::StackAfterClose;
pub use window::{
    AppStack, CardWindow, HomeWindow, MAX_PAGES, PageName, PageNumber, PageWindow, ShellWindow,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WindowRequest<A> {
    OpenApp {
        app: A,
        first_page: PageNumber,
    },
    OpenPage {
        from: ShellWindow<A>,
        name: PageName,
        page: PageNumber,
    },
    Close(ShellWindow<A>),
    ShowLauncher,
    HideLauncher,
    ShowHome,
    HandleBack {
        window: ShellWindow<A>,
        handles: bool,
    },
    Passthrough {
        window: ShellWindow<A>,
        passthrough: bool,
    },
    Press(ShellWindow<A>),
    BackDeclined(ShellWindow<A>),
    AppEnded(A),
}

impl<A> WindowRequest<A> {
    pub fn map_app<B>(self, map: impl Fn(A) -> B) -> WindowRequest<B> {
        match self {
            Self::OpenApp { app, first_page } => WindowRequest::OpenApp {
                app: map(app),
                first_page,
            },
            Self::OpenPage { from, name, page } => WindowRequest::OpenPage {
                from: from.map_app(map),
                name,
                page,
            },
            Self::Close(window) => WindowRequest::Close(window.map_app(map)),
            Self::ShowLauncher => WindowRequest::ShowLauncher,
            Self::HideLauncher => WindowRequest::HideLauncher,
            Self::ShowHome => WindowRequest::ShowHome,
            Self::HandleBack { window, handles } => WindowRequest::HandleBack {
                window: window.map_app(map),
                handles,
            },
            Self::Passthrough {
                window,
                passthrough,
            } => WindowRequest::Passthrough {
                window: window.map_app(map),
                passthrough,
            },
            Self::Press(window) => WindowRequest::Press(window.map_app(map)),
            Self::BackDeclined(window) => WindowRequest::BackDeclined(window.map_app(map)),
            Self::AppEnded(app) => WindowRequest::AppEnded(map(app)),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BackAction<A> {
    HideLauncher,
    ToApp(ShellWindow<A>),
    ClosePage(ShellWindow<A>),
    CloseApp(ShellWindow<A>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cover<A> {
    pub window: ShellWindow<A>,
    pub passthrough: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowState<A> {
    home: Option<HomeWindow<A>>,
    ended_home: Option<HomeWindow<A>>,
    cards: Vec<CardWindow<A>>,
    stacks: Vec<AppStack<A>>,
    home_in_front: bool,
    launcher_shown: bool,
    pressed: Option<ShellWindow<A>>,
}

impl<A> Default for WindowState<A> {
    fn default() -> Self {
        Self {
            home: None,
            ended_home: None,
            cards: Vec::new(),
            stacks: Vec::new(),
            home_in_front: false,
            launcher_shown: false,
            pressed: None,
        }
    }
}

impl<A: Clone + Eq> WindowState<A> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub const fn home(&self) -> Option<&HomeWindow<A>> {
        self.home.as_ref()
    }

    #[must_use]
    pub fn cards(&self) -> &[CardWindow<A>] {
        &self.cards
    }

    #[must_use]
    pub fn stacks_from_bottom(&self) -> &[AppStack<A>] {
        &self.stacks
    }

    #[must_use]
    pub const fn launcher_shown(&self) -> bool {
        self.launcher_shown
    }

    #[must_use]
    pub const fn pressed(&self) -> Option<&ShellWindow<A>> {
        self.pressed.as_ref()
    }

    #[must_use]
    pub fn shown_stack(&self) -> Option<&AppStack<A>> {
        self.stacks.last().filter(|_| !self.home_in_front)
    }

    #[must_use]
    pub fn cover(&self) -> Option<Cover<A>> {
        self.shown_stack().map(|stack| Cover {
            window: stack.top().window(),
            passthrough: stack.top().passthrough,
        })
    }

    #[must_use]
    pub fn shows_home(&self) -> bool {
        self.cover().is_none_or(|cover| cover.passthrough)
    }

    #[must_use]
    pub fn is_shown(&self, window: &ShellWindow<A>) -> bool {
        match window {
            ShellWindow::Home(_) | ShellWindow::Card(_) => {
                self.is_open(window) && self.shows_home()
            }
            ShellWindow::Page { .. } => (self.cover()).is_some_and(|cover| cover.window == *window),
        }
    }

    #[must_use]
    pub fn is_open(&self, window: &ShellWindow<A>) -> bool {
        self.app_of(window).is_some()
    }

    #[must_use]
    pub fn app_of(&self, window: &ShellWindow<A>) -> Option<&A> {
        match window {
            ShellWindow::Home(app) => (self.home.as_ref())
                .filter(|home| home.app == *app)
                .map(HomeWindow::app),
            ShellWindow::Card(card) => self.card(card).map(CardWindow::app),
            ShellWindow::Page { app, page } => self.stack_of(app)?.page(*page).map(PageWindow::app),
        }
    }

    #[must_use]
    pub fn focus(&self) -> Option<ShellWindow<A>> {
        if let Some(stack) = self.shown_stack() {
            return Some(stack.top().window());
        }
        (self.pressed.clone())
            .filter(|pressed| self.is_shown(pressed))
            .or_else(|| (self.home.as_ref()).map(|home| ShellWindow::Home(home.app.clone())))
    }

    #[must_use]
    pub fn back_action(&self) -> Option<BackAction<A>> {
        if self.launcher_shown {
            return Some(BackAction::HideLauncher);
        }
        let window = self.focus()?;
        if self.handles_back(&window)? {
            return Some(BackAction::ToApp(window));
        }
        match &window {
            ShellWindow::Home(_) | ShellWindow::Card(_) => None,
            ShellWindow::Page { app, page } => {
                if self.stack_of(app)?.has_page_behind(*page) {
                    Some(BackAction::ClosePage(window))
                } else {
                    Some(BackAction::CloseApp(window))
                }
            }
        }
    }

    pub fn go_back(&mut self) -> Option<BackAction<A>> {
        let action = self.back_action()?;
        match &action {
            BackAction::HideLauncher => self.launcher_shown = false,
            BackAction::ToApp(_) => {}
            BackAction::ClosePage(window) | BackAction::CloseApp(window) => {
                self.close_page_of(window);
            }
        }
        self.reconcile();
        Some(action)
    }

    #[must_use]
    pub fn ended_home(&self) -> Option<&A> {
        self.ended_home.as_ref().map(HomeWindow::app)
    }

    pub fn set_home(&mut self, app: Option<A>) {
        self.place_home(app.map(|app| HomeWindow {
            app,
            handles_back: false,
        }));
    }

    pub fn set_home_handling_back(&mut self, app: A) {
        self.place_home(Some(HomeWindow {
            app,
            handles_back: true,
        }));
    }

    fn place_home(&mut self, home: Option<HomeWindow<A>>) {
        let app = home.as_ref().map(HomeWindow::app);
        let stays_ended = self.ended_home().is_some_and(|ended| Some(ended) == app);
        if !stays_ended {
            self.ended_home = None;
            if self.home.as_ref().map(HomeWindow::app) != app {
                self.home = home;
            }
        }
        self.reconcile();
    }

    pub fn end_home(&mut self) {
        if let Some(home) = self.home.take() {
            self.ended_home = Some(home);
        }
        self.reconcile();
    }

    pub fn restart_home(&mut self) {
        if let Some(home) = self.ended_home.take() {
            self.home = Some(home);
        }
    }

    pub fn close_app(&mut self, app: &A) {
        if let Some(at) = self.stack_place(app) {
            self.remove_stack(at);
        }
        self.reconcile();
    }

    pub fn show_open_app(&mut self, app: &A) {
        if let Some(at) = self.stack_place(app) {
            self.raise(at);
        }
    }

    pub fn open_apps_last_used_first(&self) -> impl Iterator<Item = &A> {
        self.stacks.iter().rev().map(AppStack::app)
    }

    pub fn set_cards(&mut self, cards: impl IntoIterator<Item = (A, CardId)>) {
        let earlier = mem::take(&mut self.cards);
        self.cards = (cards.into_iter())
            .map(|(app, card)| {
                let handles_back = (earlier.iter())
                    .find(|kept| kept.card == card && kept.app == app)
                    .is_some_and(CardWindow::handles_back);
                CardWindow {
                    app,
                    card,
                    handles_back,
                }
            })
            .collect();
        self.reconcile();
    }

    /// # Errors
    /// Returns why the request does not apply. The state is then unchanged.
    pub fn apply(&mut self, request: WindowRequest<A>) -> Result<(), WindowError<A>> {
        match request {
            WindowRequest::OpenApp { app, first_page } => self.open_app(app, first_page),
            WindowRequest::ShowLauncher => self.show_launcher(),
            WindowRequest::HideLauncher => self.hide_launcher(),
            WindowRequest::ShowHome => self.show_home(),
            WindowRequest::OpenPage { from, name, page } => self.open_page(&from, name, page)?,
            WindowRequest::Close(window) => self.close(window)?,
            WindowRequest::HandleBack { window, handles } => {
                *self.handles_back_mut(&window)? = handles;
            }
            WindowRequest::Passthrough {
                window,
                passthrough,
            } => self.page_mut(&window)?.passthrough = passthrough,
            WindowRequest::Press(window) => {
                if !self.is_shown(&window) {
                    return Err(WindowError::NotShown(window));
                }
                self.pressed = Some(window);
            }
            WindowRequest::BackDeclined(window) => self.decline_back(window)?,
            WindowRequest::AppEnded(app) => self.end_app(&app),
        }
        self.reconcile();
        Ok(())
    }

    pub fn open_app(&mut self, app: A, first_page: PageNumber) {
        self.open_stack(PageWindow::new(app, first_page, None));
    }

    pub fn open_app_handling_back(&mut self, app: A, first_page: PageNumber) {
        self.open_stack(PageWindow {
            handles_back: true,
            ..PageWindow::new(app, first_page, None)
        });
    }

    fn open_stack(&mut self, bottom: PageWindow<A>) {
        let at = self.stack_place(&bottom.app).unwrap_or_else(|| {
            self.stacks.push(AppStack::new(bottom));
            self.stacks.len().saturating_sub(1)
        });
        self.raise(at);
    }

    pub fn show_launcher(&mut self) {
        self.launcher_shown = true;
        self.minimize_stacks();
    }

    pub const fn hide_launcher(&mut self) {
        self.launcher_shown = false;
    }

    pub fn show_home(&mut self) {
        self.launcher_shown = false;
        self.minimize_stacks();
    }

    fn minimize_stacks(&mut self) {
        self.home_in_front = !self.stacks.is_empty();
    }

    fn open_page(
        &mut self,
        from: &ShellWindow<A>,
        name: PageName,
        page: PageNumber,
    ) -> Result<(), WindowError<A>> {
        if !self.is_shown(from) {
            return Err(WindowError::NotShown(from.clone()));
        }
        let app = self
            .app_of(from)
            .cloned()
            .ok_or_else(|| WindowError::NotOpen(from.clone()))?;
        let opened = PageWindow::new(app.clone(), page, Some(name));
        let at = if let Some(at) = self.stack_place(&app) {
            let stack = &mut self.stacks[at];
            if stack.page_count() >= MAX_PAGES {
                return Err(WindowError::TooManyPages(app));
            }
            if stack.page(page).is_some() {
                return Err(WindowError::PageOpen(opened.window()));
            }
            stack.push(opened);
            at
        } else {
            self.stacks.push(AppStack::new(opened));
            self.stacks.len().saturating_sub(1)
        };
        self.raise(at);
        Ok(())
    }

    fn end_app(&mut self, app: &A) {
        self.close_app(app);
        if let Some(home) = self.home.as_mut().filter(|home| home.app == *app) {
            home.handles_back = false;
        }
        for card in self.cards.iter_mut().filter(|card| card.app == *app) {
            card.handles_back = false;
        }
    }

    fn close(&mut self, window: ShellWindow<A>) -> Result<(), WindowError<A>> {
        if !self.is_open(&window) {
            return Err(WindowError::NotOpen(window));
        }
        match window {
            ShellWindow::Home(_) | ShellWindow::Card(_) => Err(WindowError::NotClosable(window)),
            ShellWindow::Page { .. } => {
                self.close_page_of(&window);
                Ok(())
            }
        }
    }

    fn decline_back(&mut self, window: ShellWindow<A>) -> Result<(), WindowError<A>> {
        if !self.is_open(&window) {
            return Err(WindowError::NotOpen(window));
        }
        self.close_page_of(&window);
        Ok(())
    }

    fn close_page_of(&mut self, window: &ShellWindow<A>) {
        let ShellWindow::Page { app, page } = window else {
            return;
        };
        if let Some(at) = self.stack_place(app)
            && self.stacks[at].close_from(*page) == StackAfterClose::Closed
        {
            self.remove_stack(at);
        }
    }

    fn remove_stack(&mut self, at: usize) {
        let was_shown = !self.home_in_front && at + 1 == self.stacks.len();
        drop(self.stacks.remove(at));
        if was_shown {
            self.home_in_front = !self.stacks.is_empty();
        }
    }

    fn raise(&mut self, at: usize) {
        let stack = self.stacks.remove(at);
        self.stacks.push(stack);
        self.home_in_front = false;
        self.launcher_shown = false;
    }

    fn reconcile(&mut self) {
        self.home_in_front &= !self.stacks.is_empty();
        if let Some(pressed) = &self.pressed
            && !self.is_open(pressed)
        {
            self.pressed = None;
        }
    }

    fn handles_back(&self, window: &ShellWindow<A>) -> Option<bool> {
        match window {
            ShellWindow::Home(app) => (self.home.as_ref())
                .filter(|home| home.app == *app)
                .map(HomeWindow::handles_back),
            ShellWindow::Card(card) => self.card(card).map(CardWindow::handles_back),
            ShellWindow::Page { app, page } => self
                .stack_of(app)?
                .page(*page)
                .map(PageWindow::handles_back),
        }
    }

    fn handles_back_mut(&mut self, window: &ShellWindow<A>) -> Result<&mut bool, WindowError<A>> {
        let not_open = || WindowError::NotOpen(window.clone());
        match window {
            ShellWindow::Home(app) => (self.home.as_mut())
                .filter(|home| home.app == *app)
                .map(|home| &mut home.handles_back)
                .ok_or_else(not_open),
            ShellWindow::Card(card) => (self.cards.iter_mut())
                .find(|open| open.card == *card)
                .map(|open| &mut open.handles_back)
                .ok_or_else(not_open),
            ShellWindow::Page { .. } => Ok(&mut self.page_mut(window)?.handles_back),
        }
    }

    fn page_mut(&mut self, window: &ShellWindow<A>) -> Result<&mut PageWindow<A>, WindowError<A>> {
        let ShellWindow::Page { app, page } = window else {
            return Err(WindowError::NotAPage(window.clone()));
        };
        (self.stacks.iter_mut())
            .find(|stack| stack.app() == app)
            .and_then(|stack| stack.page_mut(*page))
            .ok_or_else(|| WindowError::NotOpen(window.clone()))
    }

    fn card(&self, card: &CardId) -> Option<&CardWindow<A>> {
        self.cards.iter().find(|open| open.card == *card)
    }

    fn stack_of(&self, app: &A) -> Option<&AppStack<A>> {
        self.stacks.iter().find(|stack| stack.app() == app)
    }

    fn stack_place(&self, app: &A) -> Option<usize> {
        self.stacks.iter().position(|stack| stack.app() == app)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WindowError<A> {
    NotOpen(ShellWindow<A>),
    NotShown(ShellWindow<A>),
    NotClosable(ShellWindow<A>),
    NotAPage(ShellWindow<A>),
    PageOpen(ShellWindow<A>),
    TooManyPages(A),
}

impl<A: Display> Display for WindowError<A> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotOpen(window) => write!(formatter, "{window} is not open"),
            Self::NotShown(window) => write!(formatter, "{window} is not shown"),
            Self::NotClosable(window) => write!(formatter, "{window} does not close"),
            Self::NotAPage(window) => write!(formatter, "{window} is not a page"),
            Self::PageOpen(window) => write!(formatter, "{window} is open already"),
            Self::TooManyPages(app) => {
                write!(formatter, "{app} has {MAX_PAGES} pages open already")
            }
        }
    }
}

impl<A: Debug + Display> Error for WindowError<A> {}
