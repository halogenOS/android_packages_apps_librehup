// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Align, Arrangement, Axis, Color, Dp, FONT_ROLES, FontRole, Modifier, Role, Semantics,
    SemanticsMode, Sp, State, TextStyle, Ui,
};

use crate::vehicle_frame_timing::RedrawTrigger;
use crate::words::Words;

const SAFE_BACKGROUND: Color = Color::rgb(0x0012_1212);
const SAFE_TEXT: Color = Color::rgb(0x00ff_ffff);
const SAFE_BUTTON_FILL: Color = Color::rgb(0x002d_5f9a);
const SAFE_TEXT_SIZE: Sp = Sp::new(28.0);
const SAFE_BUTTON_TEXT_SIZE: Sp = Sp::new(24.0);
const SAFE_GAP: Dp = Dp::new(24.0);
const SAFE_BUTTON_PADDING_X: Dp = Dp::new(32.0);
const SAFE_BUTTON_PADDING_Y: Dp = Dp::new(16.0);
const SAFE_BUTTON_CORNERS: Dp = Dp::new(12.0);

#[derive(Clone)]
pub(crate) struct SafeModeCounter {
    taps: State<u64>,
    words: &'static Words,
}

impl SafeModeCounter {
    pub(crate) fn new(words: &'static Words) -> Self {
        Self {
            taps: State::new(0),
            words,
        }
    }

    pub(crate) fn count(&self) -> u64 {
        self.taps.get()
    }

    pub(crate) fn increment(&self) {
        self.taps.update(|count| *count = count.saturating_add(1));
    }

    pub(crate) fn label(&self) -> String {
        self.words.safe_mode_taps.with(self.count())
    }

