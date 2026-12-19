// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Debug, Display, Formatter};
use std::io::{Read, Write};
use std::sync::Arc;

use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::{AlertDescription, ServerConfig, ServerConnection};

use crate::SetupError;
use crate::certificate::{CertificateSubject, generate_self_signed_certificate};
use crate::der::Ia5String;

const RECEIVER_SUBJECT: CertificateSubject = CertificateSubject {
    common_name: "librehup",
    organization: "CarService",
    dns_name: Ia5String::new("librehup.local"),
};

#[derive(Debug)]
pub enum SecurityError {
    TlsSession(rustls::Error),
    TlsRead(std::io::Error),
    TlsProcess(rustls::Error),
    TlsWrite(std::io::Error),
    TlsPlaintextRead(std::io::Error),
    TlsPlaintextWrite(std::io::Error),
}

impl SecurityError {
    #[must_use]
    pub const fn rejects_identity(&self) -> bool {
        match self {
            Self::TlsProcess(rustls::Error::AlertReceived(alert)) => refuses_certificate(*alert),
            Self::TlsSession(_)
            | Self::TlsRead(_)
            | Self::TlsProcess(_)
            | Self::TlsWrite(_)
            | Self::TlsPlaintextRead(_)
            | Self::TlsPlaintextWrite(_) => false,
        }
    }
}

const fn refuses_certificate(alert: AlertDescription) -> bool {
    matches!(
        alert,
        AlertDescription::BadCertificate
            | AlertDescription::UnsupportedCertificate
            | AlertDescription::CertificateRevoked
            | AlertDescription::CertificateExpired
            | AlertDescription::CertificateUnknown
            | AlertDescription::UnknownCA
    )
}

impl Display for SecurityError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TlsSession(_) => formatter.write_str("cannot start the TLS server session"),
            Self::TlsRead(_) => formatter.write_str("cannot read TLS records"),
            Self::TlsProcess(_) => formatter.write_str("cannot process TLS records"),
            Self::TlsWrite(_) => formatter.write_str("cannot write TLS records"),
            Self::TlsPlaintextRead(_) => formatter.write_str("cannot read decrypted TLS data"),
            Self::TlsPlaintextWrite(_) => formatter.write_str("cannot write plaintext TLS data"),
        }
    }
}

impl StdError for SecurityError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::TlsSession(error) | Self::TlsProcess(error) => Some(error),
            Self::TlsRead(error)
            | Self::TlsWrite(error)
            | Self::TlsPlaintextRead(error)
            | Self::TlsPlaintextWrite(error) => Some(error),
        }
    }
}

pub struct GeneratedIdentity {
    identity: Identity,
    certificate: CertificateDer<'static>,
}

impl GeneratedIdentity {
    #[must_use]
    pub const fn identity(&self) -> &Identity {
        &self.identity
    }

    #[must_use]
    pub const fn certificate(&self) -> &CertificateDer<'static> {
        &self.certificate
    }

    #[must_use]
    pub fn into_identity(self) -> Identity {
        self.identity
    }
}

pub struct Identity {
    config: Arc<ServerConfig>,
}

impl Identity {
    /// # Errors
    /// Returns key-generation or TLS identity failures.
    pub fn generate() -> Result<GeneratedIdentity, SetupError> {
        let generated =
            generate_self_signed_certificate(&RECEIVER_SUBJECT).map_err(SetupError::Generate)?;
        let identity = Self::from_der(generated.certificate.clone(), generated.private_key)?;
        Ok(GeneratedIdentity {
            identity,
            certificate: generated.certificate,
        })
    }

    /// # Errors
    /// Rejects malformed or mismatched identity material.
    pub fn from_der(
        certificate: CertificateDer<'static>,
        private_key: PrivatePkcs8KeyDer<'static>,
    ) -> Result<Self, SetupError> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS12])
            .map_err(SetupError::TlsProtocolVersions)?
            .with_no_client_auth()
            .with_single_cert(vec![certificate], private_key.into())
            .map_err(SetupError::TlsIdentity)?;
        Ok(Self {
            config: Arc::new(config),
        })
    }
}

impl Debug for Identity {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Identity").finish_non_exhaustive()
    }
}

pub(crate) struct Security {
    connection: ServerConnection,
}

impl Security {
    pub(crate) fn new(identity: &Identity) -> Result<Self, SecurityError> {
        let connection = ServerConnection::new(Arc::clone(&identity.config))
            .map_err(SecurityError::TlsSession)?;
        Ok(Self { connection })
    }

    pub(crate) fn is_handshaking(&self) -> bool {
        self.connection.is_handshaking()
    }

    pub(crate) fn read(&mut self, bytes: &[u8]) -> Result<(), SecurityError> {
        let mut input = bytes;
        while !input.is_empty() {
            let _bytes_read = self
                .connection
                .read_tls(&mut input)
                .map_err(SecurityError::TlsRead)?;
            let _state = self
                .connection
                .process_new_packets()
                .map_err(SecurityError::TlsProcess)?;
        }
        Ok(())
    }

    pub(crate) fn receive(&mut self, bytes: &[u8]) -> Result<Vec<u8>, SecurityError> {
        self.read(bytes)?;
        self.read_plaintext()
    }

    pub(crate) fn read_plaintext(&mut self) -> Result<Vec<u8>, SecurityError> {
        let mut plaintext = Vec::new();
        let mut block = [0_u8; 16_384];
        loop {
            match self.connection.reader().read(&mut block) {
                Ok(0) => break,
                Ok(count) => plaintext.extend_from_slice(&block[..count]),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(SecurityError::TlsPlaintextRead(error)),
            }
        }
        Ok(plaintext)
    }

    pub(crate) fn encrypt(&mut self, bytes: &[u8]) -> Result<Vec<u8>, SecurityError> {
        self.connection
            .writer()
            .write_all(bytes)
            .map_err(SecurityError::TlsPlaintextWrite)?;
        self.drain()
    }

    pub(crate) fn drain(&mut self) -> Result<Vec<u8>, SecurityError> {
        let mut output = Vec::new();
        while self.connection.wants_write() {
            let _bytes_written = self
                .connection
                .write_tls(&mut output)
                .map_err(SecurityError::TlsWrite)?;
        }
        Ok(output)
    }
}
