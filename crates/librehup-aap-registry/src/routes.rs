// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use librehup_aap_protocol::ChannelId;

use crate::{CommandKind, Error};

#[derive(Clone, Debug)]
pub struct Routes {
    channels: BTreeMap<CommandKind, Option<ChannelId>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    Unaccepted,
    Unoffered,
    Channel(ChannelId),
}

impl Routes {
    pub(crate) fn new(
        open: impl IntoIterator<Item = (CommandKind, ChannelId)>,
        accepted: impl IntoIterator<Item = CommandKind>,
    ) -> Result<Self, CommandKind> {
        let mut channels = BTreeMap::new();
        let routes = open
            .into_iter()
            .map(|(kind, channel)| (kind, Some(channel)))
            .chain(accepted.into_iter().map(|kind| (kind, None)));
        for (kind, channel) in routes {
            match channels.entry(kind) {
                Entry::Vacant(entry) => {
                    let _route = entry.insert(channel);
                }
                Entry::Occupied(_) => return Err(kind),
            }
        }
        Ok(Self { channels })
    }

    #[must_use]
    pub fn route(&self, kind: CommandKind) -> Route {
        match self.channels.get(&kind) {
            None => Route::Unaccepted,
            Some(None) => Route::Unoffered,
            Some(&Some(channel)) => Route::Channel(channel),
        }
    }

    pub(crate) fn open<E>(
        &mut self,
        kind: CommandKind,
        channel: ChannelId,
    ) -> Result<(), Error<E>> {
        match self.channels.get_mut(&kind) {
            Some(route @ None) => {
                *route = Some(channel);
                Ok(())
            }
            None | Some(Some(_)) => Err(Error::UnexpectedService(kind)),
        }
    }
}
