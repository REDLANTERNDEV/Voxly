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
    events::ServerEvent,
    requests::{GetServerRooms, GetServers},
    rooms::{JoinedServer, RoomKind},
    voice::VoiceSnapshot,
};

use crate::{
    client::ClientEvent,
    known::{Channels, Known, Voice},
    realtime::Realtime,
    session::{self, Session},
};

/// Before asking again for a list that did not arrive.
const RETRY: Duration = Duration::from_secs(2);
/// A list this young is not asked for again when its Server is opened.
const FRESH: Duration = Duration::from_secs(10);

/// `None` for the Servers themselves, or the Server whose channels they are.
type Which = Option<String>;

enum List {
    Servers(Vec<JoinedServer>),
    Channels(Channels),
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
    arrived: HashMap<String, Instant>,
    /// Voice channels asked about since the last connect, and whether they could be
    /// entered then. The answer for one that cannot says less.
    asked: HashSet<(String, bool)>,
    /// From a connect until every list has arrived.
    listing: bool,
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
        }
    }

    /// Asks for everything, since nobody was told what changed without a connection.
    pub fn fetch_all(&mut self) {
        self.stop();
        self.listing = true;
        self.fetch(None);
    }

    /// While there is no connection. What was asked before says nothing afterwards.
    pub fn stop(&mut self) {
        self.open.clear();
        self.again.clear();
        self.arrived.clear();
        self.asked.clear();
        self.listing = false;
    }

    /// The member opened that Server.
    pub fn refresh(&mut self, server: String) {
        let old = |at: &Instant| at.elapsed() >= FRESH;
        let which = Some(server);
        if self.open.contains_key(&which) || self.known.servers().is_none() {
            return;
        }
        let server = which.as_deref().unwrap_or_default();
        if self.known.has_server(server) && self.arrived.get(server).is_none_or(old) {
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
                None => session
                    .ask::<GetServers>(&())
                    .await
                    .map(|answer| List::Servers(answer.servers)),
                Some(server) => session
                    .ask_about::<GetServerRooms>(server, &())
                    .await
                    .map(|answer| List::Channels(Channels::of(server, answer))),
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
        match answer {
            Ok(List::Servers(servers)) => self.set_servers(servers),
            Ok(List::Channels(channels)) => {
                let server = which.unwrap_or_default();
                self.arrived.insert(server.clone(), Instant::now());
                self.set_channels(server, channels);
            }
            Err(error) => {
                let text = self.session.without_address(&format!("{error:#}"));
                log::info!("a list did not arrive: {text}");
                self.again.insert(which.clone(), Instant::now() + RETRY);
                if which.is_some() && session::is_forbidden(&error) {
                    // The member is out of that Server, or it is gone.
                    self.fetch(None);
                }
                self.tell(ClientEvent::Late(which));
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
            let server = which.as_deref();
            server.is_none_or(|id| servers.iter().any(|server| server.id == id))
        };
        self.open.retain(|which, _| is_in(which));
        self.again.retain(|which, _| is_in(which));
        self.arrived
            .retain(|id, _| servers.iter().any(|server| server.id == *id));
        self.tell(ClientEvent::Servers(servers.clone()));
        for server in servers {
            let which = Some(server.id);
            let arrived = which
                .as_ref()
                .is_some_and(|id| self.arrived.contains_key(id));
            if !arrived && !self.open.contains_key(&which) && !self.again.contains_key(&which) {
                self.fetch(which);
            }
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
                self.fetch(Some(server.clone()));
            }
            ServerEvent::ServerUpdated(updated) => {
                self.change_servers(|servers| {
                    let known = servers.iter_mut().find(|it| it.id == updated.server_id);
                    if let Some(server) = known {
                        server.name.clone_from(&updated.name);
                    }
                });
                // An answer on its way may have the old name.
                if self.known.servers().is_none() || self.open.contains_key(&None) {
                    self.fetch(None);
                }
            }
            ServerEvent::ServerDeleted(gone) => self.lose(&gone.server_id),
            ServerEvent::ServerAccessRevoked(gone) => self.lose(&gone.server_id),
            // The first a member hears of a Server they joined in a browser.
            ServerEvent::PresenceServerSnapshot(snapshot)
                if self.known.servers().is_some()
                    && !self.known.has_server(&snapshot.server_id) =>
            {
                self.fetch(None);
            }
            _ => {}
        }
    }

    fn lose(&mut self, server: &str) {
        self.change_servers(|servers| servers.retain(|known| known.id != server));
        // An answer on its way may still name it.
        self.fetch(None);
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
