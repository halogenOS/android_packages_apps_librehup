// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Debug, Display, Formatter};

use librehup_templated_apps::{CatalogError, TemplatedAppId};

use crate::WireError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlatformCall {
    List,
    Bind(TemplatedAppId),
    Unbind(TemplatedAppId),
    Resume(TemplatedAppId),
    Pause(TemplatedAppId),
    StartNewTask(TemplatedAppId),
    StopNavigation(TemplatedAppId),
    Interact(TemplatedAppId),
    ScheduleToastEnd(TemplatedAppId),
    AnswerStart,
    SetVehicle,
    SetDisplay,
    Close,
}

impl Display for PlatformCall {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::List => formatter.write_str("cannot list the templated apps"),
            Self::Bind(app) => write!(formatter, "cannot bind the templated app {app}"),
            Self::Unbind(app) => write!(formatter, "cannot unbind the templated app {app}"),
            Self::Resume(app) => write!(formatter, "cannot resume the templated app {app}"),
            Self::Pause(app) => write!(formatter, "cannot pause the templated app {app}"),
            Self::StartNewTask(app) => {
                write!(
                    formatter,
                    "cannot start a new task of the templated app {app}"
                )
            }
            Self::StopNavigation(app) => {
                write!(
                    formatter,
                    "cannot stop the navigation of the templated app {app}"
                )
            }
            Self::Interact(app) => {
                write!(
                    formatter,
                    "cannot pass an interaction to the templated app {app}"
                )
            }
            Self::ScheduleToastEnd(app) => {
                write!(
                    formatter,
                    "cannot schedule the end of a toast of the templated app {app}"
                )
            }
            Self::AnswerStart => {
                formatter.write_str("cannot answer the request of a templated app to start an app")
            }
            Self::SetVehicle => {
                formatter.write_str("cannot pass the vehicle data to the templated apps")
            }
            Self::SetDisplay => {
                formatter.write_str("cannot pass the display of the vehicle to the templated apps")
            }
            Self::Close => formatter.write_str("cannot close the templated apps"),
        }
    }
}

#[derive(Debug)]
pub enum TemplatedAppHostError<E> {
    Platform {
        call: PlatformCall,
        error: E,
    },
    App {
        app: TemplatedAppId,
        error: E,
    },
    Catalog(CatalogError),
    Unreadable {
        app: Option<TemplatedAppId>,
        error: WireError,
    },
}

impl<E> Display for TemplatedAppHostError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Platform { call, .. } => Display::fmt(call, formatter),
            Self::App { app, .. } => {
                write!(formatter, "a call into the templated app {app} failed")
            }
            Self::Catalog(_) => formatter.write_str("the templated apps refused a change"),
            Self::Unreadable { app: Some(app), .. } => {
                write!(formatter, "what the templated app {app} sent does not read")
            }
            Self::Unreadable { app: None, .. } => {
                formatter.write_str("the listing of the templated apps does not read")
            }
        }
    }
}

impl<E: StdError + 'static> StdError for TemplatedAppHostError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Platform { error, .. } | Self::App { error, .. } => Some(error),
            Self::Catalog(error) => Some(error),
            Self::Unreadable { error, .. } => Some(error),
        }
    }
}
