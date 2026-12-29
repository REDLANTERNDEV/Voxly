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

#[derive(Clone)]
pub struct Server {
    pub address: String,
    rules: Arc<Mutex<Rules>>,
    asked: Arc<Mutex<Vec<Request>>>,
    instead: Arc<Mutex<VecDeque<(String, Instead)>>>,
    turnstile: Arc<Mutex<bool>>,
    contract: Arc<Mutex<u32>>,
    join_refusal: Arc<Mutex<Option<&'static str>>>,
    outcome: Arc<Mutex<&'static str>>,
    world: Arc<Mutex<World>>,
    /// Asks for a sign of life are left without an answer.
    silent: Arc<Mutex<bool>>,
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
            contract: Arc::new(Mutex::new(1)),
            join_refusal: Arc::default(),
            outcome: Arc::new(Mutex::new("approved")),
            world: Arc::default(),
            silent: Arc::default(),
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

    pub fn fall_silent(&self, silent: bool) {
        *self.silent.lock() = silent;
    }

    pub fn times_heard(&self, event: &str) -> usize {
        let heard = self.heard.lock();
        heard.iter().filter(|(name, _)| name == event).count()
    }

    /// The answer to an event that wants one.
    fn acknowledge(&self, name: &str, argument: &Value) -> Option<Value> {
        let accepted = json!([{ "ok": true, "state": in_voice("u") }]);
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
                None => accepted,
            }),
            "voice:setMediaState" => Some(accepted),
            _ => None,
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
                        if let Some(answer) = answer.filter(|_| !id.is_empty()) {
                            let _ = socket.send(Message::text(format!("43{id}{answer}"))).await;
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => return,
                },
                Ok(event) = told.recv() => match event {
                    Some(event) => drop(socket.send(Message::text(event)).await),
                    None => return,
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
        let head = loop {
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
                break head.to_owned();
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
        let answer = self.answer(&route, &cookies);
        match instead {
            Some(Instead::Lose) => return,
            Some(Instead::Wait(told)) => drop(told.await),
            _ => {}
        }
        let _ = stream.write_all(answer.as_bytes()).await;
    }

    fn answer(&self, route: &str, cookies: &[(String, String)]) -> String {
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
            _ if route.starts_with("GET /api/servers") => match rules.authenticate(cookies) {
                Ok(headers) => {
                    let servers = &self.world.lock().servers;
                    if route == "GET /api/servers" {
                        let known = servers.iter();
                        let known = known.map(|(id, name, _)| json!({ "id": id, "name": name }));
                        let known: Vec<_> = known.collect();
                        return http(200, &headers, &json!({ "servers": known }));
                    }
                    let asked = servers
                        .iter()
                        .find(|(id, ..)| route == format!("GET /api/servers/{id}/rooms"));
                    match asked {
                        Some((_, _, channels)) => http(200, &headers, channels),
                        None => http(403, &headers, &json!({ "error": "server_forbidden" })),
                    }
                }
                Err(code) => http(401, "", &json!({ "error": code })),
            },
            other => panic!("nobody should ask for {other}"),
        }
    }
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
