//! Fetching the member's Servers and channels, beside whatever else the client does.
//!
//! Every answer carries the number of its question. Only the newest question about a list
//! may change it, and only while the member is still in that Server.

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use anyhow::Result;
use tokio::{sync::mpsc, task::JoinSet};
use voxly_contract::{
    events::{PresenceServerStatus, ServerEvent, UserIdInServer, UserInServer},
    people::{PresenceUser, RoleSummary},
    requests::{GetServerDirectory, GetServerRoles, GetServerRooms, GetServers},
    rooms::{JoinedServer, RoomKind},
    voice::VoiceSnapshot,
};

use crate::{
    client::ClientEvent,
    known::{Channels, Known, Voice},
    realtime::Realtime,
    roster::Roster,
    session::{self, Session},
};

/// Before asking again for a list that did not arrive.
const RETRY: Duration = Duration::from_secs(2);
/// A list this young is not asked for again when its Server is opened.
const FRESH: Duration = Duration::from_secs(10);

/// Which list a question is about.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Which {
    Servers,
    /// Of one Server, as are the rest.
    Channels(String),
    Directory(String),
    Roles(String),
}

impl Which {
    fn server(&self) -> Option<&str> {
        match self {
            Self::Servers => None,
            Self::Channels(server) | Self::Directory(server) | Self::Roles(server) => Some(server),
        }
    }

    /// All there is to ask about a Server.
    fn about(server: &str) -> [Self; 3] {
        [Self::Channels, Self::Directory, Self::Roles].map(|list| list(server.into()))
    }
}

enum List {
    Servers(Vec<JoinedServer>),
    Channels(Channels),
    Directory(Vec<PresenceUser>),
    Roles(Vec<RoleSummary>),
}

pub(crate) struct Fetched {
    which: Which,
    question: u64,
    answer: Result<List>,
}

pub(crate) struct Lists {
    pub known: Known,
    session: Session,
    realtime: Realtime,
    events: mpsc::UnboundedSender<ClientEvent>,
    fetching: JoinSet<Fetched>,
    questions: u64,
    /// The newest question about each list that is still open.
    open: HashMap<Which, u64>,
    again: HashMap<Which, Instant>,
    arrived: HashMap<Which, Instant>,
    /// Voice channels asked about since the last connect, and whether they could be
    /// entered then. The answer for one that cannot says less.
    asked: HashSet<(String, bool)>,
    /// From a connect until every list has arrived.
    listing: bool,
    /// The people of Servers that are not in the list yet. Presence arrives as soon as the
    /// socket is open, and once only.
    early: HashMap<String, Roster>,
}

impl Lists {
    pub fn new(
        session: Session,
        realtime: Realtime,
        events: mpsc::UnboundedSender<ClientEvent>,
    ) -> Self {
        Self {
            known: Known::default(),
            session,
            realtime,
            events,
            fetching: JoinSet::new(),
            questions: 0,
            open: HashMap::new(),
            again: HashMap::new(),
            arrived: HashMap::new(),
            asked: HashSet::new(),
            listing: false,
            early: HashMap::new(),
        }
    }

    /// Asks for everything, since nobody was told what changed without a connection.
    pub fn fetch_all(&mut self) {
        self.drop_questions();
        self.listing = true;
        self.fetch(Which::Servers);
    }

    /// While there is no connection. What was asked before says nothing afterwards.
    pub fn stop(&mut self) {
        self.drop_questions();
        self.early.clear();
    }

    fn drop_questions(&mut self) {
        self.open.clear();
        self.again.clear();
        self.arrived.clear();
        self.asked.clear();
        self.listing = false;
    }

    /// The member opened that Server.
    pub fn refresh(&mut self, server: String) {
        let old = |at: &Instant| at.elapsed() >= FRESH;
        if !self.known.has_server(&server) {
            return;
        }
        // The rest of a Server is told as it changes.
        let which = Which::Channels(server);
        if !self.open.contains_key(&which) && self.arrived.get(&which).is_none_or(old) {
            self.fetch(which);
        }
    }

    /// The next answer. Pends for ever while nothing is asked.
    pub async fn next(&mut self) -> Fetched {
        loop {
            match self.fetching.join_next().await {
                Some(Ok(fetched)) => return fetched,
                Some(Err(_)) => {}
                None => std::future::pending().await,
            }
        }
    }

    pub fn wake(&self) -> Option<Instant> {
        self.again.values().min().copied()
    }

    pub fn woke(&mut self) {
        let now = Instant::now();
        let due = self.again.iter().filter(|(_, at)| **at <= now);
        let due: Vec<Which> = due.map(|(which, _)| which.clone()).collect();
        for which in due {
            self.fetch(which);
        }
    }

