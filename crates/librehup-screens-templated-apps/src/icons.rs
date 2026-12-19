// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Icon;
use librehup_templated_apps::{
    ActionKind, Bend, FerryKind, LaneShape, ManeuverKind, OffRampBend, Rotation, Side, StandardIcon,
};

pub(crate) struct TemplatedAppIcons {
    pub back: &'static Icon,
    pub alert: &'static Icon,
    pub app: &'static Icon,
    pub error: &'static Icon,
    pub pan: &'static Icon,
    pub compose: &'static Icon,
    pub media: &'static Icon,
    pub loading: &'static Icon,
    pub dismiss: &'static Icon,
    pub search: &'static Icon,
    pub chevron: &'static Icon,
    pub checked: &'static Icon,
    pub unchecked: &'static Icon,
    pub selected: &'static Icon,
    pub unselected: &'static Icon,
    pub delete: &'static Icon,
    pub qr_code: &'static Icon,
    pub sparkles: &'static Icon,
    pub refresh: &'static Icon,
    straight: &'static Icon,
    slight_left: &'static Icon,
    left: &'static Icon,
    sharp_left: &'static Icon,
    u_turn_left: &'static Icon,
    slight_right: &'static Icon,
    right: &'static Icon,
    sharp_right: &'static Icon,
    u_turn_right: &'static Icon,
    fork: &'static Icon,
    merge: &'static Icon,
    clockwise: &'static Icon,
    counterclockwise: &'static Icon,
    boat: &'static Icon,
    train: &'static Icon,
    destination: &'static Icon,
    depart: &'static Icon,
    unknown: &'static Icon,
}

impl TemplatedAppIcons {
    pub(crate) fn new() -> Result<Self, lavashell_lucide::Error> {
        use lavashell_lucide as lucide;
        Ok(Self {
            back: lucide::ARROW_LEFT.icon()?,
            alert: lucide::TRIANGLE_EXCLAMATION_POINT.icon()?,
            app: lucide::LAYOUT_GRID.icon()?,
            error: lucide::CIRCLE_EXCLAMATION_POINT.icon()?,
            pan: lucide::MOVE.icon()?,
            compose: lucide::SQUARE_PEN.icon()?,
            media: lucide::PLAY.icon()?,
            loading: lucide::LOADER_CIRCLE.icon()?,
            dismiss: lucide::X.icon()?,
            search: lucide::SEARCH.icon()?,
            chevron: lucide::CHEVRON_RIGHT.icon()?,
            checked: lucide::TOGGLE_RIGHT.icon()?,
            unchecked: lucide::TOGGLE_LEFT.icon()?,
            selected: lucide::CIRCLE_DOT.icon()?,
            unselected: lucide::CIRCLE.icon()?,
            delete: lucide::DELETE.icon()?,
            qr_code: lucide::QR_CODE.icon()?,
            sparkles: lucide::SPARKLES.icon()?,
            refresh: lucide::REFRESH_CW.icon()?,
            straight: lucide::ARROW_UP.icon()?,
            slight_left: lucide::ARROW_UP_LEFT.icon()?,
            left: lucide::CORNER_UP_LEFT.icon()?,
            sharp_left: lucide::MOVE_DOWN_LEFT.icon()?,
            u_turn_left: lucide::UNDO_2.icon()?,
            slight_right: lucide::ARROW_UP_RIGHT.icon()?,
            right: lucide::CORNER_UP_RIGHT.icon()?,
            sharp_right: lucide::MOVE_DOWN_RIGHT.icon()?,
            u_turn_right: lucide::REDO_2.icon()?,
            fork: lucide::SPLIT.icon()?,
            merge: lucide::MERGE.icon()?,
            clockwise: lucide::ROTATE_CW.icon()?,
            counterclockwise: lucide::ROTATE_CCW.icon()?,
            boat: lucide::SHIP.icon()?,
            train: lucide::TRAIN_FRONT.icon()?,
            destination: lucide::FLAG.icon()?,
            depart: lucide::NAVIGATION_2.icon()?,
            unknown: lucide::SIGNPOST.icon()?,
        })
    }

    pub(crate) const fn standard(&self, icon: StandardIcon) -> &'static Icon {
        match icon {
            StandardIcon::Back => self.back,
            StandardIcon::Alert => self.alert,
            StandardIcon::AppIcon => self.app,
            StandardIcon::Error => self.error,
            StandardIcon::Pan => self.pan,
            StandardIcon::ComposeMessage => self.compose,
            StandardIcon::MediaPlayback => self.media,
        }
    }

    pub(crate) const fn of_action(&self, kind: ActionKind) -> Option<&'static Icon> {
        match kind {
            ActionKind::Custom => None,
            ActionKind::AppIcon => Some(self.app),
            ActionKind::Back => Some(self.back),
            ActionKind::Pan => Some(self.pan),
            ActionKind::ComposeMessage => Some(self.compose),
            ActionKind::MediaPlayback => Some(self.media),
        }
    }

    const fn turn(&self, bend: Bend, side: Side) -> &'static Icon {
        match (bend, side) {
            (Bend::Slight, Side::Left) => self.slight_left,
            (Bend::Normal, Side::Left) => self.left,
            (Bend::Sharp, Side::Left) => self.sharp_left,
            (Bend::UTurn, Side::Left) => self.u_turn_left,
            (Bend::Slight, Side::Right) => self.slight_right,
            (Bend::Normal, Side::Right) => self.right,
            (Bend::Sharp, Side::Right) => self.sharp_right,
            (Bend::UTurn, Side::Right) => self.u_turn_right,
        }
    }

    const fn toward(&self, side: Option<Side>) -> &'static Icon {
        match side {
            None => self.straight,
            Some(side) => self.turn(Bend::Slight, side),
        }
    }

    pub(crate) const fn maneuver(&self, kind: ManeuverKind) -> &'static Icon {
        match kind {
            ManeuverKind::Unknown => self.unknown,
            ManeuverKind::Depart => self.depart,
            ManeuverKind::NameChange | ManeuverKind::Straight => self.straight,
            ManeuverKind::Keep(side) => self.toward(Some(side)),
            ManeuverKind::Turn { bend, side } | ManeuverKind::OnRamp { bend, side } => {
                self.turn(bend, side)
            }
            ManeuverKind::OffRamp { bend, side } => match bend {
                OffRampBend::Slight => self.turn(Bend::Slight, side),
                OffRampBend::Normal => self.turn(Bend::Normal, side),
            },
            ManeuverKind::Fork(_) => self.fork,
            ManeuverKind::Merge(_) => self.merge,
            ManeuverKind::EnterRoundabout(rotation)
            | ManeuverKind::ExitRoundabout(rotation)
            | ManeuverKind::CrossRoundabout { rotation, .. } => match rotation {
                Rotation::Clockwise => self.clockwise,
                Rotation::Counterclockwise => self.counterclockwise,
            },
            ManeuverKind::Ferry { kind, .. } => match kind {
                FerryKind::Boat => self.boat,
                FerryKind::Train => self.train,
            },
            ManeuverKind::Destination(_) => self.destination,
        }
    }

    pub(crate) const fn lane(&self, shape: LaneShape) -> &'static Icon {
        match shape {
            LaneShape::Unknown | LaneShape::Straight => self.straight,
            LaneShape::Turn { bend, side } => self.turn(bend, side),
        }
    }
}
