// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::mem;
use std::rc::Rc;

use lavashell_core::prelude::{
    Arrangement, ImageFit, Modifier, PointerId, PointerInput, PointerPhase, Size, State,
    StreamImage, Ui,
};
use librehup_hosted_windows::{Finger, TouchPhase, WindowTouch};
use librehup_screens_theme::VehicleTheme;
use librehup_screens_vehicle_home::{
    CardContents, FixedCardContent, FixedFrame, ShownContent, WindowContents,
};
use librehup_shell_model::{HostedApp, ShellWindow};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct HostedWindowContents {
    contents: BTreeMap<ShellWindow<HostedApp>, Rc<HostedWindowContent>>,
}

pub struct ShownWindows {
    pub cards: CardContents,
    pub windows: WindowContents,
}

impl HostedWindowContents {
    pub fn show(
        &mut self,
        windows: impl IntoIterator<Item = (ShellWindow<HostedApp>, Option<Size>)>,
        on_touch: impl Fn(&ShellWindow<HostedApp>, WindowTouch) + 'static,
    ) -> ShownWindows {
        let on_touch = Rc::new(on_touch);
        let mut earlier = mem::take(&mut self.contents);
        let listed: Vec<(
            ShellWindow<HostedApp>,
            Option<Size>,
            Rc<HostedWindowContent>,
        )> = (windows.into_iter())
            .map(|(window, requested)| {
                let content = earlier.remove(&window).unwrap_or_else(|| {
                    let (on_touch, touched) = (Rc::clone(&on_touch), window.clone());
                    Rc::new(HostedWindowContent::new(move |touch| {
                        on_touch(&touched, touch);
                    }))
                });
                (window, requested, content)
            })
            .collect();
        self.contents = (listed.iter())
            .map(|(window, _, content)| (window.clone(), Rc::clone(content)))
            .collect();
        let mut cards = Vec::new();
        let mut windows = Vec::new();
        for (window, requested, content) in listed {
            let content: Rc<dyn FixedCardContent> = content;
            match window {
                ShellWindow::Card(card) => {
                    cards.push((card, ShownContent::Fixed { requested, content }));
                }
                ShellWindow::Home(_) | ShellWindow::Page { .. } => windows.push((window, content)),
            }
        }
        ShownWindows {
            cards: cards.into_iter().collect(),
            windows: windows.into_iter().collect(),
        }
    }

    pub fn show_frame(&self, window: &ShellWindow<HostedApp>, frame: Option<StreamImage>) {
        if let Some(content) = self.contents.get(window) {
            content.show_frame(frame);
        }
    }
}

pub struct HostedWindowContent {
    frame: State<Option<StreamImage>>,
    on_touch: Rc<dyn Fn(WindowTouch)>,
    fingers: Rc<RefCell<FingerSlots>>,
}

impl HostedWindowContent {
    #[must_use]
    pub fn new(on_touch: impl Fn(WindowTouch) + 'static) -> Self {
        Self {
            frame: State::new(None),
            on_touch: Rc::new(on_touch),
            fingers: Rc::default(),
        }
    }

    pub fn show_frame(&self, frame: Option<StreamImage>) {
        self.frame.set_if_changed(frame);
    }
}

impl FixedCardContent for HostedWindowContent {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme, frame: &FixedFrame) {
        let pixels = frame.pixels;
        let (image, letterbox) = (self.frame.get(), theme.colors.letterbox);
        let (on_touch, fingers) = (Rc::clone(&self.on_touch), Rc::clone(&self.fingers));
        let touches = move |input: PointerInput| {
            let Some(finger) = fingers.borrow_mut().follow(input.pointer, input.phase) else {
                return;
            };
            on_touch(WindowTouch {
                finger,
                phase: touch_phase(input.phase),
                x: input.position.x / input.size.width * f64::from(pixels.width),
                y: input.position.y / input.size.height * f64::from(pixels.height),
            });
        };
        let whole = Modifier::new().fill_max_width().fill_max_height();
        let window = whole.clone().background(letterbox).on_pointer(touches);
        ui.layout(Arrangement::Overlay, window, |ui| {
            if let Some(image) = image {
                ui.stream(image, Size::ZERO, ImageFit::contain(), whole);
            }
        });
    }
}

#[derive(Default)]
struct FingerSlots(Vec<Option<PointerId>>);

impl FingerSlots {
    fn follow(&mut self, pointer: PointerId, phase: PointerPhase) -> Option<Finger> {
        let slot = match phase {
            PointerPhase::Pressed => self.press(pointer),
            PointerPhase::Moved | PointerPhase::Released | PointerPhase::Cancelled => {
                self.0.iter().position(|held| *held == Some(pointer))
            }
        }?;
        if matches!(phase, PointerPhase::Released | PointerPhase::Cancelled) {
            self.lift(slot);
        }
        u8::try_from(slot).ok().map(Finger::new)
    }

    fn press(&mut self, pointer: PointerId) -> Option<usize> {
        if self.0.contains(&Some(pointer)) {
            return None;
        }
        let free = (self.0.iter_mut().enumerate()).find(|(_, held)| held.is_none());
        if let Some((slot, held)) = free {
            *held = Some(pointer);
            return Some(slot);
        }
        self.0.push(Some(pointer));
        Some(self.0.len() - 1)
    }

    fn lift(&mut self, slot: usize) {
        if let Some(held) = self.0.get_mut(slot) {
            *held = None;
        }
        let held_slots = (self.0.iter().rposition(Option::is_some)).map_or(0, |last| last + 1);
        self.0.truncate(held_slots);
    }
}

const fn touch_phase(phase: PointerPhase) -> TouchPhase {
    match phase {
        PointerPhase::Pressed => TouchPhase::Down,
        PointerPhase::Moved => TouchPhase::Move,
        PointerPhase::Released => TouchPhase::Up,
        PointerPhase::Cancelled => TouchPhase::Cancel,
    }
}