    fn fetch(&mut self, which: Which) {
        self.questions += 1;
        let (question, session) = (self.questions, self.session.clone());
        self.again.remove(&which);
        self.open.insert(which.clone(), question);
        self.fetching.spawn(async move {
            let answer = match &which {
                Which::Servers => session
                    .ask::<GetServers>(&())
                    .await
                    .map(|answer| List::Servers(answer.servers)),
                Which::Channels(server) => session
                    .ask_about::<GetServerRooms>(server, &())
                    .await
                    .map(|answer| List::Channels(Channels::of(server, answer))),
                Which::Directory(server) => session
                    .ask_about::<GetServerDirectory>(server, &())
                    .await
                    .map(|answer| List::Directory(answer.members)),
                Which::Roles(server) => session
                    .ask_about::<GetServerRoles>(server, &())
                    .await
                    .map(|answer| List::Roles(answer.roles)),
            };
            Fetched {
                which,
                question,
                answer,
            }
        });
    }

    /// An error is about the session, not about the list.
    pub fn take(&mut self, fetched: Fetched) -> Result<()> {
        let Fetched {
            which,
            question,
            answer,
        } = fetched;
        if self.open.get(&which) != Some(&question) {
            return Ok(());
        }
        self.open.remove(&which);
        let server = which.server().unwrap_or_default().to_owned();
        if answer.is_ok() {
            self.arrived.insert(which.clone(), Instant::now());
        }
        match answer {
            Ok(List::Servers(servers)) => {
                self.set_servers(servers);
                for (server, roster) in std::mem::take(&mut self.early) {
                    self.set_roster(server, roster);
                }
            }
            Ok(List::Channels(channels)) => self.set_channels(server, channels),
            Ok(List::Directory(members)) => {
                self.change_roster(&server, |roster| roster.set_directory(members));
            }
            Ok(List::Roles(roles)) => {
                self.change_roster(&server, |roster| roster.set_roles(roles));
            }
            Err(error) => {
                let text = self.session.without_address(&format!("{error:#}"));
                log::info!("a list did not arrive: {text}");
                self.again.insert(which.clone(), Instant::now() + RETRY);
                if which != Which::Servers && session::is_forbidden(&error) {
                    // The member is out of that Server, or it is gone.
                    self.fetch(Which::Servers);
                }
                match which {
                    Which::Servers => self.tell(ClientEvent::Late(None)),
                    Which::Channels(server) => self.tell(ClientEvent::Late(Some(server))),
                    // The channels can be used without them.
                    Which::Directory(_) | Which::Roles(_) => {}
                }
                if session::refused(&error).is_some() {
                    return Err(error);
                }
            }
        }
        if self.listing && self.open.is_empty() && self.again.is_empty() {
            self.listing = false;
            self.tell(ClientEvent::Listed);
        }
        Ok(())
    }

    fn set_servers(&mut self, servers: Vec<JoinedServer>) {
        self.known.set_servers(servers.clone());
        let is_in = |which: &Which| {
            let server = which.server();
            server.is_none_or(|id| servers.iter().any(|server| server.id == id))
        };
        self.open.retain(|which, _| is_in(which));
        self.again.retain(|which, _| is_in(which));
        self.arrived.retain(|which, _| is_in(which));
        self.tell(ClientEvent::Servers(servers.clone()));
        for which in servers.iter().flat_map(|server| Which::about(&server.id)) {
            let is_new = [&self.arrived, &self.again]
                .iter()
                .all(|known| !known.contains_key(&which));
            if is_new && !self.open.contains_key(&which) {
                self.fetch(which);
            }
        }
    }

    fn set_roster(&mut self, server: String, roster: Roster) {
        if self.known.set_roster(&server, roster.clone()) {
            self.tell(ClientEvent::Roster { server, roster });
        }
    }

    /// Presence can come before the Server itself is known, and waits for it then.
    fn change_roster(&mut self, server: &str, change: impl FnOnce(&mut Roster)) {
        if !self.known.has_server(server) {
            return change(self.early.entry(server.into()).or_default());
        }
        let before = self.known.roster(server);
        let mut roster = before.cloned().unwrap_or_default();
        change(&mut roster);
        if before != Some(&roster) {
            self.set_roster(server.into(), roster);
        }
    }

    fn set_channels(&mut self, server: String, channels: Channels) {
        if !self.known.set_channels(&server, channels.clone()) {
            return;
        }
        let known = &self.known;
        self.asked.retain(|(id, _)| known.room(id).is_some());
        let voice = channels.rooms.iter();
        let voice = voice.filter(|room| room.kind == RoomKind::Voice);
        let voice: Vec<_> = voice
            .map(|room| (room.id.clone(), room.can_enter))
            .collect();
        self.tell(ClientEvent::Channels { server, channels });
        for (room, can_enter) in voice {
            self.asked.remove(&(room.clone(), !can_enter));
            if self.asked.insert((room.clone(), can_enter)) {
                self.realtime.ask_who_is_in_voice(&room);
            }
        }
    }

