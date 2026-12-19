// SPDX-License-Identifier: GPL-3.0-only
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};

use librehup_projection_api::TransportId;

#[derive(Debug)]
pub struct AccessoryStream {
    pub(crate) file: File,
}

impl From<OwnedFd> for AccessoryStream {
    fn from(descriptor: OwnedFd) -> Self {
        Self {
            file: File::from(descriptor),
        }
    }
}

impl AccessoryStream {
    #[must_use]
    pub fn transport_id(&self) -> TransportId {
        TransportId::new(format!("usb:{}", self.file.as_raw_fd()))
    }
}

impl Read for AccessoryStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl Write for AccessoryStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.file.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
