// SPDX-License-Identifier: GPL-3.0-only
use crate::security::Security;
use crate::{Assembler, Decoder, Frame, LinkError, Message};

pub(crate) enum Incoming {
    Message(Message),
    Incomplete,
    Empty,
}

pub struct Link {
    decoder: Decoder,
    assembler: Assembler,
    security: Security,
    output: Vec<u8>,
    failed: bool,
}

impl Link {
    pub(crate) fn new(
        decoder: Decoder,
        assembler: Assembler,
        security: Security,
        output: Vec<u8>,
    ) -> Self {
        Self {
            decoder,
            assembler,
            security,
            output,
            failed: false,
        }
    }

    /// # Errors
    /// Returns an error for malformed frames, TLS records and fragment sequences. Any error makes
    /// the link terminal.
    pub fn receive(&mut self, bytes: &[u8]) -> Result<Vec<Message>, LinkError> {
        self.run_operation(|link| link.receive_frames(bytes))
    }

    /// # Errors
    /// Returns an error for invalid messages. Any error makes the link terminal.
    pub fn send(&mut self, message: &Message) -> Result<(), LinkError> {
        self.run_operation(|link| link.encode_message(message))
    }

    #[must_use]
    pub fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.output)
    }

    fn run_operation<T>(
        &mut self,
        operation: impl FnOnce(&mut Self) -> Result<T, LinkError>,
    ) -> Result<T, LinkError> {
        if self.failed {
            return Err(LinkError::LinkFailed);
        }
        match operation(self) {
            Ok(value) => Ok(value),
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        self.run_operation(|link| {
            link.decoder.push(bytes);
            Ok(())
        })
    }

    pub(crate) fn receive_next(
        &mut self,
        admit: &mut dyn FnMut(u8, u16) -> bool,
    ) -> Result<Incoming, LinkError> {
        self.run_operation(|link| link.next_message(admit))
    }

    fn receive_frames(&mut self, bytes: &[u8]) -> Result<Vec<Message>, LinkError> {
        self.decoder.push(bytes);
        let mut messages = Vec::new();
        loop {
            match self.next_message(&mut |_, _| true)? {
                Incoming::Message(message) => messages.push(message),
                Incoming::Incomplete => {}
                Incoming::Empty => break,
            }
        }
        Ok(messages)
    }

    fn next_message(
        &mut self,
        admit: &mut dyn FnMut(u8, u16) -> bool,
    ) -> Result<Incoming, LinkError> {
        let Some(mut frame) = self.decoder.next_frame()? else {
            return Ok(Incoming::Empty);
        };
        let message = if frame.is_encrypted() {
            frame.payload = self.security.receive(frame.payload())?;
            self.assembler.push_decrypted(frame)?
        } else if frame.channel() == 0 {
            self.assembler.push(frame)?
        } else {
            let channel = frame.channel();
            self.assembler
                .push_admitted(frame, &mut |id| admit(channel, id))?
        };
        Ok(message.map_or(Incoming::Incomplete, Incoming::Message))
    }

    fn encode_message(&mut self, message: &Message) -> Result<(), LinkError> {
        if !message.is_encrypted() {
            self.output.extend_from_slice(&message.encode()?);
            return Ok(());
        }
        for frame in message.frames()? {
            let frame = frame?;
            let payload = self.security.encrypt(frame.payload())?;
            let encrypted = Frame::new(
                frame.channel(),
                frame.kind(),
                frame.is_control(),
                true,
                frame.total(),
                payload,
            )?;
            encrypted.encode(&mut self.output);
        }
        Ok(())
    }
}
