// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::io;
use std::mem::size_of;
use std::net::Shutdown;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};

use crate::SocketBufferError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BridgeBuffers {
    inbound: usize,
    outbound: usize,
}

impl BridgeBuffers {
    #[must_use]
    pub const fn inbound(self) -> usize {
        self.inbound
    }

    #[must_use]
    pub const fn outbound(self) -> usize {
        self.outbound
    }
}

pub struct BridgeSocket(OwnedFd);

impl BridgeSocket {
    /// # Errors
    /// Returns the OS error if creating the socket pair fails.
    pub fn pair() -> io::Result<(Self, Self)> {
        let mut fds: [libc::c_int; 2] = [-1, -1];
        // SAFETY: `fds` is a valid writable 2-element `c_int` array for the duration of the call.
        // On success, `socketpair` initializes both slots with newly owned file descriptors.
        let result = unsafe {
            libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                0,
                fds.as_mut_ptr(),
            )
        };
        if result != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `socketpair` succeeded and returned two freshly opened, unowned descriptors.
        let first = unsafe { OwnedFd::from_raw_fd(fds[0]) };
        // SAFETY: `socketpair` succeeded and returned a distinct second descriptor.
        let second = unsafe { OwnedFd::from_raw_fd(fds[1]) };
        Ok((Self(first), Self(second)))
    }

    /// # Errors
    /// Returns the OS error if duplicating the descriptor fails.
    pub fn try_clone(&self) -> io::Result<Self> {
        self.0.try_clone().map(Self)
    }

    /// # Errors
    /// Returns the OS error if `shutdown` fails.
    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        let how = match how {
            Shutdown::Read => libc::SHUT_RD,
            Shutdown::Write => libc::SHUT_WR,
            Shutdown::Both => libc::SHUT_RDWR,
        };
        // SAFETY: `self.0` is an open owned descriptor and `how` is a valid `SHUT_*` constant.
        let result = unsafe { libc::shutdown(self.0.as_raw_fd(), how) };
        if result != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// # Errors
    /// Returns the OS error if `send` fails or if the kernel accepts fewer bytes than `packet`.
    pub fn send(&self, packet: &[u8]) -> io::Result<()> {
        if packet.is_empty() {
            return Ok(());
        }
        loop {
            // SAFETY: `self.0` is an open owned descriptor and `packet` is a valid readable slice
            // of length `packet.len()` for the duration of the call.
            let written = unsafe {
                libc::send(
                    self.0.as_raw_fd(),
                    packet.as_ptr().cast(),
                    packet.len(),
                    libc::MSG_NOSIGNAL,
                )
            };
            if written < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            let written = usize::try_from(written).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "negative byte count from send")
            })?;
            if written != packet.len() {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "short packet write on sequenced-packet socket",
                ));
            }
            return Ok(());
        }
    }

    /// # Errors
    /// Returns the OS error if `recv` fails, or `InvalidData` if the incoming packet exceeded
    /// `buffer.len()` and was truncated by the kernel.
    pub fn recv(&self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            // SAFETY: `self.0` is an open owned descriptor and `buffer` is a valid writable slice
            // of length `buffer.len()`. With `MSG_TRUNC`, Linux writes at most `buffer.len()`
            // bytes and returns the real packet length so truncation is detectable.
            let received = unsafe {
                libc::recv(
                    self.0.as_raw_fd(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    libc::MSG_TRUNC,
                )
            };
            if received < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            let received = usize::try_from(received).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "negative byte count from recv")
            })?;
            if received > buffer.len() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "sequenced-packet message exceeded receive buffer",
                ));
            }
            return Ok(received);
        }
    }
}

fn socket_buffer_capacity<S: AsRawFd>(
    stream: &S,
    option: libc::c_int,
) -> Result<usize, SocketBufferError> {
    let mut capacity: libc::c_int = 0;
    let mut length = libc::socklen_t::try_from(size_of::<libc::c_int>())
        .map_err(SocketBufferError::Unrepresentable)?;
    // SAFETY: `stream` is an open owned descriptor and `option` is `SO_RCVBUF` or `SO_SNDBUF`,
    // which take a writable `c_int` buffer and its exact length for the duration of this call.
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            option,
            std::ptr::from_mut(&mut capacity).cast(),
            std::ptr::from_mut(&mut length),
        )
    };
    if result != 0 {
        return Err(SocketBufferError::Io(io::Error::last_os_error()));
    }
    if capacity <= 0 {
        return Err(SocketBufferError::Invalid(capacity));
    }
    usize::try_from(capacity).map_err(SocketBufferError::Unrepresentable)
}

