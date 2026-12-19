// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::net::SocketAddr;
use std::os::fd::{AsFd, OwnedFd};

use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use rustix::io::{Errno, ioctl_fionbio, write};
use rustix::net::{connect, sockopt::socket_error};

pub(crate) struct ConnectAbort {
    event: OwnedFd,
}

pub(crate) struct AbortTrigger {
    event: OwnedFd,
}

impl ConnectAbort {
    pub(crate) fn new() -> Result<Self, ConnectFailure> {
        eventfd(0, EventfdFlags::CLOEXEC)
            .map(|event| Self { event })
            .map_err(|error| ConnectFailure::AbortEvent(error.into()))
    }

    pub(crate) fn trigger(&self) -> Result<AbortTrigger, ConnectFailure> {
        self.event
            .try_clone()
            .map(|event| AbortTrigger { event })
            .map_err(ConnectFailure::AbortEvent)
    }

    pub(crate) fn connect(
        &self,
        socket: impl AsFd,
        address: SocketAddr,
    ) -> Result<(), ConnectFailure> {
        let socket = socket.as_fd();
        ioctl_fionbio(socket, true).map_err(|error| ConnectFailure::NonBlocking(error.into()))?;
        let connected = self.connect_until_answer_or_pull(socket, address);
        let blocking =
            ioctl_fionbio(socket, false).map_err(|error| ConnectFailure::Blocking(error.into()));
        connected.and(blocking)
    }

    fn connect_until_answer_or_pull(
        &self,
        socket: impl AsFd,
        address: SocketAddr,
    ) -> Result<(), ConnectFailure> {
        match connect(&socket, &address) {
            Ok(()) | Err(Errno::INPROGRESS) => {}
            Err(error) => return Err(ConnectFailure::Connect(error.into())),
        }
        let pulled = loop {
            let mut waited = [
                PollFd::new(&self.event, PollFlags::IN),
                PollFd::new(&socket, PollFlags::OUT),
            ];
            match poll(&mut waited, None) {
                Ok(_ready) => break !waited[0].revents().is_empty(),
                Err(Errno::INTR) => {}
                Err(error) => return Err(ConnectFailure::Wait(error.into())),
            }
        };
        if pulled {
            return Err(ConnectFailure::Aborted);
        }
        socket_error(&socket)
            .map_err(|error| ConnectFailure::Wait(error.into()))?
            .map_err(|error| ConnectFailure::Connect(error.into()))
    }
}

impl AbortTrigger {
    pub(crate) fn pull(self) -> io::Result<()> {
        write(&self.event, &1_u64.to_ne_bytes())
            .map(|_eight_bytes| ())
            .map_err(io::Error::from)
    }
}

#[derive(Debug)]
pub enum ConnectFailure {
    AbortEvent(io::Error),
    Aborted,
    NonBlocking(io::Error),
    Connect(io::Error),
    Wait(io::Error),
    Blocking(io::Error),
}

impl Display for ConnectFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::AbortEvent(_) => "cannot create the event that stops the connect",
            Self::Aborted => "the connect was stopped",
            Self::NonBlocking(_) => "cannot make the socket non-blocking for the connect",
            Self::Connect(_) => "the vehicle did not take the connection",
            Self::Wait(_) => "cannot wait for the connect to finish",
            Self::Blocking(_) => "cannot make the socket blocking again after the connect",
        })
    }
}

impl StdError for ConnectFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::AbortEvent(error)
            | Self::NonBlocking(error)
            | Self::Connect(error)
            | Self::Wait(error)
            | Self::Blocking(error) => Some(error),
            Self::Aborted => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{ErrorKind, Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::os::fd::OwnedFd;
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::thread;
    use std::time::{Duration, Instant};

    use rustix::net::{AddressFamily, SocketType, listen, socket};

    use super::{ConnectAbort, ConnectFailure};

    const WELL_WITHIN_SYN_RETRIES: Duration = Duration::from_secs(10);
    const STALL_CHECKED_FOR: Duration = Duration::from_millis(300);

    fn tcp_socket() -> OwnedFd {
        socket(AddressFamily::INET, SocketType::STREAM, None)
            .unwrap_or_else(|error| panic!("cannot create a test socket: {error}"))
    }

    fn local_listener() -> (TcpListener, SocketAddr) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .unwrap_or_else(|error| panic!("cannot listen for the test: {error}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|error| panic!("cannot read the test address: {error}"));
        (listener, address)
    }

    fn listener_dropping_syns() -> (TcpListener, TcpStream, SocketAddr) {
        let (listener, address) = local_listener();
        listen(&listener, 0).unwrap_or_else(|error| panic!("cannot shrink the backlog: {error}"));
        let queued = TcpStream::connect(address)
            .unwrap_or_else(|error| panic!("cannot fill the accept queue: {error}"));
        (listener, queued, address)
    }

    fn new_abort() -> ConnectAbort {
        ConnectAbort::new().unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn a_pull_before_the_connect_begins_ends_it_at_once() {
        let (_listener, _queued, address) = listener_dropping_syns();
        let abort = new_abort();
        let trigger = abort.trigger().unwrap_or_else(|error| panic!("{error}"));
        trigger.pull().unwrap_or_else(|error| panic!("{error}"));
        let started = Instant::now();

        let connected = abort.connect(tcp_socket(), address);

        assert!(matches!(connected, Err(ConnectFailure::Aborted)));
        assert!(started.elapsed() < WELL_WITHIN_SYN_RETRIES);
    }

    #[test]
    fn a_pull_during_a_stalled_connect_ends_it_at_once() {
        let (_listener, _queued, address) = listener_dropping_syns();
        let abort = new_abort();
        let trigger = abort.trigger().unwrap_or_else(|error| panic!("{error}"));
        let abort = &abort;

        thread::scope(|scope| {
            let (finished, connected) = mpsc::channel();
            let connecting =
                scope.spawn(move || finished.send(abort.connect(tcp_socket(), address)));
            assert!(
                matches!(
                    connected.recv_timeout(STALL_CHECKED_FOR),
                    Err(RecvTimeoutError::Timeout)
                ),
                "the connect to the listener dropping SYNs did not stall"
            );

            trigger.pull().unwrap_or_else(|error| panic!("{error}"));

            assert!(matches!(
                connected.recv_timeout(WELL_WITHIN_SYN_RETRIES),
                Ok(Err(ConnectFailure::Aborted))
            ));
            assert!(connecting.join().is_ok_and(|sent| sent.is_ok()));
        });
    }

    #[test]
    fn an_answered_connect_leaves_a_blocking_connected_socket() {
        let (listener, address) = local_listener();
        let socket = tcp_socket();

        let connected = new_abort().connect(&socket, address);

        assert!(connected.is_ok());
        let (mut vehicle, _) = listener
            .accept()
            .unwrap_or_else(|error| panic!("cannot accept the test connection: {error}"));
        vehicle
            .write_all(b"vehicle")
            .unwrap_or_else(|error| panic!("cannot answer: {error}"));
        let mut answer = [0; 7];
        TcpStream::from(socket)
            .read_exact(&mut answer)
            .unwrap_or_else(|error| panic!("the blocking read failed: {error}"));
        assert_eq!(&answer, b"vehicle");
    }

    #[test]
    fn a_refused_connect_reports_the_refusal() {
        let (listener, address) = local_listener();
        drop(listener);

        let refused = new_abort().connect(tcp_socket(), address);

        assert!(matches!(
            refused,
            Err(ConnectFailure::Connect(error)) if error.kind() == ErrorKind::ConnectionRefused
        ));
    }
}
