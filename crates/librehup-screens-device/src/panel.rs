// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Axis, Deferred, Dp, Insets, Modifier, NodeRef, TEXT_SCALING, Ui};

use crate::controls::Device;
use crate::metrics::{
    CONTENT_TOP, LIST_TOP, PANEL_BOTTOM, PANEL_CORNERS, PANEL_HORIZONTAL, PANEL_TOP, ROW_LINES_GAP,
    ROW_MINIMUM, ROW_VERTICAL,
};
use crate::part::Part;
use crate::presentation::{Overview, Presentation, Row};
use crate::state::{Connection, DeviceState};

impl Device<'_> {
    pub(crate) fn compose_panel(
        &self,
        ui: &mut Ui,
        state: &DeviceState,
        presentation: &Presentation<'_>,
    ) {
        let panel = Modifier::new()
            .tag(Part::Panel.tag())
            .weight(1.0)
            .fill_max_width()
            .clip(PANEL_CORNERS)
            .background(self.theme.colors.surface_container_low)
            .insets(Insets {
                top: PANEL_TOP,
                bottom: PANEL_BOTTOM,
                ..Insets::default()
            });
        let (room, header) = (NodeRef::new(), NodeRef::new());
        ui.column(panel, |ui| {
            if presentation.overview.is_some() {
                let measured_room = Modifier::new()
                    .node_ref(&room)
                    .out_of_flow()
                    .fill_max_width()
                    .fill_max_height();
                ui.spacer(Dp::ZERO, Dp::ZERO, measured_room);
            }
            let body = Modifier::new().weight(1.0).fill_max_width();
            ui.scroll(Axis::Vertical, body, |ui| {
                if let Some(overview) = presentation.overview {
                    let min_overview = self.overview_minimum_height(ui, overview);
                    let natural = Modifier::new().node_ref(&header).fill_max_width();
                    ui.column(natural, |ui| {
                        self.compose_header(ui, &state.connection, presentation, state.hour_cycle);
                    });
                    if matches!(state.connection, Connection::ChoosingVehicle { .. })
                        && !presentation.rows.is_empty()
                    {
                        let min_list = self.minimum_lazy_row_height(ui);
                        let shortest = CONTENT_TOP + min_overview + LIST_TOP + min_list;
                        let content_height = (room.height().zip(&header.height()))
                            .map(move |(room, header)| (room - header).max(shortest));
                        self.compose_lazy_content(
                            ui,
                            overview,
                            min_overview,
                            &presentation.rows,
                            content_height,
                        );
                    } else {
                        self.compose_inline_content(
                            ui,
                            overview,
                            &presentation.rows,
                            &room,
                            &header,
                        );
                    }
                } else {
                    self.compose_header(ui, &state.connection, presentation, state.hour_cycle);
                    if !presentation.rows.is_empty() {
                        let insets = Modifier::new().insets(content_insets());
                        self.compose_inline_rows(ui, &presentation.rows, insets);
                    }
                }
            });
        });
    }

    fn minimum_lazy_row_height(&self, ui: &Ui) -> Dp {
        let scaling = ui.local(&TEXT_SCALING);
        let typography = self.theme.typography;
        let title = typography
            .title_medium
            .line_height_under(&scaling)
            .unwrap_or_else(|| scaling.to_dp(typography.title_medium.size));
        let detail = typography
            .label_medium
            .line_height_under(&scaling)
            .unwrap_or_else(|| scaling.to_dp(typography.label_medium.size));
        ROW_MINIMUM.max(ROW_VERTICAL * 2.0 + title + ROW_LINES_GAP + detail)
    }

    fn compose_lazy_content(
        &self,
        ui: &mut Ui,
        overview: Overview,
        min_overview: Dp,
        rows: &[Row<'_>],
        height: Deferred<Dp>,
    ) {
        let content = Modifier::new()
            .height(height)
            .fill_max_width()
            .insets(content_insets())
            .gap(LIST_TOP);
        ui.column(content, |ui| {
            self.compose_overview(ui, overview, Modifier::new().weight(1.0));
            if !rows.is_empty() {
                self.compose_rows(ui, rows, min_overview);
            }
        });
    }

    fn compose_inline_content(
        &self,
        ui: &mut Ui,
        overview: Overview,
        rows: &[Row<'_>],
        room: &NodeRef,
        header: &NodeRef,
    ) {
        if rows.is_empty() {
            let available = (room.height().zip(&header.height()))
                .map(|(room, header)| room - header - CONTENT_TOP);
            let wrapper = Modifier::new().fill_max_width().insets(content_insets());
            ui.column(wrapper, |ui| {
                self.compose_sized_overview(ui, overview, &available);
            });
            return;
        }
        let rows_ref = NodeRef::new();
        let available = (room.height().zip(&header.height()).zip(&rows_ref.height()))
            .map(|((room, header), rows)| room - header - CONTENT_TOP - rows);
        let wrapper = Modifier::new().fill_max_width().insets(content_insets());
        ui.column(wrapper, |ui| {
            self.compose_sized_overview(ui, overview, &available);
        });
        let rows_insets = Insets {
            top: LIST_TOP,
            right: PANEL_HORIZONTAL,
            left: PANEL_HORIZONTAL,
            ..Insets::default()
        };
        self.compose_inline_rows(
            ui,
            rows,
            Modifier::new().node_ref(&rows_ref).insets(rows_insets),
        );
    }
}

fn content_insets() -> Insets {
    Insets {
        top: CONTENT_TOP,
        right: PANEL_HORIZONTAL,
        left: PANEL_HORIZONTAL,
        ..Insets::default()
    }
}
