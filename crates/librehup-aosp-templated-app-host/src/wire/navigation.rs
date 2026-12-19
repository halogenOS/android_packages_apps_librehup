// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_templated_apps::{
    Bend, Destination, DestinationSide, FerryKind, Lane, LaneDirection, LaneShape, Loadable,
    Maneuver, ManeuverKind, NavigationInfo, NavigationMessage, OffRampBend, Rotation, Routing,
    ShownDistance, ShownDistanceUnit, Side, Step, TemplateColor, TravelEstimate, Trip, ZonedTime,
};
use serde::Deserialize;

use crate::wire::look::{WireColor, WireIcon, icon};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireSide {
    Left,
    Right,
}

impl From<WireSide> for Side {
    fn from(side: WireSide) -> Self {
        match side {
            WireSide::Left => Self::Left,
            WireSide::Right => Self::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireBend {
    Slight,
    Normal,
    Sharp,
    UTurn,
}

impl From<WireBend> for Bend {
    fn from(bend: WireBend) -> Self {
        match bend {
            WireBend::Slight => Self::Slight,
            WireBend::Normal => Self::Normal,
            WireBend::Sharp => Self::Sharp,
            WireBend::UTurn => Self::UTurn,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireOffRampBend {
    Slight,
    Normal,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireRotation {
    Clockwise,
    Counterclockwise,
}

impl From<WireRotation> for Rotation {
    fn from(rotation: WireRotation) -> Self {
        match rotation {
            WireRotation::Clockwise => Self::Clockwise,
            WireRotation::Counterclockwise => Self::Counterclockwise,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireFerry {
    Boat,
    Train,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireDestinationSide {
    Ahead,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WireManeuverKind {
    Depart,
    NameChange,
    Straight,
    Keep {
        side: WireSide,
    },
    Turn {
        bend: WireBend,
        side: WireSide,
    },
    OnRamp {
        bend: WireBend,
        side: WireSide,
    },
    OffRamp {
        bend: WireOffRampBend,
        side: WireSide,
    },
    Fork {
        side: WireSide,
    },
    Merge {
        side: Option<WireSide>,
    },
    EnterRoundabout {
        rotation: WireRotation,
    },
    ExitRoundabout {
        rotation: WireRotation,
    },
    CrossRoundabout {
        rotation: WireRotation,
        exit: u8,
        exit_angle_degrees: Option<u16>,
    },
    Ferry {
        ferry: WireFerry,
        side: Option<WireSide>,
    },
    Destination {
        side: Option<WireDestinationSide>,
    },
    #[serde(other)]
    Unknown,
}

impl From<WireManeuverKind> for ManeuverKind {
    fn from(kind: WireManeuverKind) -> Self {
        match kind {
            WireManeuverKind::Unknown => Self::Unknown,
            WireManeuverKind::Depart => Self::Depart,
            WireManeuverKind::NameChange => Self::NameChange,
            WireManeuverKind::Straight => Self::Straight,
            WireManeuverKind::Keep { side } => Self::Keep(side.into()),
            WireManeuverKind::Turn { bend, side } => Self::Turn {
                bend: bend.into(),
                side: side.into(),
            },
            WireManeuverKind::OnRamp { bend, side } => Self::OnRamp {
                bend: bend.into(),
                side: side.into(),
            },
            WireManeuverKind::OffRamp { bend, side } => Self::OffRamp {
                bend: match bend {
                    WireOffRampBend::Slight => OffRampBend::Slight,
                    WireOffRampBend::Normal => OffRampBend::Normal,
                },
                side: side.into(),
            },
            WireManeuverKind::Fork { side } => Self::Fork(side.into()),
            WireManeuverKind::Merge { side } => Self::Merge(side.map(Side::from)),
            WireManeuverKind::EnterRoundabout { rotation } => {
                Self::EnterRoundabout(rotation.into())
            }
            WireManeuverKind::ExitRoundabout { rotation } => Self::ExitRoundabout(rotation.into()),
            WireManeuverKind::CrossRoundabout {
                rotation,
                exit,
                exit_angle_degrees,
            } => Self::CrossRoundabout {
                rotation: rotation.into(),
                exit,
                exit_angle_degrees,
            },
            WireManeuverKind::Ferry { ferry, side } => Self::Ferry {
                kind: match ferry {
                    WireFerry::Boat => FerryKind::Boat,
                    WireFerry::Train => FerryKind::Train,
                },
                side: side.map(Side::from),
            },
            WireManeuverKind::Destination { side } => {
                Self::Destination(side.map(|side| match side {
                    WireDestinationSide::Ahead => DestinationSide::Ahead,
                    WireDestinationSide::Left => DestinationSide::Left,
                    WireDestinationSide::Right => DestinationSide::Right,
                }))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireManeuver {
    kind: WireManeuverKind,
    icon: Option<WireIcon>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WireLaneShape {
    Straight,
    Turn {
        bend: WireBend,
        side: WireSide,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireLaneDirection {
    shape: WireLaneShape,
    recommended: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireLane {
    directions: Vec<WireLaneDirection>,
}

impl From<WireLane> for Lane {
    fn from(lane: WireLane) -> Self {
        Self {
            directions: (lane.directions.into_iter())
                .map(|direction| LaneDirection {
                    shape: match direction.shape {
                        WireLaneShape::Unknown => LaneShape::Unknown,
                        WireLaneShape::Straight => LaneShape::Straight,
                        WireLaneShape::Turn { bend, side } => LaneShape::Turn {
                            bend: bend.into(),
                            side: side.into(),
                        },
                    },
                    recommended: direction.recommended,
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireStep {
    maneuver: Option<WireManeuver>,
    lanes: Vec<WireLane>,
    lanes_image: Option<WireIcon>,
    cue: Option<String>,
    road: Option<String>,
}

impl From<WireStep> for Step {
    fn from(step: WireStep) -> Self {
        Self {
            maneuver: step.maneuver.map(|maneuver| Maneuver {
                kind: maneuver.kind.into(),
                icon: icon(maneuver.icon),
            }),
            lanes: step.lanes.into_iter().map(Lane::from).collect(),
            lanes_image: icon(step.lanes_image),
            cue: step.cue,
            road: step.road,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireDistanceUnit {
    Meters,
    Kilometers,
    KilometersOneDecimal,
    Miles,
    MilesOneDecimal,
    Feet,
    Yards,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireDistance {
    value: f64,
    unit: WireDistanceUnit,
}

impl From<WireDistance> for ShownDistance {
    fn from(distance: WireDistance) -> Self {
        Self {
            value: distance.value,
            unit: match distance.unit {
                WireDistanceUnit::Meters => ShownDistanceUnit::Meters,
                WireDistanceUnit::Kilometers => ShownDistanceUnit::Kilometers,
                WireDistanceUnit::KilometersOneDecimal => ShownDistanceUnit::KilometersOneDecimal,
                WireDistanceUnit::Miles => ShownDistanceUnit::Miles,
                WireDistanceUnit::MilesOneDecimal => ShownDistanceUnit::MilesOneDecimal,
                WireDistanceUnit::Feet => ShownDistanceUnit::Feet,
                WireDistanceUnit::Yards => ShownDistanceUnit::Yards,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireZonedTime {
    since_epoch_millis: i64,
    zone_offset_seconds: i32,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireTravelEstimate {
    remaining_distance: Option<WireDistance>,
    remaining_seconds: Option<u64>,
    arrival: Option<WireZonedTime>,
    remaining_time_color: Option<WireColor>,
    remaining_distance_color: Option<WireColor>,
    trip_text: Option<String>,
    trip_icon: Option<WireIcon>,
}

impl From<WireTravelEstimate> for TravelEstimate {
    fn from(estimate: WireTravelEstimate) -> Self {
        Self {
            remaining_distance: estimate.remaining_distance.map(ShownDistance::from),
            remaining_time: estimate.remaining_seconds.map(Duration::from_secs),
            arrival: estimate.arrival.map(|arrival| ZonedTime {
                since_epoch_millis: arrival.since_epoch_millis,
                zone_offset_seconds: arrival.zone_offset_seconds,
            }),
            remaining_time_color: estimate.remaining_time_color.map(TemplateColor::from),
            remaining_distance_color: estimate.remaining_distance_color.map(TemplateColor::from),
            trip_text: estimate.trip_text,
            trip_icon: icon(estimate.trip_icon),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireDestination {
    name: Option<String>,
    address: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireTrip {
    destination: Option<WireDestination>,
    current_step: Option<WireStep>,
    next_step: Option<WireStep>,
    step_estimate: Option<WireTravelEstimate>,
    destination_estimate: Option<WireTravelEstimate>,
    current_road: Option<String>,
    loading: bool,
}

impl From<WireTrip> for Trip {
    fn from(trip: WireTrip) -> Self {
        Self {
            destination: trip.destination.map(|destination| Destination {
                name: destination.name,
                address: destination.address,
            }),
            current_step: trip.current_step.map(Step::from),
            next_step: trip.next_step.map(Step::from),
            step_estimate: trip.step_estimate.map(TravelEstimate::from),
            destination_estimate: trip.destination_estimate.map(TravelEstimate::from),
            current_road: trip.current_road,
            loading: trip.loading,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireRouting {
    current_step: WireStep,
    current_distance: WireDistance,
    next_step: Option<WireStep>,
    junction_image: Option<WireIcon>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WireNavigationInfo {
    Routing {
        routing: Option<Box<WireRouting>>,
    },
    Message {
        title: String,
        text: Option<String>,
        image: Option<WireIcon>,
    },
}

impl From<WireNavigationInfo> for NavigationInfo {
    fn from(info: WireNavigationInfo) -> Self {
        match info {
            WireNavigationInfo::Routing { routing } => {
                Self::Routing(routing.map_or(Loadable::Loading, |routing| {
                    Loadable::Loaded(Box::new(Routing {
                        current_step: routing.current_step.into(),
                        current_distance: routing.current_distance.into(),
                        next_step: routing.next_step.map(Step::from),
                        junction_image: icon(routing.junction_image),
                    }))
                }))
            }
            WireNavigationInfo::Message { title, text, image } => {
                Self::Message(NavigationMessage {
                    title,
                    text,
                    image: icon(image),
                })
            }
        }
    }
}
