// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Axis, Dp, Rect, Size};
use librehup_shell_insets::Edge;

const PORTRAIT_BELOW: f64 = 1.2;

const PASSENGER_COLUMN: Extent = Extent {
    share: 0.36,
    least: Dp::new(300.0),
    most: Dp::new(340.0),
};

const PORTRAIT_BAND: Extent = Extent {
    share: 0.38,
    least: Dp::new(96.0),
    most: Dp::new(320.0),
};

struct Extent {
    share: f64,
    least: Dp,
    most: Dp,
}

impl Extent {
    fn of(&self, length: Dp) -> Dp {
        (length * self.share)
            .max(self.least)
            .min(self.most)
            .min(length)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassengerSide {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CardPlace {
    WholeRoom,
    PassengerColumn(PassengerSide),
    PortraitBand,
}

impl CardPlace {
    #[must_use]
    pub fn beside_home_app(screen: Size, passenger: PassengerSide) -> Self {
        if screen.width / screen.height < PORTRAIT_BELOW {
            Self::PortraitBand
        } else {
            Self::PassengerColumn(passenger)
        }
    }

    #[must_use]
    pub fn area(self, room: Rect) -> Rect {
        match self {
            Self::WholeRoom => room,
            Self::PassengerColumn(side) => {
                let width = PASSENGER_COLUMN.of(room.width);
                let x = match side {
                    PassengerSide::Left => room.x,
                    PassengerSide::Right => room.x + room.width - width,
                };
                Rect::new(x, room.y, width, room.height)
            }
            Self::PortraitBand => {
                let height = PORTRAIT_BAND.of(room.height);
                Rect::new(room.x, room.y + room.height - height, room.width, height)
            }
        }
    }

    #[must_use]
    pub const fn edge(self) -> Option<Edge> {
        match self {
            Self::WholeRoom => None,
            Self::PassengerColumn(PassengerSide::Left) => Some(Edge::Left),
            Self::PassengerColumn(PassengerSide::Right) => Some(Edge::Right),
            Self::PortraitBand => Some(Edge::Bottom),
        }
    }

    pub(crate) const fn axis(self) -> Axis {
        match self {
            Self::WholeRoom | Self::PassengerColumn(_) => Axis::Vertical,
            Self::PortraitBand => Axis::Horizontal,
        }
    }
}
