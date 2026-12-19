// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_control::{Command, Control, Error, Event};
use librehup_aap_protocol::{ChannelId, Message, Outbox, Service};

pub type Parts = (Vec<Message>, Vec<Event>);
pub type TestResult = Result<(), Error>;

pub fn control(random: impl FnMut() -> u64 + Send) -> Control<impl FnMut() -> u64 + Send> {
    Control::new("Pixel".to_owned(), "install-1".to_owned(), random)
}

pub fn millis(value: u64) -> Duration {
    Duration::from_millis(value)
}

pub fn message(id: u16, body: &[u8]) -> Message {
    Message::new(0, id, false, true, body.to_vec())
}

pub fn plaintext(id: u16, body: &[u8]) -> Message {
    Message::new(0, id, false, false, body.to_vec())
}

pub fn open<R: FnMut() -> u64 + Send>(
    service: &mut Control<R>,
    now: Duration,
) -> Result<Parts, Error> {
    let mut out = Outbox::new(ChannelId::CONTROL);
    service.opened(now, &mut out)?;
    Ok(out.into_parts())
}

pub fn receive<R: FnMut() -> u64 + Send>(
    service: &mut Control<R>,
    message: &Message,
    now: Duration,
) -> Result<Parts, Error> {
    let mut out = Outbox::new(ChannelId::CONTROL);
    service.receive(message, now, &mut out)?;
    Ok(out.into_parts())
}

pub fn command<R: FnMut() -> u64 + Send>(
    service: &mut Control<R>,
    command: Command,
    now: Duration,
) -> Result<Parts, Error> {
    let mut out = Outbox::new(ChannelId::CONTROL);
    service.command(command, now, &mut out)?;
    Ok(out.into_parts())
}

pub fn advance<R: FnMut() -> u64 + Send>(
    service: &mut Control<R>,
    now: Duration,
) -> Result<Parts, Error> {
    let mut out = Outbox::new(ChannelId::CONTROL);
    service.advance(now, &mut out)?;
    Ok(out.into_parts())
}

pub fn running<R: FnMut() -> u64 + Send>(service: &mut Control<R>, now: Duration) -> TestResult {
    let (messages, events) = open(service, now)?;
    assert_eq!(messages.len(), 1);
    assert_eq!(events, []);
    let (messages, events) = receive(service, &message(6, &[]), now)?;
    assert_eq!(messages, []);
    assert_eq!(events.len(), 1);
    assert_eq!(advance(service, now)?, (vec![], vec![]));
    Ok(())
}

pub fn expect_error<T>(result: Result<T, Error>) -> Error {
    match result {
        Ok(_) => panic!("expected a session error"),
        Err(error) => error,
    }
}
