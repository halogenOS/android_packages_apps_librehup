// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Trip {
    pub(crate) ended_on_vehicle: bool,
    pub(crate) needs_person: bool,
    pub(crate) stopped_by_user: bool,
}

impl Trip {
    #[must_use]
    pub const fn ended_on_vehicle(self) -> bool {
        self.ended_on_vehicle
    }

    #[must_use]
    pub const fn needs_person(self) -> bool {
        self.needs_person
    }

    #[must_use]
    pub const fn stopped_by_user(self) -> bool {
        self.stopped_by_user
    }

    #[must_use]
    pub const fn dials_paused(self) -> bool {
        self.ended_on_vehicle || self.needs_person || self.stopped_by_user
    }

    pub(crate) const fn clear_user_stop(self) -> Self {
        Self {
            stopped_by_user: false,
            ..self
        }
    }

    pub(crate) fn after(self, event: TripEvent) -> Self {
        match event {
            TripEvent::LinkDown | TripEvent::PersonActed(PersonAct::ConnectTap) => Self::default(),
            TripEvent::PersonActed(PersonAct::AppOpened | PersonAct::UsbAttached) => {
                self.clear_user_stop()
            }
            TripEvent::EndedOnVehicle => Self {
                ended_on_vehicle: true,
                ..self
            },
            TripEvent::NeedsPerson => Self {
                needs_person: true,
                ..self
            },
            TripEvent::StoppedByUser => Self {
                stopped_by_user: true,
                ..self
            },
            TripEvent::LinkUp | TripEvent::LinkCarried => self,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PersonAct {
    ConnectTap,
    AppOpened,
    UsbAttached,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TripEvent {
    LinkUp,
    LinkCarried,
    LinkDown,
    EndedOnVehicle,
    NeedsPerson,
    StoppedByUser,
    PersonActed(PersonAct),
}
