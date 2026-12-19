// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Dp, Size};
use librehup_vehicle_apps::DriverSide;

use crate::metrics::{COLUMNS, PANEL_NARROWEST, PANEL_SHARE, PANEL_WIDEST, ROWS, TILE_NARROWEST};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Cell {
    pub column: u16,
    pub row: u16,
}

pub(super) struct Grid {
    pub panel: Option<Dp>,
    pub columns: u16,
    pub cell: Size,
    pub gap: Dp,
}

impl Grid {
    pub(super) fn of(room: Size, gap: Dp, with_panel: bool) -> Self {
        let width = room.width;
        let beside = |panel: Dp| width - panel - gap;
        let room_for_tiles = with_panel.then_some(PANEL_NARROWEST).map_or(width, beside);
        let row_of = |columns: u16| (TILE_NARROWEST + gap) * f64::from(columns);
        let columns = (1..=COLUMNS)
            .rev()
            .find(|&columns| row_of(columns) - gap <= room_for_tiles)
            .unwrap_or(1);
        let panel = with_panel.then(|| {
            let share = (width * PANEL_SHARE).min(width - row_of(columns));
            share.max(PANEL_NARROWEST).min(PANEL_WIDEST)
        });
        let tiles = panel.map_or(width, beside).max(Dp::ZERO);
        Self {
            panel,
            columns,
            cell: Size::new(share(tiles, columns, gap), share(room.height, ROWS, gap)),
            gap,
        }
    }

    pub(super) fn fits_position(&self, tiles: usize) -> bool {
        tiles + usize::from(ROWS - 1) <= usize::from(self.columns * ROWS)
    }

    pub(super) const fn passenger_side(&self) -> u16 {
        self.columns - 1
    }

    pub(super) fn cells(&self, with_position: bool) -> impl Iterator<Item = Cell> {
        let (columns, passenger_side) = (self.columns, self.passenger_side());
        (0..ROWS)
            .flat_map(move |row| (0..columns).map(move |column| Cell { column, row }))
            .filter(move |cell| !with_position || cell.column != passenger_side || cell.row == 0)
    }

    pub(super) fn columns_from_left(&self, driver_side: DriverSide) -> Vec<u16> {
        driver_side.left_to_right((0..self.columns).collect())
    }

    pub(super) fn height(&self, rows: u16) -> Dp {
        let rows = f64::from(rows);
        self.cell.height * rows + self.gap * (rows - 1.0)
    }
}

fn share(length: Dp, count: u16, gap: Dp) -> Dp {
    let count = f64::from(count);
    (length - gap * (count - 1.0)) / count
}
