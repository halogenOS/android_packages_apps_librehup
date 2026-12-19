// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet};

use librehup_media_core::{MediaAction, PackageName, TransportAction};

use crate::{Candidate, Route, SessionKey};

pub trait PausedByVehicleStore {
    type Error;

    /// # Errors
    /// Returns the failure to read the saved sessions.
    fn read(&mut self) -> Result<BTreeSet<SessionKey>, Self::Error>;

    /// # Errors
    /// Returns the failure to save `paused`.
    fn save(&mut self, paused: &BTreeSet<SessionKey>) -> Result<(), Self::Error>;
}

pub struct VehicleMedia<S> {
    paused: BTreeSet<SessionKey>,
    store: Option<S>,
    followed: BTreeMap<SessionKey, Followed>,
    turn: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Followed {
    playing: bool,
    recency: Recency,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Recency {
    active_in_turn: u64,
    started_in_turn: u64,
}

impl Ord for Recency {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.active_in_turn.cmp(&other.active_in_turn))
            .then_with(|| self.started_in_turn.cmp(&other.started_in_turn))
    }
}

impl PartialOrd for Recency {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug)]
pub struct Entries<'c, 'a, A> {
    candidates: &'c [Candidate<'a, A>],
    shown_first: Vec<&'c Candidate<'a, A>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Control<A> {
    pub route: Route<A>,
    pub action: MediaAction,
}

#[derive(Debug)]
pub struct Commanded<A, E> {
    pub controls: Vec<Control<A>>,
    pub saved: Result<(), E>,
}

