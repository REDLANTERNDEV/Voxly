//! Where the member is: which Server and channel are open, and the ways back.
//!
//! It answers from memory and never waits for the network, so a switch is immediate. It
//! belongs to one Account at one Installation and goes with the session.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Instant,
};

use voxly_contract::{
    people::{PresenceChoice, PresenceChoiceState, PresenceUser, PublicUser, UserRole},
    rooms::{JoinedServer, RoomKind, RoomSummary},
    voice::VoiceMemberState,
};
use voxly_media::recovery::Link;

use crate::{
    address::Address,
    client::{ClientCommand, ClientEvent},
    health::{Connection, Socket},
    known::{Channels, Known, Voice},
    places::Places,
    roster::{Members, Own, Person, Presence, Roster},
};

/// More than anyone goes back.
const REMEMBERED: usize = 100;

#[derive(Clone, PartialEq, Eq)]
struct Place {
    server: String,
    /// `None` until the Server's channels are here, or when it has none.
    room: Option<String>,
}

/// A Listed voice channel is seen and never entered, so it does not open either. Text can
/// be read there.
fn can_open(room: &RoomSummary) -> bool {
    room.kind == RoomKind::Text || room.can_enter
}

/// What a Server's mark says about voice there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// The member is in one of its voice channels.
    Own,
    /// Somebody else is.
    Occupied,
}

pub struct Workspace {
    account: PublicUser,
    known: Known,
    status: PresenceChoiceState,
    at: Option<Place>,
    back: Vec<Place>,
    forward: Vec<Place>,
    places: Places,
    connection: Connection,
    /// Asked for without success so far: a Server's channels, or the Servers themselves.
    late: HashSet<Option<String>>,
    /// The voice channel the member asked to enter. It opens once they are in.
    entering: Option<String>,
    /// The connection to each member of the call.
    links: HashMap<String, Link>,
    /// The channel of the call that ended last. An owner's move leaves one for another.
    left: Option<String>,
}

/// Before anybody has signed in.
impl Default for Workspace {
    fn default() -> Self {
        let nobody = PublicUser {
            id: String::new(),
            nickname: String::new(),
            role: UserRole::Member,
            banned_at: None,
        };
        Self::new(Places::default(), nobody)
    }
}

impl Workspace {
    pub fn new(places: Places, account: PublicUser) -> Self {
        Self {
            account,
            known: Known::default(),
            status: PresenceChoiceState {
                status: PresenceChoice::Online,
                until: None,
            },
            at: None,
            back: Vec::new(),
            forward: Vec::new(),
            places,
            connection: Connection::default(),
            late: HashSet::new(),
            entering: None,
            links: HashMap::new(),
            left: None,
        }
    }

    /// What there is to know from the client. The rest of its events are not for here.
    pub fn hear(&mut self, event: &ClientEvent) {
        match event {
            ClientEvent::Servers(servers) => {
                self.late.remove(&None);
                self.known.set_servers(servers.clone());
                self.places.keep_servers(|id| self.known.has_server(id));
                self.find_a_place(None);
            }
            ClientEvent::Channels { server, channels } => {
                self.late.remove(&Some(server.clone()));
                let kind = self.room().map(|room| room.kind.clone());
                if !self.known.set_channels(server, channels.clone()) {
                    return;
                }
                let category = |id: &str| channels.categories.iter().any(|it| it.id == id);
                let room = |id: &str| channels.room(id).is_some();
                self.places.keep(server, room, category);
                self.find_a_place(kind);
            }
            ClientEvent::Roster { server, roster } => {
                self.known.set_roster(server, roster.clone());
            }
            ClientEvent::Status(status) => self.status = status.clone(),
            ClientEvent::Members {
                room,
                members,
                started,
            } => {
                let voice = Voice {
                    members: members.clone(),
                    started: *started,
                };
                self.known.set_voice(room, voice);
            }
            ClientEvent::Late(what) => {
                self.late.insert(what.clone());
            }
            ClientEvent::Connection(connection) => self.connection = *connection,
            ClientEvent::Joined { room, .. } => {
                let (asked, left) = (self.entering.take(), self.left.take());
                let open = self.at.as_ref().and_then(|at| at.room.as_ref());
                let follow =
                    asked.as_ref() == Some(room) || left.is_some() && open == left.as_ref();
                self.known.set_joined(Some(room.clone()));
                if follow {
                    self.open_room(room);
                }
            }
            ClientEvent::NotJoined => self.entering = None,
            ClientEvent::PeerLink { user, link } => {
                match link {
                    Some(link) => self.links.insert(user.clone(), *link),
                    None => self.links.remove(user),
                };
            }
            ClientEvent::Left(_) => {
                self.links.clear();
                self.left = self.known.joined().map(str::to_owned);
                self.known.set_joined(None);
            }
            _ => {}
        }
    }

    pub fn connection(&self) -> Connection {
        self.connection
    }

    /// Whether the server takes what the member does now.
    pub fn is_live(&self) -> bool {
        self.connection.socket == Socket::Live
    }

