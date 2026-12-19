// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::io;

use crate::{Error, LinkError, RouterError, SecurityError, SetupError};

#[test]
fn a_wrapper_names_its_own_operation_and_returns_the_inner_error_as_source() {
    let framing = || Error::UnknownFlagBits(0xf0);
    let tls = || SecurityError::TlsRead(io::Error::other("the socket closed"));
    let link = || LinkError::Security(tls());
    let cases: [(&dyn StdError, String); 5] = [
        (&LinkError::Framing(framing()), framing().to_string()),
        (&LinkError::Security(tls()), tls().to_string()),
        (&SetupError::Framing(framing()), framing().to_string()),
        (&SetupError::Security(tls()), tls().to_string()),
        (&RouterError::<io::Error>::Link(link()), link().to_string()),
    ];
    for (wrapper, inner) in cases {
        assert_eq!(
            wrapper.source().map(ToString::to_string),
            Some(inner.clone())
        );
        assert_ne!(wrapper.to_string(), inner);
    }
}
