// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Affine, Dp, NumberError, Point, Positive, Rect, Size};
use librehup_vehicle_apps::DriverSide;

const HEIGHT: Dp = Dp::new(357.728);
const NARROWEST: Dp = Dp::new(700.0);
const SMALLEST_SCALE: f64 = 0.1;
const DIAL_INSET: Dp = Dp::new(160.0);
const HORIZON: Dp = Dp::new(128.0);
const DIALS: Dp = Dp::new(186.0);
const GEAR: Dp = Dp::new(60.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Layout {
    page: Size,
    room: Rect,
    scale: Positive,
    pub width: Dp,
    pub height: Dp,
    pub top: Dp,
    speed_x: Dp,
    compass_x: Dp,
}

impl Layout {
    pub(super) fn new(
        page: Size,
        room: Rect,
        driver_side: DriverSide,
    ) -> Result<Self, NumberError> {
        let fits = (room.height / HEIGHT).min(room.width / NARROWEST);
        let scale = fits.clamp(SMALLEST_SCALE, 1.0);
        let (width, height) = (room.width / scale, room.height / scale);
        let (near, far) = (DIAL_INSET, width - DIAL_INSET);
        let (speed_x, compass_x) = match driver_side {
            DriverSide::Left => (near, far),
            DriverSide::Right => (far, near),
        };
        Ok(Self {
            page,
            room,
            scale: Positive::try_new(scale)?,
            width,
            height,
            top: (height - HEIGHT) / 2.0,
            speed_x,
            compass_x,
        })
    }

    pub(super) const fn scale(&self) -> Positive {
        self.scale
    }

    pub(super) fn horizon(&self) -> Dp {
        self.top + HORIZON
    }

    pub(super) fn bottom(&self) -> Dp {
        self.top + HEIGHT
    }

    pub(super) fn speed_center(&self) -> Point {
        Point::new(self.speed_x, self.top + DIALS)
    }

    pub(super) fn compass_center(&self) -> Point {
        Point::new(self.compass_x, self.top + DIALS)
    }

    pub(super) fn gear_center(&self) -> Point {
        Point::new(self.middle(), self.top + GEAR)
    }

    pub(super) fn middle(&self) -> Dp {
        self.width / 2.0
    }

    pub(super) fn drawing(&self) -> Affine {
        let scale = self.scale.get();
        let corner = Point::new(self.room.x, self.room.y);
        Affine::translate(corner).then(Affine::scale(scale, scale))
    }

    pub(super) fn backdrop(&self) -> Backdrop {
        let scale = self.scale.get();
        Backdrop {
            left: (Dp::ZERO - self.room.x) / scale,
            width: self.page.width / scale,
            height: self.height,
        }
    }

    pub(super) fn in_page(&self, rect: Rect) -> Rect {
        let corner = self.drawing().map_point(Point::new(rect.x, rect.y));
        let scale = self.scale.get();
        Rect::new(corner.x, corner.y, rect.width * scale, rect.height * scale)
    }

    pub(super) fn scaled_in_page(&self, rect: Rect) -> Rect {
        let center = self.in_page(rect).center();
        Rect::new(
            center.x - rect.width / 2.0,
            center.y - rect.height / 2.0,
            rect.width,
            rect.height,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Backdrop {
    pub left: Dp,
    pub width: Dp,
    height: Dp,
}

impl Backdrop {
    pub(super) fn right(&self) -> Dp {
        self.left + self.width
    }

    pub(super) fn rect(&self) -> Rect {
        Rect::new(self.left, Dp::ZERO, self.width, self.height)
    }
}
