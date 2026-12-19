// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Capacity,
    WritePosition,
    MovedAt,
    ReadPosition,
    State,
    Sequence,
    Generation,
    PlayedPosition,
    PlayedTime,
    Advancing,
    Underruns,
}
