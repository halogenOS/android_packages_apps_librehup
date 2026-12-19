// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ReportedPlayback {
    playing: bool,
}

impl ReportedPlayback {
    pub(crate) fn report(&mut self, playing: bool) -> Option<bool> {
        (self.playing != playing).then(|| {
            self.playing = playing;
            playing
        })
    }
}
