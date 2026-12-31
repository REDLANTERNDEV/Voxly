//! A Voxly server's session rules, small enough to read, and a locker for tests.
//!
//! `apps/server/src/auth/sessions.ts` owns the rules; `lab/session.mjs` tries the same
//! client against the real one.
#![allow(dead_code)]

use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::Arc,
};

use anyhow::{Result, bail};
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{broadcast, oneshot},
};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{ErrorResponse, Request as Handshake, Response},
    },
};
use voxly_client::{ClientEvent, address::Address, health::Socket, keep::Keep, session::Session};
use voxly_platform::locker::Locker;

pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Self {
        let name = format!("voxly-test-{}", uuid::Uuid::new_v4());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn keep(&self) -> Arc<Keep> {
        Keep::new(Some(self.0.clone()), Some(Box::new(TestLocker)))
    }

    /// Every file, whatever it is called.
    pub fn files(&self) -> Vec<PathBuf> {
        let files = std::fs::read_dir(&self.0).unwrap();
        files.map(|file| file.unwrap().path()).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Unreadable and bound to its place like the real one, but no protection at all.
pub struct TestLocker;

impl TestLocker {
    fn turn(bytes: &[u8], place: &str) -> Vec<u8> {
        let mut key = Sha256::digest(place.as_bytes()).to_vec();
        let mut turned = Vec::new();
        for part in bytes.chunks(32) {
            turned.extend(part.iter().zip(&key).map(|(byte, key)| byte ^ key));
            key = Sha256::digest(&key).to_vec();
        }
        turned
    }
}

impl Locker for TestLocker {
    fn lock(&self, secret: &[u8], place: &str) -> Result<Vec<u8>> {
        let mut whole = Sha256::digest(secret).to_vec();
        whole.extend_from_slice(secret);
        Ok(Self::turn(&whole, place))
    }

    fn open(&self, locked: &[u8], place: &str) -> Result<Vec<u8>> {
        let whole = Self::turn(locked, place);
        let Some((sum, secret)) = whole.split_at_checked(32) else {
            bail!("too short");
        };
        if Sha256::digest(secret)[..] != *sum {
            bail!("not for this place");
        }
        Ok(secret.to_vec())
    }
}

pub fn hash(text: &str) -> String {
    let hash = Sha256::digest(text.as_bytes());
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

struct Retired {
    at: f64,
    /// When the server learned that the replacement had arrived.
    seen: Option<f64>,
}

#[derive(Default)]
struct Rules {
    /// Minutes since the start. Only a test moves it.
    now: f64,
    made: u32,
    current: Option<(String, f64)>,
    retired: BTreeMap<String, Retired>,
    revoked: bool,
    somebody_else: bool,
}

impl Rules {
    fn token(&mut self) -> String {
        self.made += 1;
        format!("raw-session-token-number-{}", self.made)
    }

    fn cookie(token: &str) -> String {
        format!(
            "Set-Cookie: voxly_session_{}={token}; Path=/; HttpOnly; SameSite=Lax\r\n",
            hash(token)
        )
    }

    fn rotated(&mut self, old: String) -> String {
        let (now, next) = (self.now, self.token());
        self.retired.insert(
            old,
            Retired {
                at: now,
                seen: None,
            },
        );
        self.current = Some((next.clone(), now));
        format!("{}X-Voxly-Session-Rotated: 1\r\n", Self::cookie(&next))
    }

    /// The headers of an answer that lets the request in, or the refusal.
    fn authenticate(&mut self, cookies: &[(String, String)]) -> Result<String, &'static str> {
        let presented: Vec<_> = cookies
            .iter()
            .filter(|(name, token)| *name == format!("voxly_session_{}", hash(token)))
            .map(|(_, token)| token.clone())
            .collect();
        let Some((current, issued)) = self.current.clone().filter(|_| !self.revoked) else {
            return Err("unauthorized");
        };
        let now = self.now;
        if presented.contains(&current) {
            for retired in self.retired.values_mut() {
                if retired.seen.is_none() && retired.at <= now - 5.0 {
                    retired.seen = Some(now);
                }
            }
            let mut headers = String::new();
            for old in presented.iter().filter(|token| **token != current) {
                let name = hash(old);
                headers += &format!(
                    "Set-Cookie: voxly_session_{name}=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT\r\n"
                );
            }
            if now - issued >= 15.0 {
                headers += &self.rotated(current);
            }
            return Ok(headers);
        }
        let old = presented
            .iter()
            .find(|token| self.retired.contains_key(*token));
        let Some(old) = old else {
            return Err("unauthorized");
        };
        let retired = &self.retired[old];
        if now - retired.seen.unwrap_or(retired.at) <= 2.0 {
            return Ok(String::new());
        }
        if retired.seen.is_some() {
            return Err("session_reused");
        }
        for retired in self.retired.values_mut().filter(|one| one.seen.is_none()) {
            retired.at = now;
        }
        Ok(self.rotated(current))
    }
}

pub struct Request {
    pub route: String,
    pub head: String,
}

/// One Server's channels, as the server would show them to this member.
#[derive(Default)]
struct World {
    /// ID, name and `RoomsResponse`, in the order of the rail.
    servers: Vec<(String, String, Value)>,
    /// `VoiceSnapshot` by channel.
    voice: BTreeMap<String, Value>,
    /// Everybody in a Server, and those of them who are online, by Server.
    people: BTreeMap<String, (Vec<Value>, Vec<Value>)>,
    /// `RoleSummary[]` by Server.
    roles: BTreeMap<String, Vec<Value>>,
    /// `MemberProfile` by Server and person.
    profiles: BTreeMap<(String, String), Value>,
    /// The Status this member picked.
    choice: Option<Value>,
    /// What the connections of the member said last.
    measured: Option<Value>,
}

impl World {
    /// Without another word, the member is alone there and online.
    fn people(&self, server: &str) -> (Vec<Value>, Vec<Value>) {
        let alone = || (vec![me()], vec![me()]);
        self.people.get(server).cloned().unwrap_or_else(alone)
    }

    fn roles(&self, server: &str) -> Vec<Value> {
        let everyone = with(
            role(server, "everyone", 0),
            json!({ "name": null, "kind": "everyone" }),
        );
        self.roles.get(server).cloned().unwrap_or(vec![everyone])
    }
}

/// The member themselves, as others see them.
pub fn me() -> Value {
    with(person("u"), json!({ "nickname": "Deniz" }))
}

/// Somebody with the ID `id`, whose name is `id` in capitals.
pub fn person(id: &str) -> Value {
    json!({ "userId": id, "nickname": id.to_uppercase(), "role": "member", "isBot": false })
}

/// A Role with the ID `id`, whose name is `id` in capitals.
pub fn role(server: &str, id: &str, position: i64) -> Value {
    json!({
        "id": id, "serverId": server, "name": id.to_uppercase(), "color": null,
        "position": position, "separate": false, "permissions": [], "kind": null,
        "mentionable": false,
    })
}

/// A channel anyone may enter, with the ID `id` and the name `id` in capitals.
pub fn room(server: &str, id: &str, kind: &str, position: i64) -> Value {
    json!({
        "id": id, "serverId": server, "name": id.to_uppercase(), "kind": kind,
        "position": position, "categoryId": null, "isAfk": false, "isPrivate": false,
        "listed": false, "canEnter": true,
    })
}

/// The same, with some of it changed.
pub fn with(mut room: Value, changes: Value) -> Value {
    for (name, value) in changes.as_object().unwrap() {
        room[name] = value.clone();
    }
    room
}

pub fn channels(rooms: &[Value], categories: &[Value]) -> Value {
    json!({ "rooms": rooms, "categories": categories, "uncategorizedPosition": 0 })
}

/// Somebody in a voice channel, with a live microphone.
pub fn in_voice(user: &str) -> Value {
    json!({
        "user": { "userId": user, "nickname": user.to_uppercase(), "role": "member" },
        "media": { "mic": true, "camera": false, "screen": false, "deafened": false, "speaking": false },
        "moderation": { "muted": false, "deafened": false },
    })
}

pub fn is_lost(event: &ClientEvent) -> bool {
    matches!(event, ClientEvent::Connection(now) if now.socket == Socket::Lost)
}

/// What the server does with the next request for a route instead of answering it.
pub enum Instead {
    /// Acts on it, and then the answer gets lost.
    Lose,
    /// Answers once told to.
    Wait(oneshot::Receiver<()>),
    /// This status line, headers and body.
    Say(String),
}

#[derive(Default)]
struct InVoice {
    room: String,
    media: Value,
    muted: bool,
    deafened: bool,
    instance: Value,
}

impl InVoice {
    /// As `normalizeVoiceMedia` in `apps/server/src/voice.ts`.
    fn state(&self, is_afk: bool) -> Value {
        let mut state = in_voice("u");
        state["media"] = self.media.clone();
        if self.muted || is_afk || self.media["deafened"] == true {
            state["media"]["mic"] = false.into();
            state["media"]["speaking"] = false.into();
        }
        state["moderation"] = json!({ "muted": self.muted, "deafened": self.deafened });
        state["mediaInstanceId"] = self.instance.clone();
        state
    }
}

#[derive(Clone)]
pub struct Server {
    pub address: String,
    rules: Arc<Mutex<Rules>>,
    asked: Arc<Mutex<Vec<Request>>>,
    instead: Arc<Mutex<VecDeque<(String, Instead)>>>,
    turnstile: Arc<Mutex<bool>>,
    /// The hand-off of an Invite that a browser started.
    invite: Arc<Mutex<Option<String>>>,
    contract: Arc<Mutex<u32>>,
    join_refusal: Arc<Mutex<Option<&'static str>>>,
    media_refusal: Arc<Mutex<Option<&'static str>>>,
    outcome: Arc<Mutex<&'static str>>,
    world: Arc<Mutex<World>>,
    /// Asks for a sign of life are left without an answer.
    silent: Arc<Mutex<bool>>,
    /// What the server holds about the member in voice, once they are.
    voice: Arc<Mutex<InVoice>>,
    /// Events whose answers wait, and those answers.
    slow: Arc<Mutex<BTreeMap<String, Vec<String>>>>,
    /// What clients sent over their sockets, by name and argument.
    heard: Arc<Mutex<Vec<(String, Value)>>>,
    /// What every open socket is sent. Nothing at all closes it.
    sockets: broadcast::Sender<Option<String>>,
}

impl Server {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            rules: Arc::default(),
            asked: Arc::default(),
            instead: Arc::default(),
            turnstile: Arc::default(),
            invite: Arc::default(),
            contract: Arc::new(Mutex::new(1)),
            join_refusal: Arc::default(),
            media_refusal: Arc::default(),
            outcome: Arc::new(Mutex::new("approved")),
            world: Arc::default(),
            silent: Arc::default(),
            voice: Arc::default(),
            slow: Arc::default(),
            heard: Arc::default(),
            sockets: broadcast::channel(16).0,
        };
        let this = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let this = this.clone();
                tokio::spawn(async move { this.serve(stream).await });
            }
        });
        server
    }

    pub fn at(&self) -> Address {
        Address::typed(&self.address).unwrap()
    }

    pub fn pass(&self, minutes: f64) {
        self.rules.lock().now += minutes;
    }

    pub fn revoke(&self) {
        self.rules.lock().revoked = true;
    }

    /// Whoever signs in next is another Account.
    pub fn become_somebody_else(&self) {
        self.rules.lock().somebody_else = true;
    }

    pub fn expect_an_invite(&self, launch: &str) {
        *self.invite.lock() = Some(launch.into());
    }

    pub fn ask_for_turnstile(&self) {
        *self.turnstile.lock() = true;
    }

    /// The contract version from now on.
    pub fn state_version(&self, version: u32) {
        *self.contract.lock() = version;
    }

    pub fn refuse_to_let_in(&self, why: &'static str) {
        *self.join_refusal.lock() = Some(why);
    }

    pub fn let_in_again(&self) {
        *self.join_refusal.lock() = None;
    }

    /// What the member says of their microphone, headset and share, until told otherwise.
    pub fn refuse_media(&self, why: Option<&'static str>) {
        *self.media_refusal.lock() = why;
    }

    pub fn answer_claims(&self, status: &'static str) {
        *self.outcome.lock() = status;
    }

    /// Adds a Server or replaces what is in it, and tells nobody.
    pub fn set_channels(&self, id: &str, name: &str, channels: Value) {
        let servers = &mut self.world.lock().servers;
        let new = (id.to_owned(), name.to_owned(), channels);
        match servers.iter_mut().find(|server| server.0 == id) {
            Some(server) => *server = new,
            None => servers.push(new),
        }
    }

    pub fn remove_server(&self, id: &str) {
        self.world.lock().servers.retain(|server| server.0 != id);
    }

    /// Who is in a voice channel, for whoever asks from now on.
    pub fn set_voice(&self, room: &str, members: &[Value], length: Option<u32>) -> Value {
        let mut snapshot =
            json!({ "roomId": room, "viewerInVoiceRoom": false, "members": members });
        if let Some(length) = length {
            snapshot["callLengthMs"] = length.into();
        }
        self.world
            .lock()
            .voice
            .insert(room.into(), snapshot.clone());
        snapshot
    }

    /// Everybody in a Server, and who of them is online, and tells nobody.
    pub fn set_people(&self, server: &str, all: &[Value], online: &[Value]) {
        let people = (all.to_vec(), online.to_vec());
        self.world.lock().people.insert(server.into(), people);
    }

    pub fn set_roles(&self, server: &str, roles: &[Value]) {
        self.world
            .lock()
            .roles
            .insert(server.into(), roles.to_vec());
    }

    /// What is told of somebody. Without it, they are no longer there.
    pub fn set_profile(&self, server: &str, user: &str, mutual: &[(&str, &str)]) {
        let mutual = mutual
            .iter()
            .map(|(id, name)| json!({ "id": id, "name": name }));
        let profile = json!({
            "userId": user, "accountNickname": format!("account {user}"),
            "joinedAt": "2026-03-05T12:00:00.000Z", "mutualServers": mutual.collect::<Vec<_>>(),
        });
        self.world
            .lock()
            .profiles
            .insert((server.into(), user.into()), profile);
    }

    /// What was sent with every such event so far.
    pub fn heard(&self, event: &str) -> Vec<Value> {
        let heard = self.heard.lock();
        let heard = heard.iter().filter(|(name, _)| name == event);
        heard.map(|(_, argument)| argument.clone()).collect()
    }

    /// What a socket is told as it opens: the picked Status, and who is online where.
    fn greeting(&self) -> Vec<String> {
        let world = self.world.lock();
        let online = json!({ "status": "online", "until": null });
        let choice = world.choice.clone().unwrap_or(online);
        let snapshots = world.servers.iter().map(|(id, ..)| {
            let users = world.people(id).1;
            json!([
                "presence:serverSnapshot",
                { "serverId": id, "users": users }
            ])
        });
        let all = [json!(["presence:choice", choice])]
            .into_iter()
            .chain(snapshots);
        all.map(|event| format!("42{event}")).collect()
    }

    pub fn fall_silent(&self, silent: bool) {
        *self.silent.lock() = silent;
    }

    pub fn times_heard(&self, event: &str) -> usize {
        let heard = self.heard.lock();
        heard.iter().filter(|(name, _)| name == event).count()
    }

    /// The answer to an event that wants one.
    fn acknowledge(&self, name: &str, argument: &Value) -> Option<Value> {
        match name {
            "connection:probe" => (!*self.silent.lock()).then(|| json!([])),
            "voice:snapshot" => {
                let room = argument.as_str().unwrap();
                let nobody = json!({ "roomId": room, "viewerInVoiceRoom": false, "members": [] });
                let known = self.world.lock().voice.get(room).cloned();
                Some(json!([known.unwrap_or(nobody)]))
            }
            "voice:join" => Some(match *self.join_refusal.lock() {
                Some(why) => json!([{ "ok": false, "error": why }]),
                None => {
                    let mut voice = self.voice.lock();
                    voice.room = argument["roomId"].as_str().unwrap().into();
                    voice.media = argument["media"].clone();
                    voice.instance = argument["mediaInstanceId"].clone();
                    drop(voice);
                    json!([{ "ok": true, "state": self.own_state() }])
                }
            }),
            "voice:setMediaState" if self.media_refusal.lock().is_some() => {
                let why = *self.media_refusal.lock();
                Some(json!([{ "ok": false, "error": why }]))
            }
            "voice:setMediaState" => {
                let change = argument["media"].as_object().unwrap();
                for (name, value) in change {
                    self.voice.lock().media[name] = value.clone();
                }
                Some(json!([{ "ok": true, "state": self.own_state() }]))
            }
            "voice:setVisualSubscriptions" => {
                Some(json!([{ "ok": true, "targets": argument["targets"] }]))
            }
            "presence:setStatus" => {
                self.measure(argument);
                None
            }
            "presence:setChoice" if *self.silent.lock() => None,
            "presence:setChoice" => {
                let timed = argument["duration"]["mode"] == "timed";
                let until = timed.then_some("2099-01-01T12:00:00.000Z");
                let state = json!({ "status": argument["status"], "until": until });
                self.world.lock().choice = Some(state.clone());
                self.send("presence:choice", state.clone());
                let measured = self.world.lock().measured.clone();
                self.measure(&measured.unwrap_or("online".into()));
                Some(json!([{ "ok": true, "state": state }]))
            }
            _ => None,
        }
    }

    /// The member as everybody in their voice channel sees them.
    pub fn own_state(&self) -> Value {
        let voice = self.voice.lock();
        let world = self.world.lock();
        let mut rooms = world.servers.iter().flat_map(|(_, _, channels)| {
            let rooms = channels["rooms"].as_array().unwrap();
            rooms.iter()
        });
        let room = rooms.find(|room| room["id"] == *voice.room);
        voice.state(room.is_some_and(|room| room["isAfk"] == true))
    }

    /// Who is in the member's voice channel now, themselves too.
    pub fn show_voice(&self, others: &[Value]) {
        let members: Vec<_> = others.iter().cloned().chain([self.own_state()]).collect();
        let room = self.voice.lock().room.clone();
        let news = json!({ "roomId": room, "viewerInVoiceRoom": true, "members": members });
        self.send("voice:snapshot", news);
    }

    /// What an owner did to the member, for whoever asks from now on.
    pub fn moderate(&self, muted: bool, deafened: bool) {
        let mut voice = self.voice.lock();
        (voice.muted, voice.deafened) = (muted, deafened);
    }

    /// From now on that event is acted on, and its answer waits.
    pub fn hold_answers(&self, event: &str) {
        self.slow.lock().insert(event.into(), Vec::new());
    }

    /// Gives those that waited, or loses them. Later ones do not wait.
    pub fn let_answers_go(&self, event: &str, lose: bool) {
        let waiting = self.slow.lock().remove(event).unwrap_or_default();
        for answer in waiting.into_iter().filter(|_| !lose) {
            let _ = self.sockets.send(Some(answer));
        }
    }

    /// As when a server ends one member's connection.
    pub fn end_sockets(&self) {
        let _ = self.sockets.send(Some("41".into()));
    }

    /// What a connection measured of the member goes to everybody, themselves too. What they
    /// picked outranks it.
    pub fn measure(&self, status: &Value) {
        let mut world = self.world.lock();
        world.measured = Some(status.clone());
        let picked = world.choice.as_ref().map(|choice| &choice["status"]);
        if picked.is_none_or(|status| status == "online") {
            for (server, ..) in &world.servers {
                let news = json!({ "serverId": server, "userId": "u", "status": status });
                self.send("presence:serverStatus", news);
            }
        }
    }

    /// To every open socket.
    pub fn send(&self, event: &str, argument: Value) {
        let _ = self
            .sockets
            .send(Some(format!("42{}", json!([event, argument]))));
    }

    pub fn close_sockets(&self) {
        let _ = self.sockets.send(None);
    }

    pub fn sockets(&self) -> usize {
        self.sockets.receiver_count()
    }

    pub fn instead(&self, route: &str, what: Instead) {
        self.instead.lock().push_back((route.into(), what));
    }

    /// Whether the server has learned of every replacement so far.
    pub fn is_confirmed(&self) -> bool {
        self.rules
            .lock()
            .retired
            .values()
            .all(|one| one.seen.is_some())
    }

    pub fn rotations(&self) -> usize {
        self.rules.lock().retired.len()
    }

    pub fn current(&self) -> String {
        self.rules.lock().current.clone().unwrap().0
    }

    pub fn tokens(&self) -> Vec<String> {
        let rules = self.rules.lock();
        let current = rules.current.iter().map(|(token, _)| token.clone());
        current.chain(rules.retired.keys().cloned()).collect()
    }

    pub fn times_asked(&self, route: &str) -> usize {
        let asked = self.asked.lock();
        asked.iter().filter(|asked| asked.route == route).count()
    }

    pub fn heads(&self) -> Vec<String> {
        self.asked
            .lock()
            .iter()
            .map(|asked| asked.head.clone())
            .collect()
    }

    /// Signs in with a Link code, as a member does.
    pub async fn sign_in(&self, keep: Arc<Keep>) -> Session {
        let session = Session::fresh(self.at(), keep).unwrap();
        let claim = session.claim("ABCD-EFGH").await.unwrap();
        session.collect(claim).await.unwrap();
        session
    }

    async fn socket(&self, stream: TcpStream) {
        let mut cookies = Vec::new();
        let mut head = String::new();
        #[allow(clippy::result_large_err)] // What the library asks for.
        let read = |request: &Handshake, response: Response| -> Result<Response, ErrorResponse> {
            head = format!("{:?}", request.headers());
            let line = request.headers().get("cookie");
            cookies = pairs(line.and_then(|line| line.to_str().ok()).unwrap_or_default());
            Ok(response)
        };
        let Ok(mut socket) = accept_hdr_async(stream, read).await else {
            return;
        };
        self.asked.lock().push(Request {
            route: "GET /socket.io/".into(),
            head,
        });
        let open = r#"0{"sid":"a","pingInterval":25000,"pingTimeout":20000}"#;
        let _ = socket.send(Message::text(open)).await;
        let _ = socket.next().await;
        if self.rules.lock().authenticate(&cookies).is_err() {
            let _ = socket
                .send(Message::text(r#"44{"message":"unauthorized"}"#))
                .await;
            return;
        }
        let mut told = self.sockets.subscribe();
        let _ = socket.send(Message::text(r#"40{"sid":"b"}"#)).await;
        for event in self.greeting() {
            let _ = socket.send(Message::text(event)).await;
        }
        loop {
            tokio::select! {
                message = socket.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        let Some(event) = text.strip_prefix("42") else { continue };
                        let digits = event.bytes().take_while(u8::is_ascii_digit).count();
                        let (id, event) = event.split_at(digits);
                        let event: Value = serde_json::from_str(event).unwrap();
                        let name = event[0].as_str().unwrap().to_owned();
                        let answer = self.acknowledge(&name, &event[1]);
                        self.heard.lock().push((name, event[1].clone()));
                        let answer = answer.filter(|_| !id.is_empty());
                        let answer = answer.map(|answer| format!("43{id}{answer}"));
                        if let Some(answer) = answer {
                            let name = event[0].as_str().unwrap();
                            if let Some(waiting) = self.slow.lock().get_mut(name) {
                                waiting.push(answer);
                                continue;
                            }
                            let _ = socket.send(Message::text(answer)).await;
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => return,
                },
                Ok(event) = told.recv() => match event {
                    Some(event) => drop(socket.send(Message::text(event)).await),
                    None => {
                        drop(told);
                        return hang_up(socket.get_mut()).await;
                    }
                },
            }
        }
    }

    async fn serve(&self, mut stream: TcpStream) {
        let mut seen = [0; 16];
        let Ok(read) = stream.peek(&mut seen).await else {
            return;
        };
        let other = |(route, _): &(String, _)| !route.starts_with("GET /socket.io/");
        if seen[..read].starts_with(b"GET /socket.io/") && self.instead.lock().iter().all(other) {
            return self.socket(stream).await;
        }
        let mut request = Vec::new();
        let (head, body) = loop {
            let mut part = [0; 4096];
            let Ok(read) = stream.read(&mut part).await else {
                return;
            };
            if read == 0 {
                return;
            }
            request.extend_from_slice(&part[..read]);
            let text = String::from_utf8_lossy(&request);
            let Some((head, body)) = text.split_once("\r\n\r\n") else {
                continue;
            };
            let length = head
                .to_lowercase()
                .lines()
                .find_map(|line| line.strip_prefix("content-length: ").map(str::to_owned))
                .map_or(0, |length| length.trim().parse().unwrap());
            if body.len() >= length {
                break (
                    head.to_owned(),
                    serde_json::from_str(body).unwrap_or_default(),
                );
            }
        };
        let route = head.split(' ').take(2).collect::<Vec<_>>().join(" ");
        let line = head.lines().find_map(|line| {
            let (name, value) = line.split_once(": ")?;
            name.eq_ignore_ascii_case("cookie").then_some(value)
        });
        let cookies = pairs(line.unwrap_or_default());
        self.asked.lock().push(Request {
            route: route.clone(),
            head,
        });
        let instead = {
            let mut waiting = self.instead.lock();
            let at = waiting.iter().position(|(on, _)| *on == route);
            at.and_then(|at| waiting.remove(at)).map(|(_, what)| what)
        };
        if let Some(Instead::Say(answer)) = &instead {
            let _ = stream.write_all(answer.as_bytes()).await;
            return;
        }
        let answer = self.answer(&route, &cookies, &body);
        match instead {
            Some(Instead::Lose) => return,
            Some(Instead::Wait(told)) => drop(told.await),
            _ => {}
        }
        let _ = stream.write_all(answer.as_bytes()).await;
    }

    /// A route below `/api/servers`, to somebody signed in.
    fn answer_about(&self, route: &str, headers: &str, body: &Value) -> String {
        let mut world = self.world.lock();
        if route == "GET /api/servers" {
            let known = world.servers.iter().map(|(id, name, _)| {
                json!({
                    "id": id, "name": name, "role": "member", "nickname": null,
                    "mentionCode": "4821", "afkTimeoutMinutes": 60,
                })
            });
            let known: Vec<_> = known.collect();
            return http(200, headers, &json!({ "servers": known }));
        }
        let (method, path) = route.split_once(' ').unwrap();
        let mut parts = path.trim_start_matches("/api/servers/").split('/');
        let server = parts.next().unwrap().to_owned();
        let Some((_, _, channels)) = world.servers.iter().find(|(id, ..)| *id == server) else {
            return http(403, headers, &json!({ "error": "server_forbidden" }));
        };
        match (method, &parts.collect::<Vec<_>>()[..]) {
            ("GET", ["rooms"]) => http(200, headers, channels),
            ("GET", ["directory"]) => {
                http(200, headers, &json!({ "members": world.people(&server).0 }))
            }
            ("GET", ["roles"]) => {
                let roles = world.roles(&server);
                let answer = json!({ "roles": roles, "permissions": [], "rank": 0 });
                http(200, headers, &answer)
            }
            ("GET", ["members", user, "profile"]) => {
                match world.profiles.get(&(server, (*user).to_owned())) {
                    Some(profile) => http(200, headers, &json!({ "profile": profile })),
                    None => http(404, headers, &json!({ "error": "member_not_found" })),
                }
            }
            ("PATCH", ["members", user, "nickname"]) => {
                let (mut all, mut online) = world.people(&server);
                let name = body["nickname"].as_str().unwrap_or("Deniz").to_owned();
                let mut changed = Value::Null;
                for person in all.iter_mut().chain(&mut online) {
                    if person["userId"] == *user {
                        person["nickname"] = name.clone().into();
                        changed = person.clone();
                    }
                }
                world.people.insert(server.clone(), (all, online));
                drop(world);
                changed.as_object_mut().unwrap().remove("status");
                let news = json!({ "serverId": server, "user": changed });
                self.send("server:memberUpdated", news);
                http(200, headers, &json!({ "user": changed }))
            }
            _ => panic!("nobody should ask for {route}"),
        }
    }

    fn answer(&self, route: &str, cookies: &[(String, String)], body: &Value) -> String {
        let mut rules = self.rules.lock();
        let id = if rules.somebody_else {
            "somebody-else"
        } else {
            "u"
        };
        let user = json!({ "id": id, "nickname": "Deniz", "role": "member", "bannedAt": null });
        match route {
            "GET /api/health" => http(200, "", &json!({ "status": "ok" })),
            "GET /api/config" => {
                let key = self.turnstile.lock().then(|| json!({ "siteKey": "k" }));
                let version = *self.contract.lock();
                http(
                    200,
                    "",
                    &json!({ "contractVersion": version, "turnstile": key }),
                )
            }
            "GET /api/rtc/config" => http(200, "", &json!({ "iceServers": [] })),
            "POST /api/devices/links/claim" if *self.turnstile.lock() => {
                http(403, "", &json!({ "error": "turnstile_failed" }))
            }
            "POST /api/devices/links/claim" => http(
                200,
                "",
                &json!({ "claimToken": "claim-token", "confirmation": "42" }),
            ),
            "POST /api/devices/desktop-authorizations" => http(
                200,
                "",
                &json!({ "id": "a", "secret": "claim-secret", "confirmation": "77", "expiresInSeconds": 90 }),
            ),
            "POST /api/devices/desktop-authorizations/a/cancel" => {
                http(200, "", &json!({ "ok": true }))
            }
            _ if route.starts_with("GET /api/invite-launches/") => {
                let known = self.invite.lock();
                if known.is_some() && route.rsplit('/').next() == known.as_deref() {
                    http(200, "", &json!({ "status": "waiting" }))
                } else {
                    http(404, "", &json!({ "error": "invite_launch_invalid" }))
                }
            }
            "POST /api/devices/links/collect"
            | "POST /api/devices/desktop-authorizations/a/collect" => {
                let status = *self.outcome.lock();
                if status != "approved" {
                    return http(200, "", &json!({ "status": status }));
                }
                let (now, token) = (rules.now, rules.token());
                rules.current = Some((token.clone(), now));
                rules.revoked = false;
                let answer = json!({ "status": "approved", "user": user });
                http(200, &Rules::cookie(&token), &answer)
            }
            "POST /api/logout" => {
                // A token that is no longer accepted ends nothing, and the answer is the same.
                if rules.authenticate(cookies).is_ok() {
                    rules.revoked = true;
                }
                let gone = cookies.iter().map(|(name, _)| {
                    format!(
                        "Set-Cookie: {name}=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT\r\n"
                    )
                });
                http(204, &gone.collect::<String>(), &Value::Null)
            }
            "GET /api/me" | "POST /api/session/confirm" => match rules.authenticate(cookies) {
                Ok(headers) if route == "GET /api/me" => {
                    http(200, &headers, &json!({ "user": user }))
                }
                Ok(headers) => http(204, &headers, &Value::Null),
                Err(code) => http(401, "", &json!({ "error": code })),
            },
            _ if route.contains(" /api/servers") => match rules.authenticate(cookies) {
                Ok(headers) => self.answer_about(route, &headers, body),
                Err(code) => http(401, "", &json!({ "error": code })),
            },
            other => panic!("nobody should ask for {other}"),
        }
    }
}

/// Without another word, as when the server is gone. Whoever closes a connection with something
/// unread resets it, and the other side may then lose what it had not read yet.
async fn hang_up(stream: &mut TcpStream) {
    let _ = stream.shutdown().await;
    let mut rest = [0; 1024];
    while matches!(stream.read(&mut rest).await, Ok(1..)) {}
}

fn pairs(line: &str) -> Vec<(String, String)> {
    line.split("; ")
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| (name.into(), value.into()))
        .collect()
}

/// `Connection: close`, so that every request is one connection.
pub fn http(status: u16, headers: &str, body: &Value) -> String {
    let body = if body.is_null() {
        String::new()
    } else {
        body.to_string()
    };
    let length = if status == 204 {
        String::new()
    } else {
        format!("Content-Length: {}\r\n", body.len())
    };
    format!("HTTP/1.1 {status} Voxly\r\n{length}{headers}Connection: close\r\n\r\n{body}")
}
