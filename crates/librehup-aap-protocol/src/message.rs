// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::fmt::{Debug, Formatter};

use crate::{Error, FragmentKind, Frame, PLAINTEXT_FRAGMENT_SIZE};

const ID_LENGTH: usize = size_of::<u16>();

#[derive(Clone, Eq, PartialEq)]
pub struct Message {
    channel: u8,
    id: u16,
    control: bool,
    encrypted: bool,
    body: Vec<u8>,
}

impl Message {
    pub const MAX_SINGLE_FRAGMENT_BODY: usize = PLAINTEXT_FRAGMENT_SIZE - ID_LENGTH;

    #[must_use]
    pub fn new(channel: u8, id: u16, control: bool, encrypted: bool, body: Vec<u8>) -> Self {
        Self {
            channel,
            id,
            control,
            encrypted,
            body,
        }
    }

    #[must_use]
    pub const fn channel(&self) -> u8 {
        self.channel
    }

    #[must_use]
    pub const fn id(&self) -> u16 {
        self.id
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
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// # Errors
    /// Returns an error if the message is marked encrypted or exceeds the protocol's length
    /// fields.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.encrypted {
            return Err(Error::PlaintextMessageMarkedEncrypted);
        }
        let mut output = Vec::new();
        for frame in self.frames()? {
            frame?.encode(&mut output);
        }
        Ok(output)
    }

    pub(crate) fn frames(&self) -> Result<Frames<'_>, Error> {
        let payload_length =
            self.body
                .len()
                .checked_add(ID_LENGTH)
                .ok_or(Error::MessageTooLong {
                    length: self.body.len(),
                })?;
        let total = u32::try_from(payload_length).map_err(|_| Error::MessageTooLong {
            length: payload_length,
        })?;
        Ok(Frames {
            message: self,
            length: payload_length,
            total,
            sent: 0,
        })
    }
}

impl Debug for Message {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Message")
            .field("channel", &self.channel)
            .field("id", &self.id)
            .field("control", &self.control)
            .field("encrypted", &self.encrypted)
            .field("body_length", &self.body.len())
            .finish()
    }
}

pub(crate) struct Frames<'a> {
    message: &'a Message,
    length: usize,
    total: u32,
    sent: usize,
}

impl Iterator for Frames<'_> {
    type Item = Result<Frame, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let id = self.message.id.to_be_bytes();
        let length = self.length;
        if self.sent == length {
            return None;
        }
        let end = length.min(self.sent + PLAINTEXT_FRAGMENT_SIZE);
        let mut payload = Vec::with_capacity(end - self.sent);
        if self.sent == 0 {
            payload.extend_from_slice(&id);
        }
        let body_start = self.sent.saturating_sub(id.len());
        payload.extend_from_slice(&self.message.body[body_start..end - id.len()]);
        let kind = match (self.sent == 0, end == length) {
            (true, true) => FragmentKind::Complete,
            (true, false) => FragmentKind::First,
            (false, true) => FragmentKind::Last,
            (false, false) => FragmentKind::Continuation,
        };
        self.sent = end;
        Some(Frame::new(
            self.message.channel,
            kind,
            self.message.control,
            self.message.encrypted,
            (kind == FragmentKind::First).then_some(self.total),
            payload,
        ))
    }
}

struct Partial {
    control: bool,
    encrypted: bool,
    total: usize,
    payload: Vec<u8>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum LengthSemantics {
    WirePayload,
    Plaintext,
}

#[derive(Default)]
pub struct Assembler {
    partial: BTreeMap<u8, Partial>,
}

impl Assembler {
    /// # Errors
    /// Returns an error for invalid fragment order, changed flags, inconsistent lengths, or a
    /// completed payload without a message ID.
    pub fn push(&mut self, frame: Frame) -> Result<Option<Message>, Error> {
        let length_semantics = if frame.encrypted {
            LengthSemantics::WirePayload
        } else {
            LengthSemantics::Plaintext
        };
        self.push_inner(frame, length_semantics, None)
    }

    pub(crate) fn push_decrypted(&mut self, frame: Frame) -> Result<Option<Message>, Error> {
        self.push_inner(frame, LengthSemantics::Plaintext, None)
    }

