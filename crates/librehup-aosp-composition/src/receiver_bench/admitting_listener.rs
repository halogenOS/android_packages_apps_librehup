// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
#[cfg(target_os = "android")]
use std::os::android::net::SocketAddrExt;
#[cfg(target_os = "linux")]
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::thread::{self, JoinHandle};

use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::net::sockopt::socket_peercred;
use rustix::process::Uid;

pub(crate) enum Arrival {
    Admitted(UnixStream),
    Rejected(Uid),
    Failed(AcceptError),
}

pub(crate) struct AdmittingListener {
    cancellation: UnixStream,
    thread: JoinHandle<()>,
}

impl AdmittingListener {
    pub(crate) fn start(
        name: &[u8],
        admitted: Vec<Uid>,
        mut observer: impl FnMut(Arrival) + Send + 'static,
    ) -> Result<Self, StartError> {
        let address = SocketAddr::from_abstract_name(name).map_err(StartError::Address)?;
        let socket = UnixListener::bind_addr(&address).map_err(StartError::Bind)?;
        let (cancelled, cancellation) = UnixStream::pair().map_err(StartError::Cancellation)?;
        let thread = thread::Builder::new()
            .name("admitting-listener".to_owned())
            .spawn(move || accept(&socket, &cancelled, &admitted, &mut observer))
            .map_err(StartError::Spawn)?;
        Ok(Self {
            cancellation,
            thread,
        })
    }

    pub(crate) fn stop(self) -> Result<(), ListenerPanicked> {
        let Self {
            cancellation,
            thread,
        } = self;
        drop(cancellation);
        thread.join().map_err(|_unprintable_panic| ListenerPanicked)
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.thread.is_finished()
    }
}

fn accept(
    socket: &UnixListener,
    cancelled: &UnixStream,
    admitted: &[Uid],
    observer: &mut impl FnMut(Arrival),
) {
    loop {
        let mut descriptors = [
            PollFd::new(socket, PollFlags::IN),
            PollFd::new(cancelled, PollFlags::IN),
        ];
        match poll(&mut descriptors, None) {
            Ok(_) if !descriptors[1].revents().is_empty() => return,
            Ok(_) if !descriptors[0].revents().is_empty() => match socket.accept() {
                Ok((stream, _unnamed_peer)) => observer(admission(stream, admitted)),
                Err(error) if only_the_connection_failed(&error) => {
                    observer(Arrival::Failed(AcceptError::Accept(error)));
                }
                Err(error) => {
                    observer(Arrival::Failed(AcceptError::Ended(error)));
                    return;
                }
            },
            Ok(_) | Err(Errno::INTR) => {}
            Err(error) => {
                observer(Arrival::Failed(AcceptError::Wait(error)));
                return;
            }
        }
    }
}

fn only_the_connection_failed(error: &io::Error) -> bool {
    matches!(
        Errno::from_io_error(error),
        Some(Errno::CONNABORTED | Errno::INTR | Errno::AGAIN | Errno::PROTO | Errno::PERM)
    )
}

fn admission(stream: UnixStream, admitted: &[Uid]) -> Arrival {
    match socket_peercred(&stream) {
        Ok(peer) if admitted.contains(&peer.uid) => Arrival::Admitted(stream),
        Ok(peer) => Arrival::Rejected(peer.uid),
        Err(error) => Arrival::Failed(AcceptError::PeerCredentials(error)),
    }
}

#[derive(Debug)]
pub enum StartError {
    Address(io::Error),
    Bind(io::Error),
    Cancellation(io::Error),
    Spawn(io::Error),
}

#[derive(Debug)]
pub enum AcceptError {
    Wait(Errno),
    Accept(io::Error),
    Ended(io::Error),
    PeerCredentials(Errno),
}

#[derive(Debug)]
pub struct ListenerPanicked;

impl Display for StartError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Address(_) => "cannot name the abstract socket",
            Self::Bind(_) => "cannot listen on the abstract socket",
            Self::Cancellation(_) => "cannot create the socket pair that stops the listener",
            Self::Spawn(_) => "cannot start the accepting thread",
        })
    }
}

impl StdError for StartError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Address(error)
            | Self::Bind(error)
            | Self::Cancellation(error)
            | Self::Spawn(error) => Some(error),
        }
    }
}

