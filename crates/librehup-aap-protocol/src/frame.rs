// SPDX-License-Identifier: GPL-3.0-only
use crate::Error;

pub const PLAINTEXT_FRAGMENT_SIZE: usize = 16_384;

const FRAGMENT_MASK: u8 = 0b0011;
const CONTROL: u8 = 0b0100;
const ENCRYPTED: u8 = 0b1000;
const KNOWN_FLAGS: u8 = FRAGMENT_MASK | CONTROL | ENCRYPTED;
const SHORT_HEADER: usize = 4;
const LONG_HEADER: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FragmentKind {
    Complete,
    First,
    Continuation,
    Last,
}

impl FragmentKind {
    const fn from_bits(flags: u8) -> Self {
        match flags & FRAGMENT_MASK {
            3 => Self::Complete,
            1 => Self::First,
            2 => Self::Last,
            _ => Self::Continuation,
        }
    }

    const fn bits(self) -> u8 {
        match self {
            Self::Complete => 3,
            Self::First => 1,
            Self::Continuation => 0,
            Self::Last => 2,
        }
    }

    const fn has_total(self) -> bool {
        matches!(self, Self::First)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    pub(crate) channel: u8,
    pub(crate) kind: FragmentKind,
    pub(crate) control: bool,
    pub(crate) encrypted: bool,
    pub(crate) total: Option<u32>,
    pub(crate) payload: Vec<u8>,
    wire_length: u16,
}

impl Frame {
    /// # Errors
    /// Returns an error when the payload exceeds its wire field or the total length is invalid.
    pub fn new(
        channel: u8,
        kind: FragmentKind,
        control: bool,
        encrypted: bool,
        total: Option<u32>,
        payload: Vec<u8>,
    ) -> Result<Self, Error> {
        let wire_length = u16::try_from(payload.len()).map_err(|_| Error::PayloadTooLong {
            length: payload.len(),
        })?;
        let actual = u32::from(wire_length);
        match (kind, total) {
            (FragmentKind::First, Some(declared)) if encrypted || declared > actual => {}
            (FragmentKind::First, None) => {
                return Err(Error::MissingTotalLength(kind));
            }
            (FragmentKind::Complete | FragmentKind::Continuation | FragmentKind::Last, Some(_)) => {
                return Err(Error::UnexpectedTotalLength(kind));
            }
            (FragmentKind::First, Some(declared)) => {
                return Err(Error::InvalidFirstFragmentLength { declared, actual });
            }
            (FragmentKind::Complete | FragmentKind::Continuation | FragmentKind::Last, None) => {}
        }
        Ok(Self {
            channel,
            kind,
            control,
            encrypted,
            total,
            payload,
            wire_length,
        })
    }

    #[must_use]
    pub const fn channel(&self) -> u8 {
        self.channel
    }

    #[must_use]
    pub const fn kind(&self) -> FragmentKind {
        self.kind
    }

    #[must_use]
    pub const fn is_control(&self) -> bool {
        self.control
    }

    #[must_use]
    pub const fn is_encrypted(&self) -> bool {
        self.encrypted
    }

    #[must_use]
    pub const fn total(&self) -> Option<u32> {
        self.total
    }

    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    pub fn encode(&self, output: &mut Vec<u8>) {
        output.extend_from_slice(&[self.channel, self.flags_bits()]);
        output.extend_from_slice(&self.wire_length.to_be_bytes());
        if let Some(total) = self.total {
            output.extend_from_slice(&total.to_be_bytes());
        }
        output.extend_from_slice(&self.payload);
    }

    pub(crate) const fn flags_bits(&self) -> u8 {
        self.kind.bits()
            | if self.control { CONTROL } else { 0 }
            | if self.encrypted { ENCRYPTED } else { 0 }
    }
}

#[derive(Default)]
pub struct Decoder {
    bytes: Vec<u8>,
    start: usize,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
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

    /// # Errors
    /// Returns an error for unknown flag bits or invalid lengths in a complete frame.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, Error> {
        let input = &self.bytes[self.start..];
        if input.len() < SHORT_HEADER {
            return Ok(None);
        }
        let flags = input[1];
        if flags & !KNOWN_FLAGS != 0 {
            return Err(Error::UnknownFlagBits(flags));
        }
        let kind = FragmentKind::from_bits(flags);
        let header = if kind.has_total() {
            LONG_HEADER
        } else {
            SHORT_HEADER
        };
        if input.len() < header {
            return Ok(None);
        }
        let size = usize::from(u16::from_be_bytes([input[2], input[3]]));
        let frame_length = header + size;
        if input.len() < frame_length {
            return Ok(None);
        }
        let total = kind
            .has_total()
            .then(|| u32::from_be_bytes([input[4], input[5], input[6], input[7]]));
        let frame = Frame::new(
            input[0],
            kind,
            flags & CONTROL != 0,
            flags & ENCRYPTED != 0,
            total,
            input[header..frame_length].to_vec(),
        )?;
        self.start += frame_length;
        Ok(Some(frame))
    }
}
