// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_templated_apps::{
    TemplatedAppId, TemplatedAppInteraction, VehicleDisplay, VehicleHardwareData,
};

use crate::{SessionToken, StartRequestId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartAnswer {
    Deliver(SessionToken),
    Dial,
    Refuse,
}

pub trait TemplatedAppPlatform {
    type Error;

    /// # Errors
    /// Returns the failure to ask for the listing.
    fn list_apps(&mut self) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to start the binding.
    fn bind(&mut self, session: SessionToken, app: &TemplatedAppId) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to end the binding.
    fn unbind(&mut self, session: SessionToken) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to pass the call on.
    fn resume(&mut self, session: SessionToken) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to pass the call on.
    fn pause(&mut self, session: SessionToken) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to pass the call on.
    fn start_new_task(&mut self, session: SessionToken) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to pass the call on.
    fn stop_navigation(&mut self, session: SessionToken) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to pass the interaction on.
    fn interact(
        &mut self,
        session: SessionToken,
        interaction: &TemplatedAppInteraction,
    ) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to pass the answer on.
    fn answer_start(
        &mut self,
        request: StartRequestId,
        answer: StartAnswer,
    ) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to schedule the end.
    fn schedule_toast_end(
        &mut self,
        session: SessionToken,
        shown_for: Duration,
    ) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to pass the data on.
    fn set_vehicle(&mut self, data: &VehicleHardwareData) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to pass the display on.
    fn set_display(&mut self, display: &VehicleDisplay) -> Result<(), Self::Error>;

    /// # Errors
    /// Returns the failure to close the platform.
    fn close(self) -> Result<(), Self::Error>;
}
