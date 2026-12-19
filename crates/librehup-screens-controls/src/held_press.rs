// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use lavashell_components::UiExt;
use lavashell_core::constant;
use lavashell_core::platform::LONG_PRESS;
use lavashell_core::prelude::{
    Derived, InteractionState, Key, Modifier, Motion, Positive, Shortcut, State, Timer, Ui,
};

const HELD_PRESS: &str = "held press";
pub const HELD_PRESS_SCALE: Positive = constant!(Positive::try_new(0.94));

const CONTEXT_MENU_KEYS: [Shortcut; 2] = [
    Shortcut::key(Key::Menu),
    Shortcut {
        key: Key::F10,
        control: false,
        shift: true,
        alt: false,
    },
];

pub struct PressActions<T, H> {
    pub tap: T,
    pub hold: H,
}

#[derive(Clone)]
pub struct PressFeedback {
    pressing: Derived<bool>,
}

impl PressFeedback {
    #[must_use]
    pub fn is_pressing(&self) -> bool {
        self.pressing.get()
    }

    pub fn scale(&self, modifier: Modifier) -> Modifier {
        if self.is_pressing() {
            modifier.visual_scale(HELD_PRESS_SCALE)
        } else {
            modifier
        }
    }
}

pub fn compose_holdable_button<T, H>(
    ui: &mut Ui,
    modifier: Modifier,
    actions: PressActions<T, H>,
    content: impl FnOnce(&mut Ui, PressFeedback),
) where
    T: FnMut() + 'static,
    H: Fn() + 'static,
{
    let PressActions { mut tap, hold } = actions;
    let hold: Rc<dyn Fn()> = Rc::new(hold);
    let press = held_press_of_next_button(ui, Rc::clone(&hold));
    let feedback = PressFeedback {
        pressing: press.pressing.clone(),
    };
    let held_by_key = Rc::clone(&hold);
    let followed = Modifier::new()
        .track_interaction(press.interaction.clone())
        .on_context(move |_| hold())
        .on_key(move |shortcut| {
            let opens_menu = CONTEXT_MENU_KEYS.contains(&shortcut);
            if opens_menu {
                held_by_key();
            }
            opens_menu
        });
    let following = press.clone();
    let lifted = move || match press.lift() {
        Lifted::BeforeHold => tap(),
        Lifted::AfterHold => {}
    };
    ui.button(followed.then(modifier), lifted, |ui| {
        ui.scoped(HELD_PRESS, Modifier::new(), move |ui| {
            let phase = following.phase.get();
            let pressing = following.interaction.with(|state| state.pointer.captured);
            following.follow(pressing, phase, ui.local(&LONG_PRESS));
        });
        content(ui, feedback);
    });
}

fn held_press_of_next_button(ui: &mut Ui, hold: Rc<dyn Fn()>) -> HeldPress {
    let button = ui.next_id();
    let motion = ui.motion().clone();
    let press = ui
        .state_of(button, HELD_PRESS, || {
            HeldPress::new(&motion, Rc::clone(&hold))
        })
        .peek();
    *press.hold.borrow_mut() = hold;
    press
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PressPhase {
    Released,
    Timing,
    Held,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Lifted {
    BeforeHold,
    AfterHold,
}

#[derive(Clone)]
struct HeldPress {
    interaction: State<InteractionState>,
    phase: State<PressPhase>,
    pressing: Derived<bool>,
    hold: Rc<RefCell<Rc<dyn Fn()>>>,
    timer: Timer,
}

impl HeldPress {
    fn new(motion: &Motion, hold: Rc<dyn Fn()>) -> Self {
        let interaction = State::new(InteractionState::default());
        let phase = State::new(PressPhase::Released);
        let pressing = {
            let (interaction, phase) = (interaction.clone(), phase.clone());
            Derived::new(move || {
                phase.get() != PressPhase::Held && interaction.with(|state| state.pointer.active)
            })
        };
        let hold = Rc::new(RefCell::new(hold));
        let timer = {
            let (interaction, phase, hold) = (interaction.clone(), phase.clone(), Rc::clone(&hold));
            motion.timer(move || {
                let on_button = interaction.peek_with(|state| state.pointer.active);
                if phase.peek() == PressPhase::Timing && on_button {
                    phase.set_if_changed(PressPhase::Held);
                    let on_hold = Rc::clone(&*hold.borrow());
                    on_hold();
                }
            })
        };
        Self {
            interaction,
            phase,
            pressing,
            hold,
            timer,
        }
    }

    fn follow(&self, pressing: bool, phase: PressPhase, long_press: Duration) {
        match (pressing, phase) {
            (true, PressPhase::Released) => {
                self.timer.start(long_press);
                self.phase.set_if_changed(PressPhase::Timing);
            }
            (false, PressPhase::Timing | PressPhase::Held) => {
                self.release();
            }
            (true, PressPhase::Timing | PressPhase::Held) | (false, PressPhase::Released) => {}
        }
    }

    fn lift(&self) -> Lifted {
        let lifted = match self.phase.peek() {
            PressPhase::Held => Lifted::AfterHold,
            PressPhase::Released | PressPhase::Timing => Lifted::BeforeHold,
        };
        self.release();
        lifted
    }

    fn release(&self) {
        self.timer.cancel();
        self.phase.set_if_changed(PressPhase::Released);
    }
}
