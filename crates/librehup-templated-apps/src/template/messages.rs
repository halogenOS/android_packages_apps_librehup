// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{Action, ActionStrip, Header, Loadable, Pane, TemplateIcon};

#[derive(Clone, Debug, PartialEq)]
pub struct PaneTemplate {
    pub header: Header,
    pub pane: Loadable<Pane>,
    pub action_strip: Option<ActionStrip>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MessageBody {
    pub icon: Option<TemplateIcon>,
    pub message: String,
    pub debug_message: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MessageTemplate {
    pub header: Header,
    pub body: Loadable<MessageBody>,
    pub actions: Vec<Action>,
    pub action_strip: Option<ActionStrip>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LongMessageTemplate {
    pub header: Header,
    pub message: String,
    pub actions: Vec<Action>,
    pub action_strip: Option<ActionStrip>,
}
