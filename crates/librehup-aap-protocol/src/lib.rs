// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod certificate;
mod certificate_error;
mod der;
mod error;
mod frame;
mod link;
mod link_error;
mod message;
mod router;
mod router_error;
mod security;
mod service;
mod setup;
mod setup_error;
#[cfg(test)]
mod tests;

pub use certificate_error::CertificateError;
pub use error::Error;
pub use frame::{Decoder, FragmentKind, Frame, PLAINTEXT_FRAGMENT_SIZE};
pub use link::Link;
pub use link_error::LinkError;
pub use message::{Assembler, Message};
pub use router::{ReceiveStatus, Router};
pub use router_error::RouterError;
pub use security::{GeneratedIdentity, Identity, SecurityError};
pub use service::{ChannelId, Offer, Outbox, Service, ServiceAdapter};
pub use setup::{AuthenticatedSetup, Setup, SetupEvent};
pub use setup_error::SetupError;
