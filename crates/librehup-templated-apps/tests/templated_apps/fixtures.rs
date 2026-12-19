// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_templated_apps::{
    Header, ItemList, ListContent, ListTemplate, Loadable, MapControls, MessageBody,
    MessageTemplate, NavigationTemplate, PaneTemplate, Row, RowId, SessionState, Template,
    TemplatedApp, TemplatedAppApiLevel, TemplatedAppId, TemplatedAppKind,
};

pub fn hosted(package: &str, label: &str, kinds: Vec<TemplatedAppKind>) -> TemplatedApp {
    TemplatedApp {
        session: SessionState::Hosted {
            api_level: TemplatedAppApiLevel::new(7),
        },
        ..TemplatedApp::binding(id(package), label, kinds)
    }
}

pub fn id(package: &str) -> TemplatedAppId {
    TemplatedAppId::new(package, format!("{package}.CarService"))
}

pub fn rows(titles: &[&str]) -> Vec<Row> {
    (0_u64..)
        .zip(titles)
        .map(|(id, title)| Row::titled(RowId::new(id), *title))
        .collect()
}

pub fn list(title: &str, titles: &[&str]) -> Template {
    Template::List(ListTemplate {
        header: Header::titled(title),
        content: Loadable::Loaded(ListContent::Single(ItemList::of(rows(titles)))),
        action_strip: None,
        floating_actions: Vec::new(),
    })
}

pub fn message(title: &str, text: &str) -> Template {
    Template::Message(MessageTemplate {
        header: Header::titled(title),
        body: Loadable::Loaded(MessageBody {
            icon: None,
            message: text.to_owned(),
            debug_message: None,
        }),
        actions: Vec::new(),
        action_strip: None,
    })
}

pub fn pane(title: &str) -> Template {
    Template::Pane(PaneTemplate {
        header: Header::titled(title),
        pane: Loadable::Loading,
        action_strip: None,
    })
}

pub fn navigation() -> Template {
    Template::Navigation(NavigationTemplate {
        info: None,
        destination_estimate: None,
        action_strip: None,
        map: MapControls::default(),
        background: None,
    })
}
