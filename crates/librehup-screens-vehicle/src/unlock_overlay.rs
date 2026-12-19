// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Dp, Icon, Key, Material, Modifier, Role, Semantics, SemanticsMode, Shortcut,
    State, TextAlignment, Ui,
};
use librehup_language::Language;
use librehup_projection_api::{UnlockKey, UnlockPromptState};
use librehup_screens_controls::{
    compose_centered, compose_icon, compose_text, pill, state_layer, whole,
};
use librehup_screens_launcher::LaunchTarget;
use librehup_screens_theme::{TypeStyle, VehicleTheme};
use librehup_settings_core::AppAccessPolicy;
use librehup_shell_model::{HostedApp, PageNumber, ProviderId};
use librehup_templated_apps::TemplatedAppId;

use crate::unlock_gate::{AppUnlockGate, UnlockDotState, UnlockOutcome, UnlockStage};
use crate::words::Words;
use crate::{ShellApp, VehiclePart};

const OVERLAY_MARGIN: Dp = Dp::new(16.0);
const CARD_MAX_WIDTH: Dp = Dp::new(520.0);
const CARD_CORNERS: Dp = Dp::new(28.0);
const CARD_PADDING: Dp = Dp::new(24.0);
const CARD_GAP: Dp = Dp::new(14.0);
const LOCK_ICON: Dp = Dp::new(36.0);
const DOT_SIZE: Dp = Dp::new(24.0);
const DOT_GAP: Dp = Dp::new(20.0);
const CANCEL_MIN_WIDTH: Dp = Dp::new(160.0);
const CANCEL_HORIZONTAL: Dp = Dp::new(24.0);

pub(crate) const UNLOCK_CONFIRMATION_HOLD: Duration = Duration::from_millis(220);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum PendingUnlockAction {
    Launch(LaunchTarget),
    ShowOpenApp(ShellApp),
    ShowHomeApp(HostedApp),
    ApplyOpenApp {
        app: ProviderId,
        first_page: PageNumber,
    },
    OpenTemplatedApp(TemplatedAppId),
}

