// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_protocol::{Identity, SetupError};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};

pub(crate) fn build_tls_identity(
    certificate_der: &[u8],
    private_key_pkcs8_der: &[u8],
) -> Result<Identity, SetupError> {
    Identity::from_der(
        CertificateDer::from(certificate_der.to_vec()),
        PrivatePkcs8KeyDer::from(private_key_pkcs8_der.to_vec()),
    )
}

pub(crate) fn validate_tls_identity(
    certificate_der: &[u8],
    private_key_pkcs8_der: &[u8],
) -> Result<(), SetupError> {
    build_tls_identity(certificate_der, private_key_pkcs8_der).map(drop)
}
