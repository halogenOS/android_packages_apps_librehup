// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::fs::File;
use std::io::{self, Read};
use std::net::Shutdown;
use std::num::{NonZeroUsize, TryFromIntError};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;

use crate::AccessoryStream;

pub struct AccessoryParts {
    pub reader: AccessoryReader,
    pub writer: AccessoryStream,
    pub cancellation: AccessoryReadCancellation,
    pub read_capacity: NonZeroUsize,
}

pub struct AccessoryReader {
    stream: File,
    cancelled: UnixStream,
}

pub struct AccessoryReadCancellation(UnixStream);

impl AccessoryReadCancellation {
    /// # Errors
    /// Returns the cancellation-socket shutdown failure.
    pub fn cancel(&self) -> io::Result<()> {
        self.0.shutdown(Shutdown::Both)
    }
}

impl AccessoryStream {
    /// # Errors
    /// Returns descriptor, cancellation-socket or buffer-capacity failures.
    pub fn into_parts(self) -> Result<AccessoryParts, AccessorySplitError> {
        let reader = self.file.try_clone().map_err(AccessorySplitError::Io)?;
        let capacity = self
            .file
            .metadata()
            .map_err(AccessorySplitError::Io)?
            .blksize();
        let read_capacity = usize::try_from(capacity).map_err(AccessorySplitError::BufferSize)?;
        let read_capacity =
            NonZeroUsize::new(read_capacity).ok_or(AccessorySplitError::EmptyBuffer)?;
        let (cancelled, cancellation) = UnixStream::pair().map_err(AccessorySplitError::Io)?;
        Ok(AccessoryParts {
            reader: AccessoryReader {
                stream: reader,
                cancelled,
            },
            writer: self,
            cancellation: AccessoryReadCancellation(cancellation),
            read_capacity,
        })
    }
}

impl Read for AccessoryReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        loop {
            let mut descriptors = [
                libc::pollfd {
                    fd: self.stream.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: self.cancelled.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let count = libc::nfds_t::try_from(descriptors.len()).map_err(io::Error::other)?;
            // SAFETY: The poll declaration accepts a mutable array and its exact element count.
            // Both descriptors remain open for the call, and poll does not retain the pointer.
            // A timeout of negative one specifies an infinite wait for poll, so input and
            // cancellation are event-driven.
            let ready = unsafe { libc::poll(descriptors.as_mut_ptr(), count, -1) };
            if ready < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if descriptors[1].revents != 0 {
                return Ok(0);
            }
            if descriptors[0].revents != 0 {
                return self.stream.read(buffer);
            }
        }
    }
}

#[derive(Debug)]
pub enum AccessorySplitError {
    Io(io::Error),
    BufferSize(TryFromIntError),
    EmptyBuffer,
}

impl Display for AccessorySplitError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(_) => formatter.write_str("cannot split the USB accessory descriptor"),
            Self::BufferSize(_) => {
                formatter.write_str("the USB accessory buffer size is unrepresentable")
            }
            Self::EmptyBuffer => formatter.write_str("the USB accessory buffer size is zero"),
        }
    }
}

impl StdError for AccessorySplitError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::BufferSize(error) => Some(error),
            Self::EmptyBuffer => None,
        }
    }
}
