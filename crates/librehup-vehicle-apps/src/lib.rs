// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod card;
mod error;
mod home;
mod home_tab;
mod units;

use lavashell_core::prelude::{Align, Icon, Insets, Size, Ui};
use librehup_screens_theme::{PartLook, VehicleTheme};
use librehup_shell_model::IncludedAppKey;

pub use card::{AppCard, CardSettings, CardSwitch, CardView, CardsOnHomeChoice};
pub use error::AppBuildError;
pub use home::HomeAppsChoice;
pub use home_tab::{AvailableHomeApp, HomeChoices, OfferedCard};
pub use units::{DistanceUnit, LengthUnit, SpeedUnit, Unit, UnitNames};

pub struct VehicleApp {
    pub name: &'static str,
    pub icon: &'static Icon,
    pub page: Box<dyn AppPage>,
    pub card: Option<AppCard>,
    pub home: Option<IncludedAppKey>,
}

pub trait AppPage {
    fn compose(
        &self,
        ui: &mut Ui,
        theme: &VehicleTheme,
        area: &PageArea,
        card: Option<&CardSwitch>,
    );

    fn look(&self) -> PartLook {
        PartLook::Vehicle
    }

    fn follow_sources(&self) {}

    fn can_go_back(&self) -> bool {
        false
    }

    fn go_back(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageArea {
    pub size: Size,
    pub covered: Insets,
    pub content: Insets,
    pub driver_side: DriverSide,
    pub units: MeasurementSystem,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DriverSide {
    Left,
    Right,
}

impl DriverSide {
    #[must_use]
    pub const fn align(self) -> Align {
        match self {
            Self::Left => Align::Start,
            Self::Right => Align::End,
        }
    }

    #[must_use]
    pub fn left_to_right<T>(self, mut parts: Vec<T>) -> Vec<T> {
        if self == Self::Right {
            parts.reverse();
        }
        parts
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementSystem {
    Metric,
    Imperial,
}
