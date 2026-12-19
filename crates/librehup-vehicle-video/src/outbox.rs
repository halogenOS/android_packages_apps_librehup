// SPDX-License-Identifier: GPL-3.0-only
use std::collections::VecDeque;
use std::time::Duration;

use librehup_aap_media::{VideoCommand, Writability};

use crate::schedule::{FrameSchedule, TimelineExhausted};

pub(crate) struct VideoOutbox {
    writability: Writability,
    waiting: VecDeque<VideoCommand>,
}

impl VideoOutbox {
    pub(crate) const fn new(writability: Writability) -> Self {
        Self {
            writability,
            waiting: VecDeque::new(),
        }
    }

    pub(crate) const fn set_writability(&mut self, writability: Writability) {
        self.writability = writability;
    }

    pub(crate) fn push_encoded(&mut self, command: VideoCommand) {
        self.waiting.push_back(command);
    }

    pub(crate) fn clear(&mut self) {
        self.waiting.clear();
    }

    pub(crate) fn push_front_if_missing_configuration(&mut self, bytes: Vec<u8>) {
        if !matches!(
            self.waiting.front(),
            Some(VideoCommand::CodecConfiguration { .. })
        ) {
            self.waiting
                .push_front(VideoCommand::CodecConfiguration { bytes });
        }
    }

    pub(crate) fn pop_deliverable(&mut self) -> Option<VideoCommand> {
        if self.writability == Writability::Writable {
            self.waiting.pop_front()
        } else {
            None
        }
    }

    pub(crate) fn may_draw(&self) -> bool {
        self.writability == Writability::Writable && self.waiting.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Next {
    DrawNow,
    DrawAfter(Duration),
    WaitForMessage,
}

impl Next {
    pub(crate) fn after(
        elapsed: Duration,
        schedule: &FrameSchedule,
        outbox: &VideoOutbox,
    ) -> Result<Self, TimelineExhausted> {
        if !outbox.may_draw() {
            return Ok(Self::WaitForMessage);
        }
        let remaining = schedule.next_timestamp()?.saturating_sub(elapsed);
        Ok(if remaining.is_zero() {
            Self::DrawNow
        } else {
            Self::DrawAfter(remaining)
        })
    }
}
