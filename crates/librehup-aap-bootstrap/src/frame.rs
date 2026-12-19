// SPDX-License-Identifier: GPL-3.0-only
use crate::Error;

pub(crate) const HEADER_LENGTH: usize = 4;

pub(crate) struct Frame {
    pub(crate) id: u16,
    pub(crate) payload: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct Decoder {
    bytes: Vec<u8>,
    start: usize,
}

impl Decoder {
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        if self.start == self.bytes.len() {
            self.bytes.clear();
            self.start = 0;
        } else if self.start > 0
            && self.bytes.len().saturating_add(bytes.len()) > self.bytes.capacity()
        {
            self.bytes.copy_within(self.start.., 0);
            self.bytes.truncate(self.bytes.len() - self.start);
            self.start = 0;
        }
        self.bytes.extend_from_slice(bytes);
    }

    pub(crate) fn next_frame(&mut self) -> Option<Frame> {
        let input = &self.bytes[self.start..];
        if input.len() < HEADER_LENGTH {
            return None;
        }
        let length = usize::from(u16::from_be_bytes([input[0], input[1]]));
        let id = u16::from_be_bytes([input[2], input[3]]);
        let end = HEADER_LENGTH + length;
        if input.len() < end {
            return None;
        }
        let payload = input[HEADER_LENGTH..end].to_vec();
        self.start += end;
        Some(Frame { id, payload })
    }

    pub(crate) fn finish(&self) -> Result<(), Error> {
        let remaining = self.bytes.len() - self.start;
        if remaining == 0 {
            Ok(())
        } else {
            Err(Error::TruncatedFrame { remaining })
        }
    }
}

pub(crate) fn encode(id: u16, payload: &[u8], output: &mut Vec<u8>) -> Result<(), Error> {
    let length = u16::try_from(payload.len()).map_err(|_| Error::OutboundFrameTooLong {
        id,
        length: payload.len(),
    })?;
    output.extend_from_slice(&length.to_be_bytes());
    output.extend_from_slice(&id.to_be_bytes());
    output.extend_from_slice(payload);
    Ok(())
}