    pub(crate) fn compose(&self, ui: &mut Ui, redraw: &RedrawTrigger) {
        redraw.track();
        let fonts = ui.local(&FONT_ROLES);
        let text_style = TextStyle::in_font(fonts.get(FontRole::Body), SAFE_TEXT_SIZE, SAFE_TEXT);
        let button_style =
            TextStyle::in_font(fonts.get(FontRole::Label), SAFE_BUTTON_TEXT_SIZE, SAFE_TEXT);

        let root = Modifier::new()
            .fill_max_width()
            .fill_max_height()
            .background(SAFE_BACKGROUND)
            .align_items(Align::Center)
            .gap(SAFE_GAP);

        let counter = self.clone();
        let button = Modifier::new()
            .clip(SAFE_BUTTON_CORNERS)
            .background(SAFE_BUTTON_FILL)
            .padding_xy(SAFE_BUTTON_PADDING_X, SAFE_BUTTON_PADDING_Y)
            .on_activate(move |_| counter.increment())
            .semantics(Semantics {
                role: Some(Role::Button),
                mode: SemanticsMode::MergeDescendants,
                ..Semantics::default()
            });

        ui.layout(Axis::Vertical, root, |ui| {
            ui.layout(Arrangement::Overlay, Modifier::new().weight(1.0), |_| {});
            ui.text(self.label(), Modifier::new().text_style(text_style));
            ui.layout(Arrangement::Overlay, button, |ui| {
                ui.text(
                    self.words.safe_mode_tap_button,
                    Modifier::new().text_style(button_style),
                );
            });
            ui.layout(Arrangement::Overlay, Modifier::new().weight(1.0), |_| {});
        });
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::time::Duration;

    use lavashell_core::geometry::{Size, Viewport};
    use lavashell_core::platform::PlatformFacts;
    use lavashell_core::prelude::{InputEvent, InputTime, Role, TouchId, TouchSample};
    use lavashell_core::scene::tree::Change;
    use lavashell_core::scene::{ChangeSink, SinkId, TextStyle};
    use lavashell_core::units::{Density, Dp};
    use lavashell_core::view::{TextMeasurer, View, frame_into};
    use librehup_language::Language;

    use super::SafeModeCounter;
    use crate::vehicle_frame_timing::RedrawTrigger;
    use crate::words::Words;

    struct SimpleText;

    impl TextMeasurer for SimpleText {
        fn measure(&mut self, text: &str, style: &TextStyle<Dp>, _width: Dp) -> Size {
            let line = style.size.get();
            let chars = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
            let width = f64::from(chars) * (line * 0.5);
            Size::new(Dp::new(width.max(line)), Dp::new(line))
        }
    }

    #[derive(Default)]
    struct NullSink {
        id: SinkId,
    }

    impl ChangeSink for NullSink {
        type Error = Infallible;

        fn id(&self) -> SinkId {
            self.id.clone()
        }

        fn change(&mut self, _change: Change) -> Result<(), Infallible> {
            Ok(())
        }

        fn end_frame(&mut self) -> Result<(), Infallible> {
            Ok(())
        }

        fn restart(&mut self) -> Result<(), Infallible> {
            Ok(())
        }
    }

    fn text_nodes(view: &View) -> Vec<String> {
        view.accessibility()
            .nodes
            .values()
            .filter(|node| node.role == Role::Text)
            .filter_map(|node| node.name.clone())
            .collect()
    }

    #[test]
    fn counter_starts_at_zero_and_increments_on_button_touch() {
        let words = Words::of(Language::En);
        let counter = SafeModeCounter::new(words);
        let redraw = RedrawTrigger::new();
        let shown = counter.clone();
        let tracked = redraw.clone();
        let mut view = View::new(PlatformFacts::default(), move |ui| {
            shown.compose(ui, &tracked);
        });
        let viewport = Viewport {
            size: Size::new(Dp::new(800.0), Dp::new(480.0)),
            density: Density::ONE,
        };
        let mut text = SimpleText;
        let mut sink = NullSink::default();

        assert!(frame_into(&mut view, viewport, &mut text, &mut sink).is_ok());
        assert_eq!(counter.count(), 0);
        assert!(text_nodes(&view).contains(&"Safe mode — taps: 0".to_owned()));

        let button_center = view
            .accessibility()
            .nodes
            .values()
            .find(|node| {
                node.role == Role::Button
                    && node.name.as_deref() == Some(words.safe_mode_tap_button)
            })
            .map(|node| node.bounds.center());
        assert!(button_center.is_some());
        let Some(center) = button_center else {
            return;
        };

        let finger = TouchId { seat: 0, point: 1 };
        view.input(InputEvent::TouchDown(TouchSample::finger(
            finger,
            center,
            InputTime(Duration::from_millis(10)),
        )));
        view.input(InputEvent::TouchUp(TouchSample::finger(
            finger,
            center,
            InputTime(Duration::from_millis(20)),
        )));

        assert_eq!(counter.count(), 1);
        assert!(view.needs_compose());
        assert!(frame_into(&mut view, viewport, &mut text, &mut sink).is_ok());
        assert!(text_nodes(&view).contains(&"Safe mode — taps: 1".to_owned()));
        assert!(!view.needs_compose());

        view.input(InputEvent::TouchDown(TouchSample::finger(
            finger,
            center,
            InputTime(Duration::from_millis(30)),
        )));
        view.input(InputEvent::TouchUp(TouchSample::finger(
            finger,
            center,
            InputTime(Duration::from_millis(40)),
        )));

        assert_eq!(counter.count(), 2);
        assert!(frame_into(&mut view, viewport, &mut text, &mut sink).is_ok());
        assert!(text_nodes(&view).contains(&"Safe mode — taps: 2".to_owned()));

        redraw.request();
        assert!(view.needs_compose());
    }

    #[test]
    fn counter_renders_localized_german_copy() {
        let words = Words::of(Language::De);
        let counter = SafeModeCounter::new(words);
        let redraw = RedrawTrigger::new();
        let shown = counter.clone();
        let tracked = redraw.clone();
        let mut view = View::new(PlatformFacts::default(), move |ui| {
            shown.compose(ui, &tracked);
        });
        let viewport = Viewport {
            size: Size::new(Dp::new(800.0), Dp::new(480.0)),
            density: Density::ONE,
        };
        let mut text = SimpleText;
        let mut sink = NullSink::default();

        assert!(frame_into(&mut view, viewport, &mut text, &mut sink).is_ok());
        assert!(text_nodes(&view).contains(&"Abgesicherter Modus – Berührungen: 0".to_owned()));
        assert!(
            view.accessibility().nodes.values().any(|node| {
                node.role == Role::Button && node.name.as_deref() == Some("Tippen")
            })
        );
    }
}