impl<S: PausedByVehicleStore> VehicleMedia<S> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            paused: BTreeSet::new(),
            store: None,
            followed: BTreeMap::new(),
            turn: 0,
        }
    }

    /// # Errors
    /// Returns the failure to read or save the sessions paused by the vehicle. Later changes are
    /// saved to `store` all the same.
    pub fn open(&mut self, store: S) -> Result<(), S::Error> {
        let store = self.store.insert(store);
        if self.paused.is_empty() {
            store.read().map(|saved| self.paused = saved)
        } else {
            store.save(&self.paused)
        }
    }

    #[must_use]
    pub const fn paused(&self) -> &BTreeSet<SessionKey> {
        &self.paused
    }

    /// # Errors
    /// Returns the failure to save the paused sessions, which hold all the same.
    pub fn follow<A>(&mut self, candidates: &[Candidate<'_, A>]) -> Result<(), S::Error> {
        self.turn = self.turn.saturating_add(1);
        let mut now: BTreeMap<&SessionKey, bool> = BTreeMap::new();
        for candidate in candidates {
            *now.entry(candidate.key()).or_default() |= candidate.is_playing();
        }
        let before = self.paused.len();
        self.paused
            .retain(|key| match (self.followed.get(key), now.get(key)) {
                (Some(_), None) => false,
                (earlier, Some(&playing)) => {
                    !playing || earlier.is_some_and(|earlier| earlier.playing)
                }
                (None, None) => true,
            });
        let turn = self.turn;
        self.followed = (now.into_iter())
            .map(|(key, playing)| {
                let recency = match self.followed.get(key) {
                    None => Recency {
                        active_in_turn: turn,
                        started_in_turn: turn,
                    },
                    Some(earlier) => Recency {
                        active_in_turn: if playing {
                            turn
                        } else {
                            earlier.recency.active_in_turn
                        },
                        started_in_turn: if playing && !earlier.playing {
                            turn
                        } else {
                            earlier.recency.started_in_turn
                        },
                    },
                };
                let followed = Followed { playing, recency };
                (key.clone(), followed)
            })
            .collect();
        if self.paused.len() == before {
            Ok(())
        } else {
            self.save()
        }
    }

    pub fn stop_following(&mut self) {
        self.followed.clear();
    }

    #[must_use]
    pub fn entries<'c, 'a, A>(&self, candidates: &'c [Candidate<'a, A>]) -> Entries<'c, 'a, A> {
        let mut by_package: BTreeMap<&PackageName, &'c Candidate<'a, A>> = BTreeMap::new();
        for candidate in candidates {
            let package = &candidate.key().package;
            match by_package.get(package) {
                Some(chosen) if self.order(chosen) <= self.order(candidate) => {}
                _ => {
                    let _outranked_candidate_is_left_out = by_package.insert(package, candidate);
                }
            }
        }
        let mut shown_first: Vec<&'c Candidate<'a, A>> = by_package.into_values().collect();
        shown_first.sort_by_key(|entry| self.shown_order(entry));
        Entries {
            candidates,
            shown_first,
        }
    }

    pub fn command<A: Copy>(
        &mut self,
        wanted: MediaAction,
        entries: &Entries<'_, '_, A>,
    ) -> Commanded<A, S::Error> {
        match wanted {
            MediaAction::Pause => self.pause(entries),
            MediaAction::PlayPause if entries.candidates.iter().any(Candidate::is_playing) => {
                self.pause(entries)
            }
            MediaAction::Play | MediaAction::PlayPause => self.play(entries),
            MediaAction::SkipToNext
            | MediaAction::SkipToPrevious
            | MediaAction::FastForward
            | MediaAction::Rewind => Commanded {
                controls: entries
                    .shown()
                    .and_then(|shown| control(shown, wanted))
                    .into_iter()
                    .collect(),
                saved: Ok(()),
            },
        }
    }

    fn pause<A: Copy>(&mut self, entries: &Entries<'_, '_, A>) -> Commanded<A, S::Error> {
        let mut controls = Vec::new();
        let mut added = false;
        for candidate in (entries.candidates.iter()).filter(|candidate| candidate.is_playing()) {
            if let Some(control) = control(candidate, MediaAction::Pause) {
                controls.push(control);
                added |= self.paused.insert(candidate.key().clone());
            }
        }
        let saved = if added { self.save() } else { Ok(()) };
        Commanded { controls, saved }
    }

    fn play<A: Copy>(&mut self, entries: &Entries<'_, '_, A>) -> Commanded<A, S::Error> {
        if self.paused.is_empty() {
            return Commanded {
                controls: (entries.shown())
                    .and_then(|shown| control(shown, MediaAction::Play))
                    .into_iter()
                    .collect(),
                saved: Ok(()),
            };
        }
        let resumed: Vec<(&SessionKey, Control<A>)> = (entries.candidates.iter())
            .filter(|candidate| self.paused.contains(candidate.key()))
            .filter_map(|candidate| Some((candidate.key(), control(candidate, MediaAction::Play)?)))
            .collect();
        if resumed.is_empty() {
            let Some(shown) = entries.shown() else {
                return Commanded {
                    controls: Vec::new(),
                    saved: Ok(()),
                };
            };
            let any_paused_present = self.paused.iter().any(|key| {
                entries
                    .candidates
                    .iter()
                    .any(|candidate| candidate.key() == key)
            });
            if any_paused_present {
                return Commanded {
                    controls: Vec::new(),
                    saved: Ok(()),
                };
            }
            self.paused.clear();
            let saved = self.save();
            return Commanded {
                controls: control(shown, MediaAction::Play).into_iter().collect(),
                saved,
            };
        }
        for (key, _) in &resumed {
            let _resumed_session_was_paused_by_the_vehicle = self.paused.remove(*key);
        }
        Commanded {
            controls: resumed.into_iter().map(|(_, control)| control).collect(),
            saved: self.save(),
        }
    }

    fn save(&mut self) -> Result<(), S::Error> {
        self.store
            .as_mut()
            .map_or(Ok(()), |store| store.save(&self.paused))
    }

    fn recency(&self, key: &SessionKey) -> Recency {
        self.followed
            .get(key)
            .map_or(Recency::default(), |followed| followed.recency)
    }

    fn order<'k, A>(
        &self,
        candidate: &'k Candidate<'_, A>,
    ) -> (Reverse<u8>, Reverse<bool>, Reverse<Recency>, &'k SessionKey) {
        let (playing, recency, key) = self.shown_order(candidate);
        (Reverse(candidate.precedence()), playing, recency, key)
    }

    fn shown_order<'k, A>(
        &self,
        candidate: &'k Candidate<'_, A>,
    ) -> (Reverse<bool>, Reverse<Recency>, &'k SessionKey) {
        (
            Reverse(candidate.is_playing()),
            Reverse(self.recency(candidate.key())),
            candidate.key(),
        )
    }
}

impl<S: PausedByVehicleStore> Default for VehicleMedia<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'c, 'a, A> Entries<'c, 'a, A> {
    #[must_use]
    pub fn shown(&self) -> Option<&'c Candidate<'a, A>> {
        self.shown_first.first().copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = &'c Candidate<'a, A>> + '_ {
        self.shown_first.iter().copied()
    }

    #[must_use]
    pub fn command_shown(&self, action: TransportAction) -> Option<Control<A>>
    where
        A: Copy,
    {
        control(self.shown()?, MediaAction::from(action))
    }
}

fn control<A: Copy>(entry: &Candidate<'_, A>, wanted: MediaAction) -> Option<Control<A>> {
    let route = entry.route();
    let offered = entry.playing().action(wanted)?;
    let action = match (route, offered, wanted) {
        (Route::Session(_), MediaAction::PlayPause, MediaAction::Play | MediaAction::Pause) => {
            wanted
        }
        _ => offered,
    };
    Some(Control { route, action })
}
