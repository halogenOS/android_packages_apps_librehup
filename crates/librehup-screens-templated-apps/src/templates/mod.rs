// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod calls;
mod input;
mod lists;
mod map;
mod messages;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Modifier, Ui};
use librehup_screens_controls::whole;
use librehup_templated_apps::{Action, ActionStrip, Header, Template};

use crate::draw::{ActionLook, Draw};

impl Draw<'_> {
    pub(crate) fn template(&self, ui: &mut Ui, template: &Template) {
        let kind = template.kind();
        if kind.shows_map() {
            return self.map_template(ui, template);
        }
        let page = whole()
            .padding(self.theme.spacing.page)
            .gap(self.theme.spacing.gap);
        ui.column(page, |ui| self.page(ui, template));
    }

    fn page(&self, ui: &mut Ui, template: &Template) {
        match template {
            Template::List(list) => self.list_template(ui, list),
            Template::Grid(grid) => self.grid_template(ui, grid),
            Template::Pane(pane) => self.pane_template(ui, pane),
            Template::Message(message) => self.message_template(ui, message),
            Template::LongMessage(message) => self.long_message_template(ui, message),
            Template::Search(search) => self.search_template(ui, search),
            Template::SignIn(sign_in) => self.sign_in_template(ui, sign_in),
            Template::Tab(tabs) => self.tab_template(ui, tabs),
            Template::SectionedItem(sections) => self.sectioned_item_template(ui, sections),
            Template::MediaPlayback(media) => self.media_playback_template(ui, media),
            Template::InCall(call) => self.in_call_template(ui, call),
            Template::TelephoneKeypad(keypad) => self.telephone_keypad_template(ui, keypad),
            Template::PlaceListMap(places) => self.place_list_map_template(ui, places),
            Template::Navigation(_)
            | Template::MapWithContent(_)
            | Template::Map(_)
            | Template::PlaceListNavigation(_)
            | Template::RoutePreviewNavigation(_) => self.map_template(ui, template),
        }
    }

    fn page_header(&self, ui: &mut Ui, header: Option<&Header>, strip: Option<&ActionStrip>) {
        match (header, strip) {
            (Some(header), strip) => self.header(ui, header, strip),
            (None, Some(strip)) => self.header(ui, &Header::default(), Some(strip)),
            (None, None) => {}
        }
    }

    fn floating_actions(&self, ui: &mut Ui, actions: &[Action]) {
        if actions.is_empty() {
            return;
        }
        let row = Modifier::new().fill_max_width().align_items(Align::Center);
        ui.row(row, |ui| {
            ui.space(Modifier::new());
            self.actions(ui, actions, ActionLook::Body);
        });
    }
}