impl PendingUnlockAction {
    pub(crate) fn hosted_app(&self) -> Option<HostedApp> {
        match self {
            Self::Launch(LaunchTarget::Included(_)) | Self::ShowOpenApp(ShellApp::Included(_)) => {
                None
            }
            Self::Launch(LaunchTarget::Activity(activity)) => {
                Some(HostedApp::Activity(activity.clone()))
            }
            Self::Launch(LaunchTarget::Projected(provider))
            | Self::ApplyOpenApp { app: provider, .. } => {
                Some(HostedApp::Projected(provider.clone()))
            }
            Self::Launch(LaunchTarget::TemplatedApp(id)) | Self::OpenTemplatedApp(id) => {
                Some(HostedApp::TemplatedApp(id.clone()))
            }
            Self::ShowOpenApp(ShellApp::Hosted(app)) | Self::ShowHomeApp(app) => Some(app.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UnlockOrigin {
    Launcher,
    Direct,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PendingUnlock {
    pub action: PendingUnlockAction,
    pub app_name: String,
    pub origin: UnlockOrigin,
    pub gate: AppUnlockGate,
    pub confirmation_remaining: Option<Duration>,
}

#[derive(Clone, Default)]
pub(crate) struct AuthorizedProjectedOpens(Rc<RefCell<BTreeSet<ProviderId>>>);

impl AuthorizedProjectedOpens {
    pub(crate) fn authorize(&self, app: ProviderId) {
        self.0.borrow_mut().extend([app]);
    }

    pub(crate) fn take(&self, app: &ProviderId) -> bool {
        self.0.borrow_mut().remove(app)
    }

    pub(crate) fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

#[derive(Clone)]
pub(crate) struct UnlockOverlay {
    pending: State<Option<PendingUnlock>>,
    on_prompt: Rc<dyn Fn(UnlockPromptState)>,
    authorized_projected_opens: AuthorizedProjectedOpens,
}

impl UnlockOverlay {
    pub(crate) fn new(on_prompt: Box<dyn Fn(UnlockPromptState)>) -> Self {
        Self {
            pending: State::new(None),
            on_prompt: Rc::from(on_prompt),
            authorized_projected_opens: AuthorizedProjectedOpens::default(),
        }
    }

    pub(crate) fn authorized_projected_opens(&self) -> AuthorizedProjectedOpens {
        self.authorized_projected_opens.clone()
    }

    pub(crate) fn is_open(&self) -> bool {
        self.pending.peek_with(Option::is_some)
    }

    pub(crate) fn open(&self, action: PendingUnlockAction, app_name: String, origin: UnlockOrigin) {
        let was_open = self.pending.peek_with(Option::is_some);
        self.pending.set(Some(PendingUnlock {
            action,
            app_name,
            origin,
            gate: AppUnlockGate::new(),
            confirmation_remaining: None,
        }));
        if !was_open {
            (self.on_prompt)(UnlockPromptState::Active);
        }
    }

    pub(crate) fn dismiss(&self) {
        self.authorized_projected_opens.clear();
        if self.pending.peek_with(Option::is_some) {
            self.pending.set(None);
            (self.on_prompt)(UnlockPromptState::Inactive);
        }
    }

    pub(crate) fn dismiss_if_open(&self) -> bool {
        if self.pending.peek_with(Option::is_some) {
            self.dismiss();
            true
        } else {
            false
        }
    }

    pub(crate) fn dismiss_launcher_origin(&self) {
        let from_launcher = self.pending.peek_with(|pending| {
            pending
                .as_ref()
                .is_some_and(|shown| shown.origin == UnlockOrigin::Launcher)
        });
        if from_launcher {
            self.dismiss();
        }
    }

    pub(crate) fn follow_policy(&self, policy: &AppAccessPolicy) {
        let still_locked = self.pending.peek_with(|pending| {
            pending
                .as_ref()
                .and_then(|shown| shown.action.hosted_app())
                .is_some_and(|app| policy.is_locked(&app))
        });
        if !still_locked {
            self.dismiss();
        }
    }

    pub(crate) fn press_key(&self, key: UnlockKey) -> bool {
        let Some(mut current) = self.pending.peek() else {
            return false;
        };
        if current.gate.stage() == UnlockStage::Unlocked {
            return true;
        }
        match current.gate.press(key) {
            UnlockOutcome::Pending => {
                self.pending.set(Some(current));
            }
            UnlockOutcome::Unlocked => {
                current.confirmation_remaining = Some(UNLOCK_CONFIRMATION_HOLD);
                self.pending.set(Some(current));
            }
            UnlockOutcome::Dismissed => {
                self.authorized_projected_opens.clear();
                self.pending.set(None);
                (self.on_prompt)(UnlockPromptState::Inactive);
            }
        }
        true
    }

    pub(crate) fn advance(&self, passed: Duration) -> Option<PendingUnlockAction> {
        let mut current = self.pending.peek()?;
        let remaining = current.confirmation_remaining?;
        let left = remaining.saturating_sub(passed);
        if left.is_zero() {
            self.pending.set(None);
            (self.on_prompt)(UnlockPromptState::Inactive);
            Some(current.action)
        } else {
            current.confirmation_remaining = Some(left);
            self.pending.set(Some(current));
            None
        }
    }

    pub(crate) fn confirmation_remaining(&self) -> Option<Duration> {
        self.pending.peek_with(|pending| {
            pending
                .as_ref()
                .and_then(|shown| shown.confirmation_remaining)
        })
    }

    pub(crate) fn current(&self) -> Option<PendingUnlock> {
        self.pending.get()
    }

    pub(crate) fn compose(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        lock_icon: &'static Icon,
        language: Language,
        in_content: &Modifier,
        pending: &PendingUnlock,
    ) {
        let words = Words::of(language);
        let layer = whole().modal().semantics(Semantics {
            role: Some(Role::Dialog),
            name: Some(words.app_locked_title.to_owned()),
            ..Semantics::default()
        });
        ui.stack(layer, |ui| {
            let escaping = self.clone();
            ui.on_shortcut(Shortcut::key(Key::Escape), move || escaping.dismiss());
            let scrim_dismiss = self.clone();
            let scrim = whole()
                .tag(VehiclePart::UnlockScrim.tag())
                .material(theme.frost(), Dp::ZERO)
                .on_activate(move |_| scrim_dismiss.dismiss())
                .focusable(false)
                .semantics(Semantics {
                    mode: SemanticsMode::Hidden,
                    ..Semantics::default()
                });
            ui.stack(scrim, |_| {});
            let room = in_content.clone().padding(OVERLAY_MARGIN);
            compose_centered(ui, room, |ui| {
                self.compose_card(ui, theme, lock_icon, words, pending);
            });
        });
    }

    fn compose_card(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        lock_icon: &'static Icon,
        words: &Words,
        pending: &PendingUnlock,
    ) {
        let colors = theme.colors;
        let typography = theme.typography;
        let centered = |style: TypeStyle| TypeStyle {
            alignment: TextAlignment::Center,
            ..style
        };
        let card_material = theme.elevation().floating(Material::new(colors.raised));
        let card = Modifier::new()
            .tag(VehiclePart::UnlockCard.tag())
            .max_width(CARD_MAX_WIDTH)
            .material(card_material, CARD_CORNERS)
            .clip(CARD_CORNERS);
        ui.scroll(Axis::Vertical, card, |ui| {
            let body = Modifier::new()
                .fill_max_width()
                .padding(CARD_PADDING)
                .align_items(Align::Center)
                .gap(CARD_GAP);
            ui.column(body, |ui| {
                compose_icon(ui, lock_icon, LOCK_ICON, colors.primary, Modifier::new());
                compose_text(
                    ui,
                    &pending.app_name,
                    centered(typography.app_name),
                    colors.on_surface,
                    Modifier::new().fill_max_width(),
                );
                compose_text(
                    ui,
                    words.app_locked_title,
                    centered(typography.title_medium),
                    colors.on_surface_variant,
                    Modifier::new().fill_max_width(),
                );
                let (first_dot, second_dot) = pending.gate.dots();
                let dots_row = Modifier::new().align_items(Align::Center).gap(DOT_GAP);
                ui.row(dots_row, |ui| {
                    compose_dot(ui, VehiclePart::UnlockDotFirst, first_dot, theme);
                    compose_dot(ui, VehiclePart::UnlockDotSecond, second_dot, theme);
                });
                compose_text(
                    ui,
                    words.app_locked_unlock_hint,
                    centered(typography.body_large),
                    colors.on_surface,
                    Modifier::new().fill_max_width(),
                );
                self.compose_cancel_button(ui, theme, words.app_locked_cancel);
            });
        });
    }

    fn compose_cancel_button(&self, ui: &mut Ui, theme: &VehicleTheme, label: &str) {
        let cancel_dismiss = self.clone();
        let touch = theme.spacing.touch;
        let cancel_button = Modifier::new()
            .tag(VehiclePart::UnlockCancel.tag())
            .clip(pill(touch))
            .background(theme.colors.neutral_container)
            .then(state_layer(theme.colors.on_surface, pill(touch)));
        ui.button(
            cancel_button,
            move || cancel_dismiss.dismiss(),
            |ui| {
                let label_box = Modifier::new()
                    .min_size(CANCEL_MIN_WIDTH, touch)
                    .padding_xy(CANCEL_HORIZONTAL, Dp::ZERO);
                compose_centered(ui, label_box, |ui| {
                    compose_text(
                        ui,
                        label,
                        theme.typography.control,
                        theme.colors.on_surface,
                        Modifier::new(),
                    );
                });
            },
        );
    }
}

fn compose_dot(ui: &mut Ui, part: VehiclePart, state: UnlockDotState, theme: &VehicleTheme) {
    let dot = Modifier::new()
        .tag(part.tag())
        .size(DOT_SIZE, DOT_SIZE)
        .clip(pill(DOT_SIZE));
    let dot = match state {
        UnlockDotState::Active => dot.background(theme.colors.primary),
        UnlockDotState::Inactive => dot.background(theme.colors.neutral_container),
    };
    ui.space(dot);
}
