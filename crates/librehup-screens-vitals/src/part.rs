// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Part {
    ViewSwitch,
    CardSwitch,
    Empty,
    EmptyGlyph,
    Panel,
    GearBox,
    Tile { column: u16, row: u16 },
    Position,
    Cluster,
    SpeedDial,
    Compass,
    GearDisc,
    Legend,
    Pills,
    CardCruise,
    CardFuel,
}

impl Part {
    pub(crate) fn tag(self) -> String {
        match self {
            Self::ViewSwitch => "vitals-view-switch".to_owned(),
            Self::CardSwitch => "vitals-card-switch".to_owned(),
            Self::Empty => "vitals-empty".to_owned(),
            Self::EmptyGlyph => "vitals-empty-glyph".to_owned(),
            Self::Panel => "vitals-panel".to_owned(),
            Self::GearBox => "vitals-gear-box".to_owned(),
            Self::Tile { column, row } => format!("vitals-tile-{column}-{row}"),
            Self::Position => "vitals-position".to_owned(),
            Self::Cluster => "vitals-cluster".to_owned(),
            Self::SpeedDial => "vitals-speed-dial".to_owned(),
            Self::Compass => "vitals-compass".to_owned(),
            Self::GearDisc => "vitals-gear-disc".to_owned(),
            Self::Legend => "vitals-legend".to_owned(),
            Self::Pills => "vitals-pills".to_owned(),
            Self::CardCruise => "vitals-card-cruise".to_owned(),
            Self::CardFuel => "vitals-card-fuel".to_owned(),
        }
    }
}