/// # Errors
/// Returns the platform query failure or an invalid reported capacity.
pub fn receive_buffer_capacity<S: AsRawFd>(stream: &S) -> Result<usize, SocketBufferError> {
    socket_buffer_capacity(stream, libc::SO_RCVBUF)
}

fn send_buffer_capacity<S: AsRawFd>(stream: &S) -> Result<usize, SocketBufferError> {
    socket_buffer_capacity(stream, libc::SO_SNDBUF)
}

pub(crate) fn pair_buffers(
    bridge: &BridgeSocket,
    rust: &BridgeSocket,
) -> Result<(usize, BridgeBuffers), SocketBufferError> {
    let rust_receive = receive_buffer_capacity(rust)?;
    let rust_send = send_buffer_capacity(rust)?;
    let bridge_receive = receive_buffer_capacity(bridge)?;
    let bridge_send = send_buffer_capacity(bridge)?;
    let usable_bridge_send = bridge_send / 2;
    if usable_bridge_send == 0 {
        return Err(SocketBufferError::Invalid(
            i32::try_from(bridge_send).map_err(SocketBufferError::Unrepresentable)?,
        ));
    }
    Ok((
        rust_receive,
        BridgeBuffers {
            inbound: usable_bridge_send.min(rust_receive),
            outbound: bridge_receive.max(rust_send),
        },
    ))
}

impl AsRawFd for BridgeSocket {
    fn as_raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
}

impl IntoRawFd for BridgeSocket {
    fn into_raw_fd(self) -> RawFd {
        self.0.into_raw_fd()
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{BridgeSocket, pair_buffers};

    fn frame(id: u16, payload: &[u8]) -> io::Result<Vec<u8>> {
        let length = u16::try_from(payload.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too long"))?;
        let mut framed = Vec::with_capacity(4 + payload.len());
        framed.extend_from_slice(&length.to_be_bytes());
        framed.extend_from_slice(&id.to_be_bytes());
        framed.extend_from_slice(payload);
        Ok(framed)
    }

    #[test]
    fn preserves_discrete_frame_boundaries_including_empty_and_max_payload() -> io::Result<()> {
        let (sender, receiver) = BridgeSocket::pair()?;
        let empty_start = frame(1, &[])?;
        let small_reply = frame(7, &[0x18, 0x00])?;
        let max_payload = vec![0x5a; usize::from(u16::MAX)];
        let max_frame = frame(3, &max_payload)?;
        let trailing_empty = frame(2, &[])?;

        sender.send(&empty_start)?;
        sender.send(&small_reply)?;
        sender.send(&max_frame)?;
        sender.send(&trailing_empty)?;
        drop(sender);

        let mut buffer = vec![0_u8; max_frame.len()];
        for expected in [&empty_start, &small_reply, &max_frame, &trailing_empty] {
            let bytes_read = receiver.recv(&mut buffer)?;
            assert_eq!(bytes_read, expected.len());
            assert_eq!(&buffer[..bytes_read], expected.as_slice());
        }
        assert_eq!(receiver.recv(&mut buffer)?, 0);
        Ok(())
    }

    #[test]
    fn detects_truncated_packets_when_buffer_is_too_small() -> io::Result<()> {
        let (sender, receiver) = BridgeSocket::pair()?;
        sender.send(b"0123456789abcdef")?;
        let mut small = [0_u8; 4];
        let error = match receiver.recv(&mut small) {
            Err(error) => error,
            Ok(count) => {
                return Err(io::Error::other(format!(
                    "expected truncation error, got {count} bytes"
                )));
            }
        };
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        Ok(())
    }

    #[test]
    fn pair_buffers_allow_full_inbound_packet_without_emsgsize_or_truncation() -> io::Result<()> {
        let (rust, bridge) = BridgeSocket::pair()?;
        let (rust_receive, buffers) = pair_buffers(&bridge, &rust).map_err(io::Error::other)?;
        assert!(buffers.inbound() > 0);
        assert!(buffers.inbound() <= rust_receive);

        let inbound = vec![0x42_u8; buffers.inbound()];
        bridge.send(&inbound)?;
        let mut received = vec![0_u8; rust_receive];
        assert_eq!(rust.recv(&mut received)?, inbound.len());
        assert_eq!(&received[..inbound.len()], inbound.as_slice());

        let max_frame = frame(3, &vec![0x5a_u8; usize::from(u16::MAX)])?;
        assert!(buffers.outbound() >= max_frame.len());
        rust.send(&max_frame)?;
        let mut outbound = vec![0_u8; buffers.outbound()];
        assert_eq!(bridge.recv(&mut outbound)?, max_frame.len());
        assert_eq!(&outbound[..max_frame.len()], max_frame.as_slice());
        Ok(())
    }
}
