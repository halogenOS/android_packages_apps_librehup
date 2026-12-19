// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_driver::DriverEvent;
use librehup_aap_input::{DisabledReason, Event as InputEvent, Key, KeyEvent};
use librehup_media_core::MediaAction;
use librehup_projection_api::{UnlockKey, UnlockPromptState};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KeyEventNote {
    InputReady,
    InputDisabled(DisabledReason),
    UnboundMediaKey { action: MediaAction, down: bool },
}

pub(crate) fn key_event_note(event: &DriverEvent) -> Option<KeyEventNote> {
    let DriverEvent::Session(event) = event else {
        return None;
    };
    match event.get::<InputEvent>()? {
        InputEvent::Ready => Some(KeyEventNote::InputReady),
        InputEvent::Disabled(reason) => Some(KeyEventNote::InputDisabled(*reason)),
        InputEvent::Key(KeyEvent {
            key: Key::Media(action),
            down,
            bound: false,
            ..
        }) => Some(KeyEventNote::UnboundMediaKey {
            action: *action,
            down: *down,
        }),
        InputEvent::Key(_) | InputEvent::Pointer(_) | InputEvent::TouchDropped(_) => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KeyRouting {
    Media(MediaAction),
    Unlock(UnlockKey),
}

#[must_use]
pub(crate) fn route_key(event: &DriverEvent, prompt: UnlockPromptState) -> Option<KeyRouting> {
    let wanted = media_request(event)?;
    match (prompt, wanted) {
        (UnlockPromptState::Active, MediaAction::SkipToPrevious) => {
            Some(KeyRouting::Unlock(UnlockKey::Previous))
        }
        (UnlockPromptState::Active, MediaAction::SkipToNext) => {
            Some(KeyRouting::Unlock(UnlockKey::Next))
        }
        (_, action) => Some(KeyRouting::Media(action)),
    }
}

#[must_use]
pub(crate) const fn fallback_media_action(key: UnlockKey) -> MediaAction {
    match key {
        UnlockKey::Previous => MediaAction::SkipToPrevious,
        UnlockKey::Next => MediaAction::SkipToNext,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct UnlockPromptTracker<R> {
    active_run: Option<R>,
    state: UnlockPromptState,
}

impl<R> Default for UnlockPromptTracker<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R> UnlockPromptTracker<R> {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            active_run: None,
            state: UnlockPromptState::Inactive,
        }
    }
}

impl<R: Copy + Eq> UnlockPromptTracker<R> {
    pub(crate) fn update(&mut self, current_run: Option<R>, from_run: R, state: UnlockPromptState) {
        if current_run == Some(from_run) {
            self.active_run = Some(from_run);
            self.state = state;
        }
    }

    #[must_use]
    pub(crate) fn state(&self, current_run: Option<R>) -> UnlockPromptState {
        if current_run.is_some() && self.active_run == current_run {
            self.state
        } else {
            UnlockPromptState::Inactive
        }
    }
}

fn media_request(event: &DriverEvent) -> Option<MediaAction> {
    let DriverEvent::Session(event) = event else {
        return None;
    };
    match event.get::<InputEvent>() {
        Some(InputEvent::Key(key)) => key.media_action(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use librehup_aap_driver::{DriverEvent, SessionEvent};
    use librehup_aap_input::{DisabledReason, Event as InputEvent, Key, KeyEvent};
    use librehup_aap_media::VideoEvent;
    use librehup_media_core::MediaAction;
    use librehup_projection_api::{UnlockKey, UnlockPromptState};

    use super::{
        KeyEventNote, KeyRouting, UnlockPromptTracker, fallback_media_action, key_event_note,
        media_request, route_key,
    };

    fn key(key: Key, down: bool, bound: bool) -> DriverEvent {
        DriverEvent::Session(SessionEvent::new(InputEvent::Key(KeyEvent {
            key,
            down,
            long_press: None,
            bound,
        })))
    }

    #[test]
    fn a_released_media_key_of_the_vehicle_requests_its_action() {
        let pause = Key::Media(MediaAction::Pause);

        assert_eq!(
            media_request(&key(pause, false, true)),
            Some(MediaAction::Pause)
        );
        assert_eq!(media_request(&key(pause, true, true)), None);
        assert_eq!(media_request(&key(pause, false, false)), None);
    }

    #[test]
    fn the_keys_of_the_vehicle_screen_and_other_keys_request_no_media_action() {
        for other in [Key::Back, Key::NowPlaying, Key::Other(23)] {
            assert_eq!(media_request(&key(other, false, true)), None);
        }
    }

    #[test]
    fn an_event_of_another_service_requests_nothing() {
        let video = DriverEvent::Session(SessionEvent::new(VideoEvent::OpenRefused));

        assert_eq!(media_request(&video), None);
        assert_eq!(key_event_note(&video), None);
    }

    #[test]
    fn input_lifecycle_and_unbound_media_keys_produce_diagnostic_notes() {
        let ready = DriverEvent::Session(SessionEvent::new(InputEvent::Ready));
        let disabled = DriverEvent::Session(SessionEvent::new(InputEvent::Disabled(
            DisabledReason::KeyBindingRefused,
        )));
        let unbound_next = key(Key::Media(MediaAction::SkipToNext), false, false);
        let bound_next = key(Key::Media(MediaAction::SkipToNext), false, true);
        let unbound_back = key(Key::Back, false, false);

        assert_eq!(key_event_note(&ready), Some(KeyEventNote::InputReady));
        assert_eq!(
            key_event_note(&disabled),
            Some(KeyEventNote::InputDisabled(
                DisabledReason::KeyBindingRefused
            ))
        );
        assert_eq!(
            key_event_note(&unbound_next),
            Some(KeyEventNote::UnboundMediaKey {
                action: MediaAction::SkipToNext,
                down: false,
            })
        );
        assert_eq!(key_event_note(&bound_next), None);
        assert_eq!(key_event_note(&unbound_back), None);
    }

    #[test]
    fn inactive_unlock_prompt_routes_skip_and_media_keys_to_media_control() {
        let prev = key(Key::Media(MediaAction::SkipToPrevious), false, true);
        let next = key(Key::Media(MediaAction::SkipToNext), false, true);
        let toggle = key(Key::Media(MediaAction::PlayPause), false, true);

        assert_eq!(
            route_key(&prev, UnlockPromptState::Inactive),
            Some(KeyRouting::Media(MediaAction::SkipToPrevious))
        );
        assert_eq!(
            route_key(&next, UnlockPromptState::Inactive),
            Some(KeyRouting::Media(MediaAction::SkipToNext))
        );
        assert_eq!(
            route_key(&toggle, UnlockPromptState::Inactive),
            Some(KeyRouting::Media(MediaAction::PlayPause))
        );
    }

    #[test]
    fn active_unlock_prompt_intercepts_previous_and_next_while_keeping_other_media_keys() {
        let prev = key(Key::Media(MediaAction::SkipToPrevious), false, true);
        let next = key(Key::Media(MediaAction::SkipToNext), false, true);
        let prev_down = key(Key::Media(MediaAction::SkipToPrevious), true, true);
        let toggle = key(Key::Media(MediaAction::PlayPause), false, true);
        let play = key(Key::Media(MediaAction::Play), false, true);
        let pause = key(Key::Media(MediaAction::Pause), false, true);

        assert_eq!(
            route_key(&prev, UnlockPromptState::Active),
            Some(KeyRouting::Unlock(UnlockKey::Previous))
        );
        assert_eq!(
            route_key(&next, UnlockPromptState::Active),
            Some(KeyRouting::Unlock(UnlockKey::Next))
        );
        assert_eq!(route_key(&prev_down, UnlockPromptState::Active), None);
        assert_eq!(
            route_key(&toggle, UnlockPromptState::Active),
            Some(KeyRouting::Media(MediaAction::PlayPause))
        );
        assert_eq!(
            route_key(&play, UnlockPromptState::Active),
            Some(KeyRouting::Media(MediaAction::Play))
        );
        assert_eq!(
            route_key(&pause, UnlockPromptState::Active),
            Some(KeyRouting::Media(MediaAction::Pause))
        );
    }

    #[test]
    fn fallback_media_action_maps_stray_unlock_keys_back_to_track_skips() {
        assert_eq!(
            fallback_media_action(UnlockKey::Previous),
            MediaAction::SkipToPrevious
        );
        assert_eq!(
            fallback_media_action(UnlockKey::Next),
            MediaAction::SkipToNext
        );
    }

    #[test]
    fn retiring_run_shutdown_never_clobbers_a_newer_runs_active_prompt() {
        let mut tracker = UnlockPromptTracker::<u64>::new();
        assert_eq!(tracker.state(None), UnlockPromptState::Inactive);
        assert_eq!(tracker.state(Some(1)), UnlockPromptState::Inactive);

        tracker.update(Some(1), 1, UnlockPromptState::Active);
        assert_eq!(tracker.state(Some(1)), UnlockPromptState::Active);

        assert_eq!(tracker.state(Some(2)), UnlockPromptState::Inactive);
        tracker.update(Some(2), 2, UnlockPromptState::Active);
        assert_eq!(tracker.state(Some(2)), UnlockPromptState::Active);

        tracker.update(Some(2), 1, UnlockPromptState::Inactive);
        assert_eq!(tracker.state(Some(2)), UnlockPromptState::Active);

        assert_eq!(tracker.state(None), UnlockPromptState::Inactive);
    }
}
