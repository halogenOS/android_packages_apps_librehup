// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::io;
use std::net::IpAddr;

use librehup_aap_bootstrap::Error as BootstrapError;
use librehup_cause_chain::CauseChain;

use crate::{
    ConnectError, ConnectionStage, ControlFailure, EndpointError, NetworkRequestError,
    SocketBufferError,
};

#[test]
fn a_wrapper_names_its_own_operation_and_returns_the_inner_error_as_source() {
    let Err(address) = "vehicle".parse::<IpAddr>() else {
        panic!("\"vehicle\" parses as an IP address");
    };
    let buffer = || SocketBufferError::Io(io::Error::other("the socket closed"));
    let control = || ControlFailure::SocketBuffer(buffer());
    let endpoint = || EndpointError::InvalidAddress(address.clone());
    let stage = || ConnectionStage::<io::Error>::InvalidEndpoint(endpoint());
    let cases: [(&dyn StdError, String); 6] = [
        (
            &ControlFailure::Handshake(BootstrapError::HandshakeFailed),
            BootstrapError::HandshakeFailed.to_string(),
        ),
        (&control(), buffer().to_string()),
        (
            &NetworkRequestError::Platform(buffer()),
            buffer().to_string(),
        ),
        (&stage(), endpoint().to_string()),
        (
            &ConnectError::<io::Error>::Control(control()),
            control().to_string(),
        ),
        (
            &ConnectError::Stage {
                stage: stage(),
                status_report: None,
            },
            stage().to_string(),
        ),
    ];
    for (wrapper, inner) in cases {
        assert_eq!(
            wrapper.source().map(ToString::to_string),
            Some(inner.clone())
        );
        assert_ne!(wrapper.to_string(), inner);
    }
}

#[test]
fn a_failed_status_report_is_written_once_after_the_failed_stage() {
    let buffer = || SocketBufferError::Io(io::Error::other("the socket closed"));
    let report = || ControlFailure::SocketBuffer(buffer());
    let stage = || ConnectionStage::<io::Error>::Wifi(io::Error::other("the network is gone"));
    let failure = ConnectError::Stage {
        stage: stage(),
        status_report: Some(report()),
    };
    let written = CauseChain(&failure).to_string();
    assert_eq!(
        failure.source().map(ToString::to_string),
        Some(stage().to_string())
    );
    assert_eq!(
        written.matches(&CauseChain(&report()).to_string()).count(),
        1
    );
    assert_eq!(written.matches(&buffer().to_string()).count(), 1);
}
