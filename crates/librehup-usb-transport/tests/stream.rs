// SPDX-License-Identifier: GPL-3.0-only
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

use librehup_usb_transport::AccessoryStream;

fn pair() -> (AccessoryStream, UnixStream) {
    let Ok((accessory, peer)) = UnixStream::pair() else {
        panic!("cannot create accessory test stream");
    };
    (AccessoryStream::from(OwnedFd::from(accessory)), peer)
}

#[test]
fn receives_exact_bytes_from_the_descriptor() {
    let (mut accessory, mut peer) = pair();
    if let Err(error) = peer.write_all(&[1, 2, 3]) {
        panic!("cannot write test bytes: {error}");
    }
    let mut buffer = [0; 8];

    assert!(matches!(accessory.read(&mut buffer), Ok(3)));
    assert_eq!(&buffer[..3], &[1, 2, 3]);
}

#[test]
fn sends_every_byte_to_the_descriptor() {
    let (mut accessory, mut peer) = pair();

    if let Err(error) = accessory.write_all(&[4, 5, 6]) {
        panic!("accessory send failed: {error}");
    }

    let mut buffer = [0; 3];
    if let Err(error) = peer.read_exact(&mut buffer) {
        panic!("cannot read test bytes: {error}");
    }
    assert_eq!(buffer, [4, 5, 6]);
}

#[test]
fn a_closed_peer_is_eof() {
    let (mut accessory, peer) = pair();
    drop(peer);
    let mut buffer = [0; 1];

    assert!(matches!(accessory.read(&mut buffer), Ok(0)));
}

#[test]
fn an_empty_buffer_returns_without_reading() {
    let (mut accessory, _peer) = pair();

    assert!(matches!(accessory.read(&mut []), Ok(0)));
}