impl Display for AcceptError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Wait(_) => "cannot wait for connections, so listening ended",
            Self::Accept(_) => "cannot accept a connection",
            Self::Ended(_) => "cannot accept connections any more, so listening ended",
            Self::PeerCredentials(_) => "cannot read which user opened an accepted connection",
        })
    }
}

impl StdError for AcceptError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Wait(error) | Self::PeerCredentials(error) => Some(error),
            Self::Accept(error) | Self::Ended(error) => Some(error),
        }
    }
}

impl Display for ListenerPanicked {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the accepting thread panicked")
    }
}

impl StdError for ListenerPanicked {}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::os::unix::net::{SocketAddr, UnixStream};
    use std::sync::mpsc;

    use rustix::process::{Uid, getuid};

    use super::{AdmittingListener, Arrival, SocketAddrExt, only_the_connection_failed};

    fn name_of(test: &str) -> Vec<u8> {
        format!("librehup-test-{}-{test}", std::process::id()).into_bytes()
    }

    fn try_connect(name: &[u8]) -> std::io::Result<UnixStream> {
        UnixStream::connect_addr(&SocketAddr::from_abstract_name(name)?)
    }

    fn connect(name: &[u8]) -> UnixStream {
        try_connect(name).unwrap_or_else(|error| panic!("{error}"))
    }

    fn listen(name: &[u8], admitted: Vec<Uid>) -> (AdmittingListener, mpsc::Receiver<Arrival>) {
        let (arrivals, received) = mpsc::channel();
        let listener = AdmittingListener::start(name, admitted, move |arrival| {
            let _test_channel_closed = arrivals.send(arrival);
        })
        .unwrap_or_else(|error| panic!("{error}"));
        (listener, received)
    }

    #[test]
    fn a_connection_from_an_admitted_user_passes_bytes_to_the_observer() {
        let name = name_of("admitted");
        let (listener, arrivals) = listen(&name, vec![getuid()]);
        let mut client = connect(&name);

        let mut accepted = match arrivals.recv() {
            Ok(Arrival::Admitted(stream)) => stream,
            Ok(Arrival::Rejected(uid)) => panic!("uid {} was rejected", uid.as_raw()),
            Ok(Arrival::Failed(error)) => panic!("{error}"),
            Err(error) => panic!("{error}"),
        };
        assert!(client.write_all(b"aap").is_ok());
        let mut received = [0; 3];
        assert!(accepted.read_exact(&mut received).is_ok());
        assert_eq!(&received, b"aap");
        assert!(!listener.has_ended());
    }

    #[test]
    fn a_connection_from_another_user_is_rejected_and_closed() {
        let name = name_of("rejected");
        let (_listener, arrivals) = listen(&name, Vec::new());
        let mut client = connect(&name);

        assert!(matches!(arrivals.recv(), Ok(Arrival::Rejected(uid)) if uid == getuid()));
        let mut rest = Vec::new();
        assert_eq!(client.read_to_end(&mut rest).ok(), Some(0));
    }

    #[test]
    fn the_listener_accepts_again_after_a_rejected_connection() {
        let name = name_of("again");
        let (_listener, arrivals) = listen(&name, Vec::new());

        let _first = connect(&name);
        assert!(matches!(arrivals.recv(), Ok(Arrival::Rejected(_))));
        let _second = connect(&name);
        assert!(matches!(arrivals.recv(), Ok(Arrival::Rejected(_))));
    }

    #[test]
    fn a_stopped_listener_releases_its_name() {
        let name = name_of("stopped");
        let (listener, _arrivals) = listen(&name, vec![getuid()]);

        assert!(listener.stop().is_ok());
        assert!(try_connect(&name).is_err());
        let (_listening_again, _) = listen(&name, vec![getuid()]);
    }

    #[test]
    fn a_lost_connection_keeps_listening_and_exhausted_descriptors_end_it() {
        let lost = std::io::Error::from_raw_os_error(rustix::io::Errno::CONNABORTED.raw_os_error());
        let exhausted = std::io::Error::from_raw_os_error(rustix::io::Errno::MFILE.raw_os_error());
        assert!(only_the_connection_failed(&lost));
        assert!(!only_the_connection_failed(&exhausted));
    }
}
