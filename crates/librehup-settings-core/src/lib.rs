// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod app_access;
mod cards;
mod change;
mod clock;
mod device_status;
mod device_status_change;
mod display;
mod integrations;
mod keyboard;
mod notifications;
mod security;
mod source;
mod themed_icons;

pub use app_access::{
    AppAccess, AppAccessKey, AppAccessPolicy, ManagedApp, ManagedAppIcon, deduplicate_managed_apps,
};
pub use cards::CardsOnHome;
pub use change::SettingsChange;
pub use clock::{Clock, HalfOfDay, HourCycle, TimeOfDay, TimeOfDayError};
pub use device_status::{
    BatteryLevel, BatteryPower, BatteryReading, DeviceStatus, MobileNetwork, SignalBars,
};
pub use device_status_change::DeviceStatusChange;
pub use display::{
    AppearanceMode, ClockFormat, DisplayChange, DisplayChoice, DisplaySetting, DisplaySettings,
    DriverSide, RememberedDisplay, Side, TaskbarEdge,
};
pub use integrations::{
    IntegrationsAction, IntegrationsStatus, MediaAccess, VehicleCertificateState,
};
pub use keyboard::{
    KeyboardChange, KeyboardLayout, KeyboardPosition, KeyboardSettings, LayoutError,
    RememberedKeyboard, RestoredKeyboard,
};
pub use notifications::{NotificationAccessStatus, NotificationContentMode, NotificationSettings};
pub use security::ConnectionSecuritySettings;
pub use source::{SettingsSource, SettingsWatch};
pub use themed_icons::ThemedIconsReport;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    display: DisplaySettings,
    keyboard: KeyboardSettings,
}

impl Settings {
    #[must_use]
    pub const fn new(display: DisplaySettings, keyboard: KeyboardSettings) -> Self {
        Self { display, keyboard }
    }

    #[must_use]
    pub const fn display(&self) -> &DisplaySettings {
        &self.display
    }

    #[must_use]
    pub const fn keyboard(&self) -> &KeyboardSettings {
        &self.keyboard
    }

    /// # Errors
    /// Returns the refusal of a keyboard layout change, leaving the settings as they are.
    pub fn with(&self, change: SettingsChange) -> Result<Self, LayoutError> {
        let mut changed = self.clone();
        match change {
            SettingsChange::Display(change) => changed.display = self.display.with(change),
            SettingsChange::Keyboard(change) => changed.keyboard = self.keyboard.with(change)?,
        }
        Ok(changed)
    }
}