    pub(crate) fn push_admitted(
        &mut self,
        frame: Frame,
        admit: &mut dyn FnMut(u16) -> bool,
    ) -> Result<Option<Message>, Error> {
        self.push_inner(frame, LengthSemantics::Plaintext, Some(admit))
    }

    fn push_inner(
        &mut self,
        frame: Frame,
        length_semantics: LengthSemantics,
        mut admit: Option<&mut dyn FnMut(u16) -> bool>,
    ) -> Result<Option<Message>, Error> {
        let channel = frame.channel;
        let control = frame.control;
        let encrypted = frame.encrypted;
        match frame.kind {
            FragmentKind::Complete => {
                if self.partial.contains_key(&channel) {
                    return Err(Error::CompleteMessageInterruptsFragments { channel });
                }
                if let (Some(admit), Some(id)) = (&mut admit, message_id(&frame.payload))
                    && !admit(id)
                {
                    return Ok(None);
                }
                assemble_message(channel, control, encrypted, frame.payload).map(Some)
            }
            FragmentKind::First => {
                if self.partial.contains_key(&channel) {
                    return Err(Error::DuplicateFirstFragment { channel });
                }
                if let (Some(admit), Some(id)) = (&mut admit, message_id(&frame.payload))
                    && !admit(id)
                {
                    return Ok(None);
                }
                let declared = frame
                    .total
                    .ok_or(Error::MissingTotalLength(FragmentKind::First))?;
                let total = usize::try_from(declared)
                    .map_err(|_| Error::TotalLengthNotRepresentable(declared))?;
                if length_semantics == LengthSemantics::Plaintext && total <= frame.payload.len() {
                    let length = frame.payload.len();
                    let actual =
                        u32::try_from(length).map_err(|_| Error::PayloadTooLong { length })?;
                    return Err(Error::InvalidFirstFragmentLength { declared, actual });
                }
                drop(self.partial.insert(
                    channel,
                    Partial {
                        control,
                        encrypted,
                        total,
                        payload: frame.payload,
                    },
                ));
                Ok(None)
            }
            FragmentKind::Continuation | FragmentKind::Last => {
                let kind = frame.kind;
                let Some(partial) = self.partial.get_mut(&channel) else {
                    return Err(Error::ContinuationWithoutFirst { channel, kind });
                };
                if partial.control != control || partial.encrypted != encrypted {
                    return Err(Error::FragmentFlagsChanged { channel });
                }
                if length_semantics == LengthSemantics::Plaintext {
                    let actual = partial.payload.len().saturating_add(frame.payload.len());
                    if actual > partial.total {
                        return Err(Error::FragmentExceedsTotalLength {
                            channel,
                            declared: partial.total,
                            actual,
                        });
                    }
                    if kind == FragmentKind::Last && actual != partial.total {
                        return Err(Error::LastFragmentLengthMismatch {
                            channel,
                            declared: partial.total,
                            actual,
                        });
                    }
                }
                if let (Some(admit), Some(id)) = (
                    &mut admit,
                    continued_message_id(&partial.payload, &frame.payload),
                ) && !admit(id)
                {
                    return Ok(None);
                }
                partial.payload.extend_from_slice(&frame.payload);
                if kind == FragmentKind::Continuation {
                    return Ok(None);
                }
                let Some(partial) = self.partial.remove(&channel) else {
                    return Err(Error::ContinuationWithoutFirst { channel, kind });
                };
                assemble_message(channel, control, encrypted, partial.payload).map(Some)
            }
        }
    }
}

fn message_id(payload: &[u8]) -> Option<u16> {
    Some(u16::from_be_bytes([*payload.first()?, *payload.get(1)?]))
}

fn continued_message_id(partial: &[u8], next: &[u8]) -> Option<u16> {
    if partial.len() >= 2 {
        return None;
    }
    let mut bytes = partial.iter().chain(next).copied();
    Some(u16::from_be_bytes([bytes.next()?, bytes.next()?]))
}

fn assemble_message(
    channel: u8,
    control: bool,
    encrypted: bool,
    mut payload: Vec<u8>,
) -> Result<Message, Error> {
    if payload.len() < 2 {
        return Err(Error::MissingMessageId { channel });
    }
    let id = u16::from_be_bytes([payload[0], payload[1]]);
    let body = payload.split_off(2);
    Ok(Message {
        channel,
        id,
        control,
        encrypted,
        body,
    })
}
