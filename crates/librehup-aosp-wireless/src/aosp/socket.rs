// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::ffi::{CString, NulError};
use std::fmt::{Display, Formatter};
use std::io;
use std::net::{SocketAddr, TcpStream};
use std::num::TryFromIntError;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use librehup_wireless_transport::{InterfaceName, ProjectionAddress, SocketBinding};

use crate::connect_abort::{ConnectAbort, ConnectFailure};

fn address_family(endpoint: SocketAddr) -> Result<i32, ProjectionError> {
    let family = match endpoint {
        SocketAddr::V4(_) => ndk_sys::AF_INET,
        SocketAddr::V6(_) => ndk_sys::AF_INET6,
    };
    i32::try_from(family).map_err(ProjectionError::PlatformConstant)
}

pub(crate) struct ProjectionSocket {
    descriptor: OwnedFd,
    endpoint: SocketAddr,
}

impl ProjectionSocket {
    pub(crate) fn new(endpoint: ProjectionAddress) -> Result<Self, ProjectionError> {
        let endpoint = endpoint.socket_addr();
        let family = address_family(endpoint)?;
        let socket_type = i32::try_from(ndk_sys::SOCK_STREAM | ndk_sys::SOCK_CLOEXEC)
            .map_err(ProjectionError::PlatformConstant)?;
        // SAFETY: The locked ndk-sys 0.6.0 declaration takes three c_int values and no pointers.
        // The converted family and type match it, and a non-negative result is newly owned.
        let descriptor = unsafe { ndk_sys::socket(family, socket_type, 0) };
        if descriptor < 0 {
            return Err(ProjectionError::Socket(io::Error::last_os_error()));
        }
        // SAFETY: The successful socket call above created this descriptor, and no other owner was
        // constructed before OwnedFd takes sole responsibility for closing it.
        let descriptor = unsafe { OwnedFd::from_raw_fd(descriptor) };
        Ok(Self {
            descriptor,
            endpoint,
        })
    }

    pub(crate) fn bind(
        &self,
        network: u64,
        binding: &SocketBinding,
    ) -> Result<(), ProjectionError> {
        match binding {
            SocketBinding::Network => self.bind_network(network),
            SocketBinding::InterfaceThenNetwork(interface) => {
                match self.bind_interface(interface) {
                    Err(ProjectionError::BindInterface(error))
                        if error.kind() == io::ErrorKind::PermissionDenied =>
                    {
                        self.bind_network(network)
                    }
                    bound => bound,
                }
            }
        }
    }

    fn bind_network(&self, network: u64) -> Result<(), ProjectionError> {
        // SAFETY: The locked ndk-sys declaration takes a u64 network handle and c_int descriptor.
        // OwnedFd remains open for the call, and the handle comes from Network.getNetworkHandle.
        if unsafe { ndk_sys::android_setsocknetwork(network, self.descriptor.as_raw_fd()) } != 0 {
            return Err(ProjectionError::Bind(io::Error::last_os_error()));
        }
        Ok(())
    }

    fn bind_interface(&self, interface: &InterfaceName) -> Result<(), ProjectionError> {
        let name = CString::new(interface.as_str()).map_err(ProjectionError::InterfaceName)?;
        let length = ndk_sys::socklen_t::try_from(name.as_bytes_with_nul().len())
            .map_err(ProjectionError::AddressLength)?;
        let level =
            i32::try_from(ndk_sys::SOL_SOCKET).map_err(ProjectionError::PlatformConstant)?;
        let option =
            i32::try_from(ndk_sys::SO_BINDTODEVICE).map_err(ProjectionError::PlatformConstant)?;
        // SAFETY: The locked ndk-sys setsockopt declaration borrows the value for this call only.
        // SO_BINDTODEVICE reads an interface name of the given length, which counts the NUL byte
        // that ends the CString, and both the CString and the OwnedFd outlive the call.
        let bound = unsafe {
            ndk_sys::setsockopt(
                self.descriptor.as_raw_fd(),
                level,
                option,
                name.as_ptr().cast(),
                length,
            )
        };
        if bound != 0 {
            return Err(ProjectionError::BindInterface(io::Error::last_os_error()));
        }
        Ok(())
    }

    pub(crate) fn connect(self, abort: &ConnectAbort) -> Result<TcpStream, ProjectionError> {
        abort
            .connect(&self.descriptor, self.endpoint)
            .map_err(ProjectionError::Connect)?;
        let stream = TcpStream::from(self.descriptor);
        stream.set_nodelay(true).map_err(ProjectionError::NoDelay)?;
        Ok(stream)
    }
}

#[derive(Debug)]
pub enum ProjectionError {
    Socket(io::Error),
    Bind(io::Error),
    BindInterface(io::Error),
    InterfaceName(NulError),
    Duplicate(io::Error),
    AddressLength(TryFromIntError),
    PlatformConstant(TryFromIntError),
    Connect(ConnectFailure),
    NoDelay(io::Error),
}

impl ProjectionError {
    #[must_use]
    pub fn is_connection_refused(&self) -> bool {
        matches!(
            self,
            Self::Connect(ConnectFailure::Connect(error))
                if error.kind() == io::ErrorKind::ConnectionRefused
        )
    }
}

impl Display for ProjectionError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Socket(_) => formatter.write_str("cannot create the projection TCP socket"),
            Self::Bind(_) => {
                formatter.write_str("cannot select the vehicle network for the TCP socket")
            }
            Self::BindInterface(_) => formatter
                .write_str("cannot bind the TCP socket to the interface of the vehicle network"),
            Self::InterfaceName(_) => {
                formatter.write_str("the interface name of the vehicle network contains a NUL byte")
            }
            Self::Duplicate(_) => {
                formatter.write_str("cannot duplicate the projection socket to cancel it")
            }
            Self::AddressLength(_) => {
                formatter.write_str("the socket address length is unrepresentable")
            }
            Self::PlatformConstant(_) => {
                formatter.write_str("an NDK socket constant is unrepresentable")
            }
            Self::Connect(_) => formatter.write_str("cannot connect the projection TCP socket"),
            Self::NoDelay(_) => {
                formatter.write_str("cannot enable TCP_NODELAY on the projection socket")
            }
        }
    }
}

impl StdError for ProjectionError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Socket(error)
            | Self::Bind(error)
            | Self::BindInterface(error)
            | Self::Duplicate(error)
            | Self::NoDelay(error) => Some(error),
            Self::Connect(error) => Some(error),
            Self::AddressLength(error) | Self::PlatformConstant(error) => Some(error),
            Self::InterfaceName(error) => Some(error),
        }
    }
}
