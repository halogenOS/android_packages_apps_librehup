// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::{TemplateColor, TemplateIcon};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bend {
    Slight,
    Normal,
    Sharp,
    UTurn,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OffRampBend {
    Slight,
    Normal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rotation {
    Clockwise,
    Counterclockwise,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FerryKind {
    Boat,
    Train,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DestinationSide {
    Ahead,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManeuverKind {
    Unknown,
    Depart,
    NameChange,
    Straight,
    Keep(Side),
    Turn {
        bend: Bend,
        side: Side,
    },
    OnRamp {
        bend: Bend,
        side: Side,
    },
    OffRamp {
        bend: OffRampBend,
        side: Side,
    },
    Fork(Side),
    Merge(Option<Side>),
    EnterRoundabout(Rotation),
    ExitRoundabout(Rotation),
    CrossRoundabout {
        rotation: Rotation,
        exit: u8,
        exit_angle_degrees: Option<u16>,
    },
    Ferry {
        kind: FerryKind,
        side: Option<Side>,
    },
    Destination(Option<DestinationSide>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Maneuver {
    pub kind: ManeuverKind,
    pub icon: Option<TemplateIcon>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaneShape {
    Unknown,
    Straight,
    Turn { bend: Bend, side: Side },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LaneDirection {
    pub shape: LaneShape,
    pub recommended: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lane {
    pub directions: Vec<LaneDirection>,
}

impl Lane {
    #[must_use]
    pub fn is_recommended(&self) -> bool {
        self.directions
            .iter()
            .any(|direction| direction.recommended)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShownDistanceUnit {
    Meters,
    Kilometers,
    KilometersOneDecimal,
    Miles,
    MilesOneDecimal,
    Feet,
    Yards,
}

impl ShownDistanceUnit {
    #[must_use]
    pub const fn decimals(self) -> usize {
        match self {
            Self::KilometersOneDecimal | Self::MilesOneDecimal => 1,
            Self::Meters | Self::Kilometers | Self::Miles | Self::Feet | Self::Yards => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownDistance {
    pub value: f64,
    pub unit: ShownDistanceUnit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub maneuver: Option<Maneuver>,
    pub lanes: Vec<Lane>,
    pub lanes_image: Option<TemplateIcon>,
    pub cue: Option<String>,
    pub road: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ZonedTime {
    pub since_epoch_millis: i64,
    pub zone_offset_seconds: i32,
}

const MILLIS_PER_SECOND: i64 = 1000;
const SECONDS_PER_MINUTE: i64 = 60;
const MINUTES_PER_DAY: i64 = 24 * 60;

impl ZonedTime {
    #[must_use]
    pub fn hour_and_minute(self) -> Option<(u8, u8)> {
        let local_seconds = self.since_epoch_millis.div_euclid(MILLIS_PER_SECOND)
            + i64::from(self.zone_offset_seconds);
        let minute_of_day = local_seconds
            .div_euclid(SECONDS_PER_MINUTE)
            .rem_euclid(MINUTES_PER_DAY);
        let (hour, minute) = (
            minute_of_day / SECONDS_PER_MINUTE,
            minute_of_day % SECONDS_PER_MINUTE,
        );
        Some((u8::try_from(hour).ok()?, u8::try_from(minute).ok()?))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TravelEstimate {
    pub remaining_distance: Option<ShownDistance>,
    pub remaining_time: Option<Duration>,
    pub arrival: Option<ZonedTime>,
    pub remaining_time_color: Option<TemplateColor>,
    pub remaining_distance_color: Option<TemplateColor>,
    pub trip_text: Option<String>,
    pub trip_icon: Option<TemplateIcon>,
}

impl TravelEstimate {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            remaining_distance: None,
            remaining_time: None,
            arrival: None,
            remaining_time_color: None,
            remaining_distance_color: None,
            trip_text: None,
            trip_icon: None,
        }
    }
}

impl Default for TravelEstimate {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Destination {
    pub name: Option<String>,
    pub address: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trip {
    pub destination: Option<Destination>,
    pub current_step: Option<Step>,
    pub next_step: Option<Step>,
    pub step_estimate: Option<TravelEstimate>,
    pub destination_estimate: Option<TravelEstimate>,
    pub current_road: Option<String>,
    pub loading: bool,
}

impl Trip {
    #[must_use]
    pub fn loading() -> Self {
        Self {
            loading: true,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Routing {
    pub current_step: Step,
    pub current_distance: ShownDistance,
    pub next_step: Option<Step>,
    pub junction_image: Option<TemplateIcon>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavigationMessage {
    pub title: String,
    pub text: Option<String>,
    pub image: Option<TemplateIcon>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NavigationInfo {
    Routing(crate::Loadable<Box<Routing>>),
    Message(NavigationMessage),
}
