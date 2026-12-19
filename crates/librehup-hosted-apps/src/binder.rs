// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_media_core::MediaAction;

use crate::{BindingId, ServiceName};

pub trait AppBinder {
    type Error;

    /// # Errors
    /// Returns the platform failure that stopped the listing.
    fn list_apps(&mut self) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the platform failure that stopped the bind.
    fn bind(
        &mut self,
        binding: BindingId,
        app: &ServiceName,
        pause: Duration,
    ) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the platform failure that stopped the attach.
    fn attach(&mut self, binding: BindingId) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the platform failure that stopped the call.
    fn control_media(&mut self, binding: BindingId, action: MediaAction)
    -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the platform failure that stopped the unbind.
    fn unbind(&mut self, binding: BindingId) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the platform failure that stopped the close.
    fn close(self) -> Result<(), Self::Error>
    where
        Self: Sized;
}