    /// Who is in a voice channel. News of one the member cannot see changes nothing.
    pub fn set_voice(&mut self, snapshot: &VoiceSnapshot) {
        let length = snapshot
            .call_length_ms
            .and_then(|ms| Duration::try_from_secs_f64(ms / 1000.).ok());
        let room = &snapshot.room_id;
        let before = self.known.voice(room).cloned().unwrap_or_default();
        let voice = Voice {
            members: snapshot.members.clone(),
            started: before.started(length, Instant::now()),
        };
        if self.known.set_voice(room, voice)
            && let Some(voice) = self.known.voice(room)
        {
            self.tell(ClientEvent::Members {
                room: room.clone(),
                members: voice.members.clone(),
                started: voice.started,
            });
        }
    }

    /// What the server says about the lists. What it says is gone goes at once, and the
    /// rest is asked for.
    pub fn hear(&mut self, event: &ServerEvent) {
        match event {
            ServerEvent::ServerRoomsChanged(changed) => {
                let server = &changed.server_id;
                if !self.known.has_server(server) {
                    return;
                }
                if let Some(gone) = &changed.deleted_room_id
                    && let Some(mut channels) = self.known.channels(server).cloned()
                    && channels.room(gone).is_some()
                {
                    channels.rooms.retain(|room| room.id != *gone);
                    self.set_channels(server.clone(), channels);
                }
                self.fetch(Which::Channels(server.clone()));
            }
            ServerEvent::ServerUpdated(updated) => {
                self.change_server(&updated.server_id, |server| {
                    server.name.clone_from(&updated.name);
                });
            }
            ServerEvent::ServerAfkUpdated(updated) => {
                self.change_server(&updated.server_id, |server| {
                    server.afk_timeout_minutes = updated.afk_timeout_minutes;
                });
            }
            ServerEvent::ServerDeleted(gone) => self.lose(&gone.server_id),
            ServerEvent::ServerAccessRevoked(gone) => self.lose(&gone.server_id),
            ServerEvent::PresenceServerSnapshot(now) => {
                let server = &now.server_id;
                self.change_roster(server, |roster| roster.hear(event));
                // The first a member hears of a Server they joined in a browser.
                if self.known.servers().is_some() && !self.known.has_server(server) {
                    self.fetch(Which::Servers);
                }
            }
            ServerEvent::PresenceServerOnline(UserInServer { server_id, .. })
            | ServerEvent::PresenceServerOffline(UserIdInServer { server_id, .. })
            | ServerEvent::PresenceServerStatus(PresenceServerStatus { server_id, .. }) => {
                self.change_roster(server_id, |roster| roster.hear(event));
            }
            ServerEvent::ServerMemberUpdated(UserInServer { server_id, .. })
            | ServerEvent::ServerMemberDeleted(UserIdInServer { server_id, .. }) => {
                self.change_roster(server_id, |roster| roster.hear(event));
                // An answer on its way may have them as they were.
                let which = Which::Directory(server_id.clone());
                if self.open.contains_key(&which) {
                    self.fetch(which);
                }
            }
            ServerEvent::ServerDirectoryChanged(changed) => {
                self.ask_again(Which::Directory(changed.server_id.clone()));
            }
            ServerEvent::ServerRolesChanged(changed) => {
                self.ask_again(Which::Roles(changed.server_id.clone()));
            }
            _ => {}
        }
    }

    fn lose(&mut self, server: &str) {
        self.change_servers(|servers| servers.retain(|known| known.id != server));
        self.early.remove(server);
        // An answer on its way may still name it.
        self.fetch(Which::Servers);
    }

    fn ask_again(&mut self, which: Which) {
        if which.server().is_some_and(|id| self.known.has_server(id)) {
            self.fetch(which);
        }
    }

    /// What the server says of one Server without being asked.
    fn change_server(&mut self, id: &str, change: impl FnOnce(&mut JoinedServer)) {
        self.change_servers(|servers| {
            if let Some(server) = servers.iter_mut().find(|server| server.id == id) {
                change(server);
            }
        });
        // An answer on its way may have it as it was.
        if self.known.servers().is_none() || self.open.contains_key(&Which::Servers) {
            self.fetch(Which::Servers);
        }
    }

    fn change_servers(&mut self, change: impl FnOnce(&mut Vec<JoinedServer>)) {
        if let Some(mut servers) = self.known.servers().map(<[_]>::to_vec) {
            change(&mut servers);
            self.set_servers(servers);
        }
    }

    fn tell(&self, event: ClientEvent) {
        let _ = self.events.send(event);
    }
}