    /// Whether that voice channel can be joined now. Without a connection the server cannot
    /// let anybody in, and a second press would undo the first.
    pub fn can_enter(&self, room: &str) -> bool {
        let is_let_in = self.known.room(room).is_some_and(|room| room.can_enter);
        is_let_in && self.is_live() && self.entering.is_none()
    }

    /// Whether the Servers have arrived, even if there are none.
    pub fn is_loaded(&self) -> bool {
        self.known.servers().is_some()
    }

    /// Whether what is missing on the screen has been asked for in vain.
    pub fn is_late(&self) -> bool {
        match &self.at {
            None => self.late.contains(&None),
            Some(at) => self.channels().is_none() && self.late.contains(&Some(at.server.clone())),
        }
    }

    pub fn servers(&self) -> &[JoinedServer] {
        self.known.servers().unwrap_or_default()
    }

    /// The Server that is open.
    pub fn server(&self) -> Option<&JoinedServer> {
        let at = self.at.as_ref()?;
        self.servers().iter().find(|server| server.id == at.server)
    }

    /// The channels of the Server that is open.
    pub fn channels(&self) -> Option<&Channels> {
        self.known.channels(&self.at.as_ref()?.server)
    }

    /// The channel that is open.
    pub fn room(&self) -> Option<&RoomSummary> {
        self.channels()?.room(self.at.as_ref()?.room.as_ref()?)
    }

    /// A channel of any Server.
    pub fn any_room(&self, id: &str) -> Option<&RoomSummary> {
        self.known.room(id)
    }

    pub fn account(&self) -> &PublicUser {
        &self.account
    }

    /// The Status the member picked, and until when.
    pub fn status(&self) -> &PresenceChoiceState {
        &self.status
    }

    /// What the member's own mark says. With Online picked that is what everybody else sees:
    /// here the member can be away while they use Voxly on another computer.
    pub fn presence(&self) -> Presence {
        let mut rosters = self
            .servers()
            .iter()
            .filter_map(|server| self.known.roster(&server.id));
        Presence::own(
            &self.status,
            rosters.any(|roster| roster.is_idle(&self.account.id)),
        )
    }

    /// The member as that Server knows them.
    fn own<'a>(&'a self, server: &'a JoinedServer) -> Own<'a> {
        let entry = self.known.roster(&server.id);
        let entry = entry.and_then(|roster| roster.entry(&self.account.id));
        let user = entry.map(Cow::Borrowed).unwrap_or_else(|| {
            let nickname = server.nickname.as_ref().unwrap_or(&self.account.nickname);
            Cow::Owned(PresenceUser {
                mention_code: server.mention_code.clone(),
                user_id: self.account.id.clone(),
                nickname: nickname.clone(),
                role: server.role.clone(),
                role_ids: None,
                status: None,
                is_bot: None,
            })
        });
        Own {
            user,
            presence: self.presence(),
        }
    }

