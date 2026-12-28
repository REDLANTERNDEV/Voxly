//! A signed-in member: which channels there are, who is in them, and the call.
//!
//! One task owns all of it. The interface sends commands and reads events, so
//! neither the window nor the headless test can reach the call's state directly.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use libwebrtc::{
    media_stream_track::MediaStreamTrack,
    peer_connection::PeerConnectionState,
    peer_connection_factory::{IceServer, PeerConnectionFactory, native::PeerConnectionFactoryExt},
    stats::RtcStats,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use voxly_spike_capture::Source;

use crate::{
    audio::{Audio, Devices, Playing},
    connection::{self, Connection, LocalStream, Report, parse_ice_servers},
    realtime::{Realtime, RealtimeEvent},
    session::{Room, Session, User},
    signal::{MediaKind, Signal},
    video::{Share, Watching},
};

const SPEAKING_LEVEL: f32 = 0.012;
const SPEAKING_HOLD: Duration = Duration::from_millis(300);
/// Before trying again to come back to a channel the server did not answer about.
const RECOVERY_RETRY: Duration = Duration::from_secs(2);
/// After this side returns to the channel, the others may still be on their way back.
const RETURN_GRACE: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Media {
    pub mic: bool,
    pub camera: bool,
    pub screen: bool,
    pub deafened: bool,
    pub speaking: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Moderation {
    pub muted: bool,
    pub deafened: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub user_id: String,
    pub nickname: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    #[serde(default)]
    pub media_instance_id: Option<String>,
    pub user: Person,
    pub media: Media,
    #[serde(default)]
    pub moderation: Moderation,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    room_id: String,
    viewer_in_voice_room: bool,
    members: Vec<Member>,
}

pub enum ClientCommand {
    Join(String),
    Leave,
    Mute(bool),
    Deafen(bool),
    Watch {
        user: String,
        kind: MediaKind,
        on: bool,
    },
    Volume {
        user: String,
        kind: MediaKind,
        gain: f32,
    },
    Share {
        source: Source,
        sound: bool,
    },
    StopSharing,
    Stats(oneshot::Sender<Vec<PeerStats>>),
}

pub enum ClientEvent {
    Rooms(Vec<Room>),
    Members {
        room: String,
        members: Vec<Member>,
    },
    /// An owner's move is a join that keeps the member's own mute and deafen.
    Joined {
        room: String,
        muted: bool,
        deafened: bool,
    },
    Left(Option<String>),
    PeerState {
        user: String,
        state: PeerConnectionState,
    },
    Video {
        user: String,
        kind: MediaKind,
        video: Arc<Watching>,
    },
    VideoGone {
        user: String,
        kind: MediaKind,
    },
    /// A newer picture is waiting in that member's `Watching`.
    Picture {
        user: String,
        kind: MediaKind,
    },
    Sharing(Option<String>),
    Offline,
    SignedOut,
    Problem(String),
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct PeerStats {
    pub user: String,
    pub audio_packets: u64,
    pub audio_level: f32,
    pub audio_concealed: f64,
    pub video_in: u32,
    pub video_out: u32,
    pub video_out_height: u32,
    pub encode_ms: f64,
    pub encoder: String,
    pub decoder: String,
    pub available_kbps: f64,
    pub limited_by: String,
    pub rtt_ms: f64,
}

struct Peer {
    commands: mpsc::UnboundedSender<connection::Command>,
    generation: u64,
    sound: HashMap<MediaKind, Playing>,
}

struct Call {
    room: String,
    ice_servers: Vec<IceServer>,
    ice_refresh: Instant,
    audio: Audio,
    microphone: LocalStream,
    share: Option<Share>,
    peers: HashMap<String, Peer>,
    instances: HashMap<String, String>,
    viewers: HashMap<String, HashSet<MediaKind>>,
    watching: HashSet<(String, MediaKind)>,
    /// The part of `watching` the server has accepted.
    subscribed: HashSet<(String, MediaKind)>,
    entered: Instant,
    gains: HashMap<(String, MediaKind), f32>,
    muted: bool,
    deafened: bool,
    speaking: bool,
    last_loud: Option<Instant>,
}

pub struct Client {
    session: Session,
    realtime: Realtime,
    own: String,
    /// Names this run's media, so others can tell a reconnect from a restart.
    instance: String,
    devices: Devices,
    factory: PeerConnectionFactory,
    events: mpsc::UnboundedSender<ClientEvent>,
    reports: mpsc::UnboundedSender<(String, u64, Report)>,
    generation: u64,
    members: HashMap<String, Vec<Member>>,
    call: Option<Call>,
    /// When to try again after a reconnect that did not get through.
    recovery: Option<Instant>,
    /// From a lost socket until the channel is joined again. The server refuses
    /// signals in between, so each member's last request waits here.
    away: Option<HashMap<String, (u64, Signal)>>,
}

impl Client {
    pub fn start(
        session: Session,
        user: User,
        devices: Devices,
    ) -> (
        mpsc::UnboundedSender<ClientCommand>,
        mpsc::UnboundedReceiver<ClientEvent>,
    ) {
        let (commands, queue) = mpsc::unbounded_channel();
        let (events, incoming) = mpsc::unbounded_channel();
        let (reports, reported) = mpsc::unbounded_channel();
        let (realtime, messages) = Realtime::connect(session.clone());
        let client = Self {
            session,
            realtime,
            own: user.id,
            instance: uuid::Uuid::new_v4().to_string(),
            devices,
            factory: PeerConnectionFactory::default(),
            events,
            reports,
            generation: 0,
            members: HashMap::new(),
            call: None,
            recovery: None,
            away: None,
        };
        tokio::spawn(client.run(queue, messages, reported));
        (commands, incoming)
    }

    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<ClientCommand>,
        mut messages: mpsc::UnboundedReceiver<RealtimeEvent>,
        mut reports: mpsc::UnboundedReceiver<(String, u64, Report)>,
    ) {
        let mut tick = tokio::time::interval(Duration::from_millis(100));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            let result = tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => self.command(command).await,
                    None => break,
                },
                message = messages.recv() => match message {
                    Some(message) => self.message(message).await,
                    None => break,
                },
                Some((user, generation, report)) = reports.recv() => self.report(&user, generation, report),
                () = tokio::time::sleep_until(self.recovery.unwrap_or_else(Instant::now).into()),
                    if self.recovery.is_some() => self.recover().await,
                // Out of a call nothing wakes this task at all.
                _ = tick.tick(), if self.call.is_some() => self.tick().await,
            };
            if let Err(error) = result {
                let text = self.session.without_address(&format!("{error:#}"));
                self.tell(ClientEvent::Problem(text));
            }
        }
        self.leave(None);
        // Give the leave a moment to go out before the socket goes with this task.
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    fn tell(&self, event: ClientEvent) {
        let _ = self.events.send(event);
    }

    async fn command(&mut self, command: ClientCommand) -> Result<()> {
        match command {
            ClientCommand::Join(room) => self.join(room, false, false).await,
            ClientCommand::Leave => {
                self.leave(None);
                Ok(())
            }
            ClientCommand::Mute(muted) => {
                let call = self.call.as_mut().context("There is no call")?;
                call.muted = muted;
                self.apply_mute();
                self.send_media().await
            }
            ClientCommand::Deafen(deafened) => {
                let call = self.call.as_mut().context("There is no call")?;
                call.deafened = deafened;
                self.apply_mute();
                self.send_media().await
            }
            ClientCommand::Watch { user, kind, on } => {
                let call = self.call.as_mut().context("There is no call")?;
                if on {
                    call.watching.insert((user, kind));
                } else {
                    call.watching.remove(&(user.clone(), kind));
                    self.drop_visual(&user, kind);
                }
                self.subscribe().await
            }
            ClientCommand::Volume { user, kind, gain } => {
                let call = self.call.as_mut().context("There is no call")?;
                if let Some(playing) = call.peers.get(&user).and_then(|peer| peer.sound.get(&kind))
                {
                    playing.set_gain(gain);
                }
                call.gains.insert((user, kind), gain);
                Ok(())
            }
            ClientCommand::Share { source, sound } => {
                let share = Share::start(&self.factory, source, sound)?;
                let silent = share.silent.clone();
                let name = share.source.name.clone();
                let call = self.call.as_mut().context("There is no call")?;
                call.share = Some(share);
                if let Err(error) = self.send_media().await {
                    // Kept, it would go on capturing, and go live with the next change.
                    if let Some(call) = self.call.as_mut() {
                        call.share = None;
                    }
                    // An answer that was only lost may have been a yes.
                    if !error.is::<Refused>() {
                        let _ = self.send_media().await;
                    }
                    return Err(error);
                }
                self.tell(ClientEvent::Sharing(Some(name)));
                if let Some(reason) = silent {
                    self.tell(ClientEvent::Problem(format!(
                        "The share has no sound: {reason}"
                    )));
                }
                self.publish();
                Ok(())
            }
            ClientCommand::StopSharing => self.stop_sharing().await,
            ClientCommand::Stats(answer) => {
                let _ = answer.send(self.stats().await);
                Ok(())
            }
        }
    }

    async fn join(&mut self, room: String, muted: bool, deafened: bool) -> Result<()> {
        self.leave(None);
        self.away = None;
        let configuration: Value = self.session.get("/api/rtc/config").await?;
        let audio = Audio::open(self.devices)?;
        let no_microphone = audio.no_microphone.clone();
        let id = format!("voxly-microphone-{}", uuid::Uuid::new_v4());
        let track = self
            .factory
            .create_audio_track(&format!("{id}-track"), audio.microphone().clone());
        self.call = Some(Call {
            room: room.clone(),
            ice_servers: parse_ice_servers(&configuration)?,
            ice_refresh: refresh_at(&configuration),
            audio,
            microphone: LocalStream {
                id,
                kind: MediaKind::Audio,
                tracks: vec![track.into()],
            },
            share: None,
            peers: HashMap::new(),
            instances: HashMap::new(),
            viewers: HashMap::new(),
            watching: HashSet::new(),
            subscribed: HashSet::new(),
            entered: Instant::now(),
            gains: HashMap::new(),
            muted,
            deafened,
            speaking: false,
            last_loud: None,
        });
        self.apply_mute();
        if let Err(error) = self.enter().await {
            self.call = None;
            // The server may have let this side in without the answer arriving.
            self.realtime.emit("voice:leave", json!(room));
            return Err(error);
        }
        self.tell(ClientEvent::Joined {
            room,
            muted,
            deafened,
        });
        if let Some(reason) = no_microphone {
            self.tell(ClientEvent::Problem(format!(
                "Nobody can hear you, because there is no microphone: {reason}"
            )));
        }
        Ok(())
    }

    /// Comes back after the socket did. The channel first: the server only waits so long.
    async fn recover(&mut self) -> Result<()> {
        self.recovery = None;
        let result = self.return_to_room().await;
        if let Err(error) = &result {
            if error.is::<Refused>() {
                self.leave(Some(error.to_string()));
                // Out of the call, the channels still have to load.
                self.recovery = Some(Instant::now());
                return Ok(());
            }
            self.recovery = Some(Instant::now() + RECOVERY_RETRY);
        }
        result
    }

    async fn return_to_room(&mut self) -> Result<()> {
        if self.call.is_some() {
            self.enter().await?;
            let kept = self.away.take().unwrap_or_default();
            if let Some(call) = &self.call {
                for (user, peer) in &call.peers {
                    let _ = peer.commands.send(connection::Command::Rejoined);
                    if let Some((_, signal)) = kept
                        .get(user)
                        .filter(|(generation, _)| *generation == peer.generation)
                    {
                        self.realtime.emit(
                            "rtc:signal",
                            json!({ "roomId": call.room, "toUserId": user, "signal": signal }),
                        );
                    }
                }
            }
        }
        self.away = None;
        let rooms = self.session.voice_rooms().await?;
        for room in &rooms {
            let snapshot = self
                .realtime
                .request("voice:snapshot", json!(room.id))
                .await?;
            // One channel's trouble is not a reason to come back again.
            if let Err(error) = self.snapshot(snapshot).await {
                self.tell(ClientEvent::Problem(format!("{error:#}")));
            }
        }
        self.tell(ClientEvent::Rooms(rooms));
        Ok(())
    }

    /// Also after a reconnect: the same media instance keeps every connection up.
    async fn enter(&mut self) -> Result<()> {
        let Some(call) = &self.call else {
            return Ok(());
        };
        let answer = self
            .realtime
            .request(
                "voice:join",
                json!({ "mediaInstanceId": self.instance, "roomId": call.room, "media": media(call) }),
            )
            .await?;
        accepted("voice:join", &answer)?;
        if let Some(call) = self.call.as_mut() {
            // The server forgot this side's subscriptions with its old connection.
            call.subscribed.clear();
            call.entered = Instant::now();
        }
        Ok(())
    }

    fn leave(&mut self, reason: Option<String>) {
        let Some(call) = self.call.take() else { return };
        self.realtime.emit("voice:leave", json!(call.room));
        for (user, kind) in &call.watching {
            self.tell(ClientEvent::VideoGone {
                user: user.clone(),
                kind: *kind,
            });
        }
        if call.share.is_some() {
            self.tell(ClientEvent::Sharing(None));
        }
        self.tell(ClientEvent::Left(reason));
    }

    async fn send_media(&mut self) -> Result<()> {
        let Some(call) = &self.call else {
            return Ok(());
        };
        let answer = self
            .realtime
            .request(
                "voice:setMediaState",
                json!({ "roomId": call.room, "media": media(call) }),
            )
            .await?;
        accepted("voice:setMediaState", &answer)
    }

    /// An owner's mute and deafen are the server's word; only this side can keep them.
    fn apply_mute(&self) {
        let Some(call) = &self.call else { return };
        let moderation = self
            .members
            .get(&call.room)
            .and_then(|members| {
                members
                    .iter()
                    .find(|member| member.user.user_id == self.own)
            })
            .map(|member| member.moderation.clone())
            .unwrap_or_default();
        // An owner's deafen leaves the microphone alone; it has its own mute.
        call.audio
            .set_muted(call.muted || call.deafened || moderation.muted);
        call.audio
            .set_deafened(call.deafened || moderation.deafened);
    }

    /// Asks for what can be watched now. The server refuses the whole list over one
    /// member who has not come back yet.
    async fn subscribe(&mut self) -> Result<()> {
        let Some(call) = &self.call else {
            return Ok(());
        };
        let members = self
            .members
            .get(&call.room)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let ready: HashSet<_> = call
            .watching
            .iter()
            .filter(|(user, kind)| is_live(members, user, *kind) == Some(true))
            .cloned()
            .collect();
        if ready == call.subscribed {
            return Ok(());
        }
        let targets: Vec<Value> = ready
            .iter()
            .map(|(user, kind)| json!({ "publisherUserId": user, "kind": kind }))
            .collect();
        let answer = self
            .realtime
            .request(
                "voice:setVisualSubscriptions",
                json!({ "roomId": call.room, "targets": targets }),
            )
            .await?;
        accepted("voice:setVisualSubscriptions", &answer)?;
        if let Some(call) = self.call.as_mut() {
            call.subscribed = ready;
        }
        Ok(())
    }

    async fn stop_sharing(&mut self) -> Result<()> {
        let Some(call) = self.call.as_mut() else {
            return Ok(());
        };
        if call.share.take().is_none() {
            return Ok(());
        }
        self.tell(ClientEvent::Sharing(None));
        self.publish();
        self.send_media().await
    }

    /// Everyone gets the microphone. A share goes only to those who asked for it.
    fn streams_for(call: &Call, user: &str) -> Vec<LocalStream> {
        let wants_screen = call
            .viewers
            .get(user)
            .is_some_and(|kinds| kinds.contains(&MediaKind::Screen));
        let share = call.share.as_ref().filter(|_| wants_screen);
        std::iter::once(call.microphone.clone())
            .chain(share.map(|share| share.stream.clone()))
            .collect()
    }

    fn publish(&self) {
        let Some(call) = &self.call else { return };
        for user in call.peers.keys() {
            self.publish_to(user);
        }
    }

    fn publish_to(&self, user: &str) {
        let Some(call) = &self.call else { return };
        if let Some(peer) = call.peers.get(user) {
            let _ = peer
                .commands
                .send(connection::Command::Publish(Self::streams_for(call, user)));
        }
    }

    fn ensure_peer(&mut self, user: &str) -> Result<()> {
        let Some(call) = self.call.as_mut() else {
            return Ok(());
        };
        if user == self.own || call.peers.contains_key(user) {
            return Ok(());
        }
        self.generation += 1;
        let generation = self.generation;
        let (reports, name) = (self.reports.clone(), user.to_owned());
        let commands = Connection::spawn(
            &self.factory,
            call.ice_servers.clone(),
            &self.own,
            user,
            Self::streams_for(call, user),
            move |report| drop(reports.send((name.clone(), generation, report))),
        )?;
        call.peers.insert(
            user.into(),
            Peer {
                commands,
                generation,
                sound: HashMap::new(),
            },
        );
        Ok(())
    }

    fn report(&mut self, user: &str, generation: u64, report: Report) -> Result<()> {
        let Some(call) = self.call.as_mut() else {
            return Ok(());
        };
        let Some(peer) = call
            .peers
            .get_mut(user)
            .filter(|peer| peer.generation == generation)
        else {
            return Ok(());
        };
        match report {
            Report::Send(signal) => {
                if let Some(kept) = &mut self.away {
                    // An offer is sent again by the connection that still waits for it.
                    if matches!(signal, Signal::IceRestartRequest) {
                        kept.insert(user.into(), (generation, signal));
                    }
                    return Ok(());
                }
                self.realtime.emit(
                    "rtc:signal",
                    json!({ "roomId": call.room, "toUserId": user, "signal": signal }),
                );
            }
            Report::Track {
                kind,
                track: MediaStreamTrack::Audio(track),
            } => {
                let playing = call.audio.play(track, kind == MediaKind::Audio);
                if let Some(gain) = call.gains.get(&(user.to_owned(), kind)) {
                    playing.set_gain(*gain);
                }
                peer.sound.insert(kind, playing);
            }
            Report::Track {
                kind,
                track: MediaStreamTrack::Video(track),
            } => {
                let (events, name) = (self.events.clone(), user.to_owned());
                let video = Arc::new(Watching::start(track, move || {
                    let _ = events.send(ClientEvent::Picture {
                        user: name.clone(),
                        kind,
                    });
                }));
                self.tell(ClientEvent::Video {
                    user: user.into(),
                    kind,
                    video,
                });
            }
            Report::State(state) => self.tell(ClientEvent::PeerState {
                user: user.into(),
                state,
            }),
            Report::Replace {
                ask_peer,
                replay,
                mut queue,
            } => {
                call.peers.remove(user);
                self.ensure_peer(user)?;
                let Some(call) = &self.call else {
                    return Ok(());
                };
                let peer = &call.peers[user];
                // Signals sent while the old connection was going. Before a new offer
                // they still belonged to it.
                let mut signals: Vec<Signal> = replay.into_iter().collect();
                while let Ok(command) = queue.try_recv() {
                    if let connection::Command::Signal(signal) = command
                        && (!signals.is_empty() || matches!(signal, Signal::Offer { .. }))
                    {
                        signals.push(signal);
                    }
                }
                let offered = !signals.is_empty();
                for signal in signals {
                    let _ = peer.commands.send(connection::Command::Signal(signal));
                }
                if !offered {
                    let _ = peer.commands.send(connection::Command::Begin);
                    if ask_peer && !crate::signal::offers_first(&self.own, user) {
                        let generation = peer.generation;
                        if let Some(kept) = &mut self.away {
                            kept.insert(user.into(), (generation, Signal::RecoveryRequest));
                        } else {
                            self.realtime.emit(
                                "rtc:signal",
                                json!({ "roomId": call.room, "toUserId": user, "signal": Signal::RecoveryRequest }),
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    async fn message(&mut self, message: RealtimeEvent) -> Result<()> {
        match message {
            RealtimeEvent::Connected => {
                return self.recover().await;
            }
            RealtimeEvent::Disconnected => {
                self.recovery = None;
                self.away.get_or_insert_default();
                self.tell(ClientEvent::Offline);
            }
            RealtimeEvent::Refused(reason) => {
                log::info!("the server refused this session: {reason}");
                self.leave(None);
                self.tell(ClientEvent::SignedOut);
            }
            RealtimeEvent::Message(name, arguments) => {
                let argument = arguments.into_iter().next().unwrap_or(Value::Null);
                self.server_event(&name, argument).await?;
            }
        }
        Ok(())
    }

    async fn server_event(&mut self, name: &str, argument: Value) -> Result<()> {
        let in_call = |call: &Option<Call>| {
            call.as_ref()
                .is_some_and(|call| Some(call.room.as_str()) == argument["roomId"].as_str())
        };
        match name {
            "voice:snapshot" => self.snapshot(argument).await?,
            "voice:forceLeave" if in_call(&self.call) => {
                self.leave(Some(
                    argument["reason"].as_str().unwrap_or("removed").to_owned(),
                ));
            }
            // The server cannot move a member's connections, so a move is a request.
            "voice:moveTo" if self.call.is_some() => {
                let room: String = serde_json::from_value(argument["roomId"].clone())?;
                let kept = self.call.as_ref().map(|call| (call.muted, call.deafened));
                let (muted, deafened) = kept.unwrap_or_default();
                self.join(room, muted, deafened).await?;
            }
            "voice:visualSubscriberState" if in_call(&self.call) => {
                let viewer: String = serde_json::from_value(argument["viewerUserId"].clone())?;
                let kinds: HashSet<MediaKind> =
                    serde_json::from_value(argument["subscribedKinds"].clone())?;
                if let Some(call) = self.call.as_mut() {
                    call.viewers.insert(viewer.clone(), kinds);
                }
                self.ensure_peer(&viewer)?;
                self.publish_to(&viewer);
            }
            "rtc:signal" if in_call(&self.call) => {
                let from: String = serde_json::from_value(argument["fromUserId"].clone())?;
                let instance = argument["mediaInstanceId"].as_str();
                let Some(call) = self.call.as_mut() else {
                    return Ok(());
                };
                if let Some(instance) = instance {
                    let known = call
                        .instances
                        .entry(from.clone())
                        .or_insert_with(|| instance.into());
                    if known != instance {
                        return Ok(());
                    }
                }
                let signal: Signal = serde_json::from_value(argument["signal"].clone())?;
                self.ensure_peer(&from)?;
                if let Some(peer) = self.call.as_ref().and_then(|call| call.peers.get(&from)) {
                    let _ = peer.commands.send(connection::Command::Signal(signal));
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn snapshot(&mut self, snapshot: Value) -> Result<()> {
        let snapshot: Snapshot = serde_json::from_value(snapshot)?;
        self.members
            .insert(snapshot.room_id.clone(), snapshot.members.clone());
        self.tell(ClientEvent::Members {
            room: snapshot.room_id.clone(),
            members: snapshot.members.clone(),
        });
        let Some(call) = self.call.as_mut() else {
            return Ok(());
        };
        if call.room != snapshot.room_id || !snapshot.viewer_in_voice_room {
            return Ok(());
        }
        let present: HashSet<&str> = snapshot
            .members
            .iter()
            .map(|member| member.user.user_id.as_str())
            .collect();
        call.peers.retain(|user, _| present.contains(user.as_str()));
        call.instances
            .retain(|user, _| present.contains(user.as_str()));
        call.viewers
            .retain(|user, _| present.contains(user.as_str()));
        for member in &snapshot.members {
            let user = &member.user.user_id;
            if let Some(instance) = &member.media_instance_id
                && let Some(previous) = call.instances.insert(user.clone(), instance.clone())
                && previous != *instance
            {
                call.peers.remove(user);
            }
        }
        // A camera or share that stopped is over for everyone who watched it.
        let returning = call.entered.elapsed() < RETURN_GRACE;
        let over: Vec<_> = call
            .watching
            .iter()
            .filter(
                |(user, kind)| match is_live(&snapshot.members, user, *kind) {
                    Some(live) => !live,
                    None => !returning,
                },
            )
            .cloned()
            .collect();
        for (user, kind) in over {
            if let Some(call) = self.call.as_mut() {
                call.watching.remove(&(user.clone(), kind));
            }
            self.drop_visual(&user, kind);
        }
        for member in &snapshot.members {
            let user = &member.user.user_id;
            self.ensure_peer(user)?;
            if let Some(peer) = self.call.as_ref().and_then(|call| call.peers.get(user)) {
                let _ = peer.commands.send(connection::Command::Begin);
            }
        }
        self.apply_mute();
        self.subscribe().await
    }

    fn drop_visual(&mut self, user: &str, kind: MediaKind) {
        if kind == MediaKind::Screen
            && let Some(peer) = self.call.as_mut().and_then(|call| call.peers.get_mut(user))
        {
            peer.sound.remove(&kind);
        }
        self.tell(ClientEvent::VideoGone {
            user: user.into(),
            kind,
        });
    }

    async fn tick(&mut self) -> Result<()> {
        let Some(call) = self.call.as_mut() else {
            return Ok(());
        };
        if call
            .share
            .as_ref()
            .is_some_and(|share| share.ended.load(std::sync::atomic::Ordering::Acquire))
        {
            return self.stop_sharing().await;
        }
        if call.ice_refresh <= Instant::now() {
            return self.refresh_ice_servers().await;
        }
        if call.audio.microphone_level() > SPEAKING_LEVEL {
            call.last_loud = Some(Instant::now());
        }
        let speaking = call
            .last_loud
            .is_some_and(|at| at.elapsed() < SPEAKING_HOLD);
        if speaking != call.speaking {
            call.speaking = speaking;
            self.realtime.emit(
                "voice:setMediaState",
                json!({ "roomId": call.room, "media": { "speaking": speaking } }),
            );
        }
        Ok(())
    }

    async fn refresh_ice_servers(&mut self) -> Result<()> {
        let configuration: Result<Value> = self.session.get("/api/rtc/config").await;
        let Some(call) = self.call.as_mut() else {
            return Ok(());
        };
        call.ice_refresh = Instant::now() + Duration::from_secs(30);
        let configuration = match configuration {
            Ok(configuration) => configuration,
            Err(error) => {
                log::info!("could not renew the connection servers: {error:#}");
                return Ok(());
            }
        };
        call.ice_servers = parse_ice_servers(&configuration)?;
        call.ice_refresh = refresh_at(&configuration);
        for peer in call.peers.values() {
            let _ = peer
                .commands
                .send(connection::Command::IceServers(call.ice_servers.clone()));
        }
        Ok(())
    }

    async fn stats(&self) -> Vec<PeerStats> {
        let Some(call) = &self.call else {
            return Vec::new();
        };
        let mut all = Vec::new();
        for (user, peer) in &call.peers {
            let (answer, reports) = oneshot::channel();
            if peer
                .commands
                .send(connection::Command::Stats(answer))
                .is_err()
            {
                continue;
            }
            let Ok(Ok(reports)) = tokio::time::timeout(Duration::from_secs(2), reports).await
            else {
                continue;
            };
            let level = peer.sound.values().map(Playing::level).fold(0.0, f32::max);
            all.push(summarize(user, level, &reports));
        }
        all
    }
}

/// `None` when that member is not in the channel at all.
fn is_live(members: &[Member], user: &str, kind: MediaKind) -> Option<bool> {
    let member = members.iter().find(|member| member.user.user_id == user)?;
    Some(match kind {
        MediaKind::Camera => member.media.camera,
        MediaKind::Screen => member.media.screen,
        MediaKind::Audio => true,
    })
}

fn media(call: &Call) -> Value {
    json!({
        "mic": !call.muted && !call.deafened && call.audio.no_microphone.is_none(),
        "camera": false,
        "screen": call.share.is_some(),
        "deafened": call.deafened,
        "speaking": false,
    })
}

/// The server said no, as opposed to not answering.
#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

fn accepted(what: &str, answer: &Value) -> Result<()> {
    if answer["ok"].as_bool() != Some(true) {
        let reason = answer["error"].as_str().unwrap_or("unknown");
        return Err(Refused(format!("{what} was refused: {reason}")).into());
    }
    Ok(())
}

/// Halfway to the credentials' end. Without a relay there is nothing to renew.
fn refresh_at(configuration: &Value) -> Instant {
    let left = configuration["expiresAt"]
        .as_str()
        .and_then(|at| at.parse::<jiff::Timestamp>().ok())
        .map(|at| (at.as_second() - jiff::Timestamp::now().as_second()).max(0) as u64);
    let wait = left.map_or(24 * 60 * 60, |left| (left / 2).max(30));
    Instant::now() + Duration::from_secs(wait)
}

fn summarize(user: &str, level: f32, reports: &[RtcStats]) -> PeerStats {
    let mut stats = PeerStats {
        user: user.into(),
        audio_level: level,
        ..Default::default()
    };
    for report in reports {
        match report {
            RtcStats::InboundRtp(inbound) if inbound.stream.kind == "audio" => {
                stats.audio_packets += inbound.received.packets_received;
                stats.audio_concealed += inbound.inbound.concealed_samples as f64;
            }
            RtcStats::InboundRtp(inbound) => {
                stats.video_in += inbound.inbound.frames_decoded;
                stats.decoder = inbound.inbound.decoder_implementation.clone();
            }
            RtcStats::OutboundRtp(outbound) if outbound.stream.kind == "video" => {
                let sent = &outbound.outbound;
                stats.video_out += sent.frames_encoded;
                stats.video_out_height = sent.frame_height;
                stats.encode_ms =
                    sent.total_encode_time * 1000.0 / f64::from(sent.frames_encoded.max(1));
                stats.encoder = sent.encoder_implementation.clone();
                stats.limited_by = format!("{:?}", sent.quality_limitation_reason);
            }
            RtcStats::CandidatePair(pair) if pair.candidate_pair.nominated => {
                stats.available_kbps = pair.candidate_pair.available_outgoing_bitrate / 1000.0;
                stats.rtt_ms = pair.candidate_pair.current_round_trip_time * 1000.0;
            }
            _ => {}
        }
    }
    stats
}
