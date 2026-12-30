//! What the server has said about the member's Servers, their channels, and who is in the
//! voice ones. What the member may no longer see leaves here at once.
//!
//! The client's task has one of these, and the window another that hears the same.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use voxly_contract::{
    requests::RoomsResponse,
    rooms::{CategorySummary, JoinedServer, RoomKind, RoomSummary},
    voice::VoiceMemberState,
};

use crate::roster::Roster;

/// How far a new Call length may be from the one counted here before it is believed. Each
/// arrives a little late, and by a different amount.
const TOLERANCE: Duration = Duration::from_millis(1500);

/// One Server's channels, in the order the server gave them.
#[derive(Clone, Default, PartialEq)]
pub struct Channels {
    pub rooms: Vec<RoomSummary>,
    pub categories: Vec<CategorySummary>,
    uncategorized_position: i64,
}

/// Channels under one heading. Those in no category have none.
pub struct Group<'a> {
    pub category: Option<&'a CategorySummary>,
    pub rooms: Vec<&'a RoomSummary>,
}

impl Channels {
    /// Only what belongs to this Server, whatever the answer holds.
    pub(crate) fn of(server: &str, answer: RoomsResponse) -> Self {
        let RoomsResponse {
            mut rooms,
            mut categories,
            uncategorized_position,
        } = answer;
        rooms.retain(|room| room.server_id == server);
        categories.retain(|category| category.server_id == server);
        Self {
            rooms,
            categories,
            uncategorized_position,
        }
    }

    pub fn room(&self, id: &str) -> Option<&RoomSummary> {
        self.rooms.iter().find(|room| room.id == id)
    }

    /// As the rail shows them: categories by their place, and those without one with text
    /// before voice.
    pub fn groups(&self) -> Vec<Group<'_>> {
        let inside = |id: Option<&str>| {
            let mut rooms: Vec<_> = self.rooms.iter().collect();
            // A newer server may have kinds this app cannot show.
            rooms.retain(|room| matches!(room.kind, RoomKind::Text | RoomKind::Voice));
            rooms.retain(|room| room.category_id.as_deref() == id);
            rooms.sort_by_key(|room| (id.is_none() && room.kind == RoomKind::Voice, room.position));
            rooms
        };
        let loose = Group {
            category: None,
            rooms: inside(None),
        };
        let mut groups = vec![(self.uncategorized_position, loose)];
        groups.extend(self.categories.iter().map(|category| {
            let group = Group {
                category: Some(category),
                rooms: inside(Some(&category.id)),
            };
            (category.position, group)
        }));
        groups.sort_by_key(|(position, _)| *position);
        groups.into_iter().map(|(_, group)| group).collect()
    }
}

/// Who is in a voice channel.
#[derive(Clone, Default)]
pub struct Voice {
    pub members: Vec<VoiceMemberState>,
    /// When the Call began, by this computer's clock.
    pub started: Option<Instant>,
}

impl Voice {
    /// `length` is how long the Call had run as the news of it arrived.
    pub(crate) fn started(&self, length: Option<Duration>, now: Instant) -> Option<Instant> {
        let start = now.checked_sub(length?)?;
        let near =
            |known: &Instant| known.max(&start).duration_since(*known.min(&start)) <= TOLERANCE;
        Some(self.started.filter(near).unwrap_or(start))
    }
}

#[derive(Default)]
pub struct Known {
    servers: Option<Vec<JoinedServer>>,
    channels: HashMap<String, Channels>,
    rosters: HashMap<String, Roster>,
    voice: HashMap<String, Voice>,
    /// The channel of the member's own call. They can be moved into one before any list
    /// has it.
    joined: Option<String>,
}

impl Known {
    /// `None` until they have arrived.
    pub fn servers(&self) -> Option<&[JoinedServer]> {
        self.servers.as_deref()
    }

    pub fn has_server(&self, id: &str) -> bool {
        self.servers().into_iter().flatten().any(|it| it.id == id)
    }

    pub fn channels(&self, server: &str) -> Option<&Channels> {
        self.channels.get(server)
    }

    pub fn room(&self, id: &str) -> Option<&RoomSummary> {
        self.channels
            .values()
            .find_map(|channels| channels.room(id))
    }

    pub fn voice(&self, room: &str) -> Option<&Voice> {
        self.voice.get(room)
    }

    pub fn people(&self, room: &str) -> &[VoiceMemberState] {
        self.voice.get(room).map_or(&[], |voice| &voice.members)
    }

    pub fn joined(&self) -> Option<&str> {
        self.joined.as_deref()
    }

    /// Who is in that Server.
    pub fn roster(&self, server: &str) -> Option<&Roster> {
        self.rosters.get(server)
    }

    pub(crate) fn set_servers(&mut self, servers: Vec<JoinedServer>) {
        self.servers = Some(servers);
        self.forget();
    }

    /// Says whether the member is in that Server at all.
    pub(crate) fn set_channels(&mut self, server: &str, channels: Channels) -> bool {
        let known = self.has_server(server);
        if known {
            self.channels.insert(server.into(), channels);
            self.forget();
        }
        known
    }

    /// Says whether the member is in that Server at all.
    pub(crate) fn set_roster(&mut self, server: &str, roster: Roster) -> bool {
        self.rosters.insert(server.into(), roster);
        self.forget();
        self.rosters.contains_key(server)
    }

    /// Says whether the member can see that channel at all.
    pub(crate) fn set_voice(&mut self, room: &str, voice: Voice) -> bool {
        self.voice.insert(room.into(), voice);
        self.forget();
        self.voice.contains_key(room)
    }

    pub(crate) fn set_joined(&mut self, room: Option<String>) {
        self.joined = room;
        self.forget();
    }

    /// Drops what belongs to a Server or channel that is not in the lists.
    fn forget(&mut self) {
        let servers = self.servers.as_deref().unwrap_or_default();
        let is_in = |id: &String| servers.iter().any(|server| server.id == *id);
        self.channels.retain(|id, _| is_in(id));
        self.rosters.retain(|id, _| is_in(id));
        let (channels, joined) = (&self.channels, &self.joined);
        self.voice.retain(|id, voice| {
            let room = channels.values().find_map(|channels| channels.room(id));
            // How long a Call has run is only for those who may enter.
            voice.started = voice.started.filter(|_| room.is_none_or(|it| it.can_enter));
            room.is_some() || joined.as_ref() == Some(id)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_length_that_is_nearly_right_does_not_move_the_clock() {
        let now = Instant::now() + Duration::from_secs(1000);
        let after = |seconds: f32| Some(Duration::from_secs_f32(seconds));
        let mut voice = Voice::default();
        voice.started = voice.started(after(60.), now);
        assert_eq!(voice.started, Some(now - Duration::from_secs(60)));
        assert_eq!(voice.started(after(61.2), now), voice.started);
        assert_eq!(voice.started(after(58.8), now), voice.started);
        let other = voice.started(after(10.), now);
        assert_eq!(other, Some(now - Duration::from_secs(10)));
        assert_eq!(voice.started(None, now), None);
    }
}