    /// Whom to list beside the channel that is open. `None` until anything is known.
    pub fn members(&self, search: &str) -> Option<Members<'_>> {
        let server = self.server()?;
        let roster = self.known.roster(&server.id)?;
        Some(roster.members(self.own(server), self.room(), search))
    }

    /// Somebody in the Server that is open. `None` once they are no longer in it.
    pub fn person(&self, id: &str) -> Option<Person<'_>> {
        let server = self.server()?;
        self.known.roster(&server.id)?.person(id, self.own(server))
    }

    /// Whether that Account was deleted while this Server was known.
    pub fn is_deleted(&self, id: &str) -> bool {
        self.roster().is_some_and(|roster| roster.is_deleted(id))
    }

    /// Whether somebody is known to be no longer in the Server that is open.
    pub fn has_left(&self, id: &str) -> bool {
        let is_loaded = self.roster().is_some_and(Roster::is_loaded);
        is_loaded && self.person(id).is_none()
    }

    pub fn roster(&self) -> Option<&Roster> {
        self.known.roster(&self.server()?.id)
    }

    pub fn people(&self, room: &str) -> &[VoiceMemberState] {
        self.known.people(room)
    }

    pub fn call_start(&self, room: &str) -> Option<Instant> {
        self.known.voice(room)?.started
    }

    /// The channel of the member's own call.
    pub fn joined(&self) -> Option<&str> {
        self.known.joined()
    }

    /// The server has been asked to let them in, and has not answered.
    pub fn is_entering(&self) -> bool {
        self.entering.is_some()
    }

    /// How the call is as a whole. One connection that is being restored is worth saying,
    /// and one that is still being made is not while others work.
    pub fn call_link(&self) -> Link {
        let has = |link| self.links.values().any(|it| *it == link);
        if has(Link::Reconnecting) {
            Link::Reconnecting
        } else if has(Link::Connecting) && !has(Link::Connected) {
            Link::Connecting
        } else {
            Link::Connected
        }
    }

    pub fn activity(&self, server: &str) -> Option<Activity> {
        let rooms = &self.known.channels(server)?.rooms;
        if rooms.iter().any(|room| self.joined() == Some(&room.id)) {
            return Some(Activity::Own);
        }
        // A Bot alone is not somebody in voice.
        let mut people = rooms.iter().flat_map(|room| self.people(&room.id));
        let somebody = people.any(|member| member.user.is_bot != Some(true));
        somebody.then_some(Activity::Occupied)
    }

    /// Opens the channel last read there. The answer asks for a list that may be old.
    pub fn open_server(&mut self, server: &str) -> Option<ClientCommand> {
        let open = self.at.as_ref().is_some_and(|at| at.server == server);
        if open || !self.known.has_server(server) {
            return None;
        }
        let room = self.landing(server);
        self.go_to(Place {
            server: server.into(),
            room,
        });
        Some(ClientCommand::Refresh(server.into()))
    }

    /// Shows a channel of any Server. A voice channel is only looked at.
    pub fn open_room(&mut self, room: &str) {
        if let Some(room) = self.known.room(room).filter(|room| can_open(room)) {
            let place = Place {
                server: room.server_id.clone(),
                room: Some(room.id.clone()),
            };
            self.go_to(place);
        }
    }

    /// What a press on a voice channel does: opens the member's own, and joins another. It
    /// opens once they are in.
    pub fn enter(&mut self, room: &str) -> Option<ClientCommand> {
        if self.joined() == Some(room) {
            self.open_room(room);
            return None;
        }
        if !self.can_enter(room) {
            return None;
        }
        self.entering = Some(room.into());
        Some(ClientCommand::Join(room.into()))
    }

    /// Says whether there was a way.
    pub fn go_back(&mut self) -> bool {
        self.turn(true)
    }

    pub fn go_forward(&mut self) -> bool {
        self.turn(false)
    }

    pub fn is_folded(&self, category: &str) -> bool {
        let at = self.at.as_ref();
        at.is_some_and(|at| self.places.is_folded(&at.server, category))
    }

    pub fn fold(&mut self, category: &str, folded: bool) {
        if let Some(at) = &self.at {
            self.places.fold(&at.server, category, folded);
        }
    }

    pub fn saves_places(&self) -> bool {
        self.places.has_file()
    }

    pub fn save_places_in(&mut self, path: PathBuf, address: &Address, account: &str) {
        self.places.save_in(path, address, account);
    }

    pub fn stop_saving_places(&mut self) {
        self.places.stop_saving();
    }

    /// Returns once what is remembered is on the disk.
    pub fn settle(&self) {
        self.places.settle();
    }

    /// The text channel last read there, or else the first, or else any that opens.
    fn landing(&self, server: &str) -> Option<String> {
        let rooms = &self.known.channels(server)?.rooms;
        let text = |room: &&RoomSummary| room.kind == RoomKind::Text;
        let last = self.places.last(server);
        let last = rooms
            .iter()
            .filter(text)
            .find(|room| Some(&*room.id) == last);
        let room = last
            .or(rooms.iter().find(text))
            .or(rooms.iter().find(|room| can_open(room)))?;
        Some(room.id.clone())
    }

    fn go_to(&mut self, place: Place) {
        if self.at.as_ref() == Some(&place) {
            return;
        }
        let before = self.at.replace(place);
        self.back.extend(before.filter(|at| at.room.is_some()));
        if self.back.len() > REMEMBERED {
            self.back.remove(0);
        }
        self.forward.clear();
        self.remember();
    }

    fn turn(&mut self, back: bool) -> bool {
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        let Some(place) = from.pop() else {
            return false;
        };
        to.extend(self.at.replace(place).filter(|at| at.room.is_some()));
        self.remember();
        true
    }

    fn remember(&mut self) {
        if let Some(room) = self.room()
            && room.kind == RoomKind::Text
        {
            let (server, room) = (room.server_id.clone(), room.id.clone());
            self.places.set_last(&server, &room);
        }
    }

    /// After a change of the lists: moves the member off what is gone, and closes the ways
    /// back to it. `kind` is that of the channel that was open.
    fn find_a_place(&mut self, kind: Option<RoomKind>) {
        let known = &self.known;
        let there = |place: &Place| match (known.channels(&place.server), &place.room) {
            (Some(channels), Some(room)) => channels.room(room).is_some_and(can_open),
            (_, None) => false,
            (None, Some(_)) => known.has_server(&place.server),
        };
        for way in [&mut self.back, &mut self.forward] {
            way.retain(there);
        }
        if self.at.as_ref().is_none_or(|at| !there(at)) {
            let open = self.at.take().map(|at| at.server);
            let server = open.filter(|id| known.has_server(id));
            let server = server.or_else(|| Some(self.servers().first()?.id.clone()));
            self.at = server.map(|server| {
                let alike = self.known.channels(&server).and_then(|channels| {
                    let alike =
                        |room: &&RoomSummary| Some(&room.kind) == kind.as_ref() && can_open(room);
                    Some(channels.rooms.iter().find(alike)?.id.clone())
                });
                let room = alike.or_else(|| self.landing(&server));
                Place { server, room }
            });
            self.remember();
        }
        // With one gone, its neighbours can be the same place twice.
        self.back.dedup();
        self.forward.dedup();
        for way in [&mut self.back, &mut self.forward] {
            way.pop_if(|last| Some(&*last) == self.at.as_ref());
        }
    }
}
