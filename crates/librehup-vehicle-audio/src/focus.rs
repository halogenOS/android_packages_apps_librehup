// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_control::{AudioFocus, Command as ControlCommand};

#[derive(Default)]
pub(crate) struct SharedFocus {
    asked: bool,
    granted: Option<AudioFocus>,
}

impl SharedFocus {
    pub(crate) const fn granted(&self) -> Option<AudioFocus> {
        self.granted
    }

    pub(crate) const fn grant(&mut self, focus: AudioFocus) {
        if self.asked {
            self.granted = Some(focus);
        }
    }

    pub(crate) const fn follow(&mut self, wanted: bool) -> Option<ControlCommand> {
        match (self.asked, wanted) {
            (false, true) => {
                self.asked = true;
                Some(ControlCommand::RequestAudioFocus)
            }
            (true, false) => {
                self.asked = false;
                self.granted = None;
                Some(ControlCommand::ReleaseAudioFocus)
            }
            (true, true) | (false, false) => None,
        }
    }
}
