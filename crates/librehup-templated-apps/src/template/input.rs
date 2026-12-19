// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{Action, ActionStrip, Header, ItemList, Loadable, Row};

#[derive(Clone, Debug, PartialEq)]
pub struct SearchTemplate {
    pub header_action: Option<Action>,
    pub initial_text: String,
    pub hint: Option<String>,
    pub results: Loadable<ItemList<Row>>,
    pub action_strip: Option<ActionStrip>,
    pub shows_keyboard_first: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputKind {
    Text,
    Password,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeyboardKind {
    Default,
    Email,
    Phone,
    Number,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignInInput {
    pub hint: Option<String>,
    pub default_value: Option<String>,
    pub error_message: Option<String>,
    pub kind: InputKind,
    pub keyboard: KeyboardKind,
    pub shows_keyboard_first: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SignInMethod {
    Input(SignInInput),
    Pin(String),
    QrCode(String),
    Provider(Action),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignInTemplate {
    pub header: Header,
    pub method: Loadable<SignInMethod>,
    pub instructions: Option<String>,
    pub additional_text: Option<String>,
    pub actions: Vec<Action>,
    pub action_strip: Option<ActionStrip>,
}
