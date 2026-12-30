//! A signed-in member: which channels there are, who is in them, and the call.
//!
//! One task owns all of it. The interface sends commands and reads events, so
//! neither the window nor the headless test can reach the call's state directly.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use tokio::sync::{mpsc, oneshot};
use voxly_contract::{
    Answer, Refusal,
    events::{
        self, JoinVoice, LeaveVoice, RtcSignalSent, SendRtcSignal, ServerEvent, SetMediaState,
        SetPresenceChoice, SetPresenceStatus, SetVisualSubscriptions, VoiceSetMedia,
        VoiceSetVisualSubscriptions,
    },
    people::{
        AccountDeletedReason, MemberProfile, PresenceChoiceRequest, PresenceChoiceState,
        PresenceStatus, PublicUser,
    },
    requests::{
        ChangeNickname, GetMemberProfile, GetRtcConfig, GetServers, NicknameChange, RtcIceServer,
    },
    rooms::JoinedServer,
    signal::{MediaKind, PeerSignal, should_initiate_peer_connection},
    version::Outdated,
    voice::{
        VisualTarget, VoiceForceLeaveReason, VoiceJoinRequest, VoiceMediaChange, VoiceMediaState,
        VoiceMemberState, VoiceSnapshot,
    },
};
use voxly_media::{
    audio::{Audio, Devices, Playing},
    connection::{self, Connection, LocalStream, Report},
    libwebrtc::{
        media_stream_track::MediaStreamTrack,
        peer_connection::PeerConnectionState,
        peer_connection_factory::{
            IceServer, PeerConnectionFactory, native::PeerConnectionFactoryExt,
        },
    },
    stats::{PeerStats, summarize},
    video::{Share, Watching},
};
use voxly_platform::{
    activity::{self, Activity, Watch},
    capture::Source,
};

use crate::{
    health,
    idle::{self, Idle},
    known::Channels,
    lists::Lists,
    realtime::{Realtime, RealtimeEvent},
    roster::Roster,
    session::{self, Session, Standing, Why},
};

const SPEAKING_LEVEL: f32 = 0.012;
const SPEAKING_HOLD: Duration = Duration::from_millis(300);
/// Before trying again to come back to a channel the server did not answer about.
const RECOVERY_RETRY: Duration = Duration::from_secs(2);
/// After this side returns to the channel, the others may still be on their way back.
const RETURN_GRACE: Duration = Duration::from_secs(15);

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
    Share {
        source: Source,
        sound: bool,
    },
    StopSharing,
    /// Asks for a Server's channels again, unless the list has only just arrived.
    Refresh(String),
    SignOut,
    /// What this window sees of the member. The rest of the computer is looked at here.
    Activity(Activity),
    /// The server answers with the Status and until when.
    SetStatus(PresenceChoiceRequest),
    /// What a Profile card says of somebody in a Server.
    AskProfile {
        server: String,
        user: String,
        answer: oneshot::Sender<Profiled>,
    },
    /// The Servers as they are now, for whoever edits something in each. `None` if they did
    /// not arrive.
    AskServers(oneshot::Sender<Option<Vec<JoinedServer>>>),
    /// The member's own nickname in one Server. Without one, the account nickname shows
    /// there. The answer says whether it was saved; the new name comes as news.
    SetNickname {
        server: String,
        nickname: Option<String>,
        answer: oneshot::Sender<bool>,
    },
    Stats(oneshot::Sender<Vec<PeerStats>>),
}

/// The answer to `AskProfile`.
pub enum Profiled {
    Here(MemberProfile),
    /// They are no longer in that Server.
    Former,
    /// It can be asked again.
    Failed,
}

/// How a call ended that the member did not leave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removed {
    By(VoiceForceLeaveReason),
    /// The server refused the return after a lost connection.
    NotLetBack,
}

pub enum ClientEvent {
    /// The Servers, in the order of the rail. Whatever belongs to another one is gone.
    Servers(Vec<JoinedServer>),
    /// All the channels of one Server that the member may see.
    Channels {
        server: String,
        channels: Channels,
    },
    /// Who is in one Server, whatever about them changed.
    Roster {
        server: String,
        roster: Roster,
    },
    /// The Status the member picked, here or on another Device.
    Status(PresenceChoiceState),
    /// Every list has arrived since the last connect.
    Listed,
    /// The channels of that Server did not arrive, or the Servers themselves. They are
    /// asked for again.
    Late(Option<String>),
    Members {
        room: String,
        members: Vec<VoiceMemberState>,
        /// When the Call began, for those who may enter.
        started: Option<Instant>,
    },
    Connection(health::Connection),
    /// An owner's move is a join that keeps the member's own mute and deafen.
    Joined {
        room: String,
        muted: bool,
        deafened: bool,
    },
    /// Without a reason, the member left by themselves or is on the way to another channel.
    Left(Option<Removed>),
    /// The channel asked for could not be joined.
    NotJoined,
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
    /// This app and the server can no longer work together. The call is over.
    Outdated(Outdated),
    /// The session is over, here too. Nothing comes after this.
    SignedOut(Why),
    /// The server could not be asked, so the member is still signed in.
    SignOutFailed,
    /// The Status the member picked did not get through, so it is as it was.
    StatusFailed,
    Problem(String),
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
    lists: Lists,
    call: Option<Call>,
    /// When to try again after a reconnect that did not get through.
    recovery: Option<Instant>,
    /// From a lost socket until the channel is joined again. The server refuses
    /// signals in between, so each member's last request waits here.
    away: Option<HashMap<String, (u64, PeerSignal)>>,
    /// Where the answer goes when the server is asked whether the session still stands.
    standings: mpsc::UnboundedSender<Standing>,
    asking: bool,
    signed_out: Option<Why>,
    idle: Idle,
    watch: Watch,
    connected: bool,
}

impl Client {
    pub fn start(
        session: Session,
        user: PublicUser,
        devices: Devices,
    ) -> (
        mpsc::UnboundedSender<ClientCommand>,
        mpsc::UnboundedReceiver<ClientEvent>,
    ) {
        let (commands, queue) = mpsc::unbounded_channel();
        let (events, incoming) = mpsc::unbounded_channel();
        let (reports, reported) = mpsc::unbounded_channel();
        let (standings, answers) = mpsc::unbounded_channel();
        let (realtime, messages) = Realtime::connect(session.clone());
        let messages = health::watch(realtime.clone(), messages, events.clone());
        let lists = Lists::new(session.clone(), realtime.clone(), events.clone());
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
            lists,
            call: None,
            recovery: None,
            away: None,
            standings,
            asking: false,
            signed_out: None,
            idle: Idle::new(Instant::now(), Watch::is_machine_wide()),
            watch: Watch::default(),
            connected: false,
        };
        tokio::spawn(client.run(queue, messages, reported, answers));
        (commands, incoming)
    }

    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<ClientCommand>,
        mut messages: mpsc::UnboundedReceiver<RealtimeEvent>,
        mut reports: mpsc::UnboundedReceiver<(String, u64, Report)>,
        mut answers: mpsc::UnboundedReceiver<Standing>,
    ) {
        let mut tick = tokio::time::interval(Duration::from_millis(100));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut look = tokio::time::interval(activity::LOOK_EVERY);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let lists_at = self.lists.wake();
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
                Some(standing) = answers.recv() => {
                    self.asking = false;
                    if let Standing::Over(why) = standing {
                        self.signed_out = Some(why);
                    }
                    Ok(())
                }
                () = tokio::time::sleep_until(self.recovery.unwrap_or_else(Instant::now).into()),
                    if self.recovery.is_some() => self.recover().await,
                fetched = self.lists.next() => self.lists.take(fetched),
                () = tokio::time::sleep_until(lists_at.unwrap_or_else(Instant::now).into()),
                    if lists_at.is_some() => {
                    self.lists.woke();
                    Ok(())
                }
                _ = look.tick() => {
                    if let Some(activity) = self.watch.look() {
                        self.hear_activity(activity);
                    }
                    let timeout = idle::timeout(&self.lists.known);
                    if self.idle.check(Instant::now(), timeout) {
                        self.idle_turned();
                    }
                    Ok(())
                }
                _ = tick.tick(), if self.call.is_some() => self.tick().await,
            };
            if let Err(error) = result {
                if session::refused(&error).is_some() {
                    self.ask_standing();
                } else {
                    let text = self.session.without_address(&format!("{error:#}"));
                    self.tell(ClientEvent::Problem(text));
                }
            }
            if self.signed_out.is_some() {
                break;
            }
        }
        self.leave(None);
        if let Some(why) = self.signed_out {
            self.tell(ClientEvent::SignedOut(why));
        }
        // Give the leave a moment to go out before the socket goes with this task.
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    /// One question whose answer goes to whoever asked, so that nothing else waits for it.
    /// An error is here only for what it says about the session.
    fn beside<A>(&self, ask: impl FnOnce(Session) -> A)
    where
        A: Future<Output = Result<()>> + Send + 'static,
    {
        let (session, standings) = (self.session.clone(), self.standings.clone());
        let asking = ask(session.clone());
        tokio::spawn(async move {
            if let Err(error) = asking.await {
                let text = session.without_address(&format!("{error:#}"));
                log::info!("a question was not answered: {text}");
                if session::refused(&error).is_some() {
                    let _ = standings.send(session.standing().await);
                }
            }
        });
    }

    /// Beside everything else: a lost connection has to come back meanwhile.
    fn ask_standing(&mut self) {
        if !std::mem::replace(&mut self.asking, true) {
            let (session, answer) = (self.session.clone(), self.standings.clone());
            tokio::spawn(async move { answer.send(session.standing().await) });
        }
    }

    fn tell(&self, event: ClientEvent) {
        let _ = self.events.send(event);
    }

    async fn command(&mut self, command: ClientCommand) -> Result<()> {
        match command {
            ClientCommand::Join(room) => {
                let joined = self.join(room, false, false).await;
                if joined.is_err() {
                    self.tell(ClientEvent::NotJoined);
                }
                joined
            }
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
            ClientCommand::Refresh(server) => {
                self.lists.refresh(server);
                Ok(())
            }
            ClientCommand::SignOut => {
                // The call goes on until the server has answered.
                let session = self.session.clone();
                let (answer, events) = (self.standings.clone(), self.events.clone());
                tokio::spawn(async move {
                    if let Err(error) = session.sign_out().await {
                        let text = session.without_address(&format!("{error:#}"));
                        log::info!("signing out did not reach the server: {text}");
                        let _ = events.send(ClientEvent::SignOutFailed);
                    } else {
                        let _ = answer.send(Standing::Over(Why::ByMember));
                    }
                });
                Ok(())
            }
            ClientCommand::Activity(activity) => {
                self.hear_activity(activity);
                Ok(())
            }
            ClientCommand::SetStatus(status) => {
                let (realtime, events) = (self.realtime.clone(), self.events.clone());
                self.beside(async move |_| {
                    let asked = match realtime.request::<SetPresenceChoice>(&status).await {
                        Ok(Answer::Yes(kept)) => Ok(kept.state),
                        Ok(Answer::No(_)) => Err(anyhow!("the Status was refused")),
                        Err(error) => Err(error),
                    };
                    let _ = events.send(match &asked {
                        Ok(state) => ClientEvent::Status(state.clone()),
                        Err(_) => ClientEvent::StatusFailed,
                    });
                    asked.map(|_| ())
                });
                Ok(())
            }
            ClientCommand::AskProfile {
                server,
                user,
                answer,
            } => {
                self.beside(async move |session| {
                    let asked = session
                        .ask_about_member::<GetMemberProfile>(&server, &user, &())
                        .await;
                    let (said, asked) = match asked {
                        Ok(found) => (Profiled::Here(found.profile), Ok(())),
                        Err(error) if session::is_reason(&error, "member_not_found") => {
                            (Profiled::Former, Ok(()))
                        }
                        Err(error) => (Profiled::Failed, Err(error)),
                    };
                    let _ = answer.send(said);
                    asked
                });
                Ok(())
            }
            ClientCommand::AskServers(answer) => {
                self.beside(async move |session| {
                    let asked = session.ask::<GetServers>(&()).await;
                    let (servers, asked) = match asked {
                        Ok(found) => (Some(found.servers), Ok(())),
                        Err(error) => (None, Err(error)),
                    };
                    let _ = answer.send(servers);
                    asked
                });
                Ok(())
            }
            ClientCommand::SetNickname {
                server,
                nickname,
                answer,
            } => {
                let own = self.own.clone();
                self.beside(async move |session| {
                    let change = NicknameChange { nickname };
                    let asked = session
                        .ask_about_member::<ChangeNickname>(&server, &own, &change)
                        .await;
                    let _ = answer.send(asked.is_ok());
                    asked.map(|_| ())
                });
                Ok(())
            }
            ClientCommand::Stats(answer) => {
                let _ = answer.send(self.stats().await);
                Ok(())
            }
        }
    }

    fn hear_activity(&mut self, activity: Activity) {
        if self.idle.hear(activity, Instant::now()) {
            self.idle_turned();
        }
    }

    fn idle_turned(&self) {
        if self.connected {
            self.say_whether_idle();
        }
    }

    fn say_whether_idle(&self) {
        self.realtime
            .emit::<SetPresenceStatus>(&if self.idle.is_idle() {
                PresenceStatus::Idle
            } else {
                PresenceStatus::Online
            });
    }

    async fn join(&mut self, room: String, muted: bool, deafened: bool) -> Result<()> {
        self.leave(None);
        self.away = None;
        let configuration = self.session.ask::<GetRtcConfig>(&()).await?;
        let audio = Audio::open(self.devices)?;
        let no_microphone = audio.no_microphone.clone();
        let id = format!("voxly-microphone-{}", uuid::Uuid::new_v4());
        let track = self
            .factory
            .create_audio_track(&format!("{id}-track"), audio.microphone().clone());
        self.call = Some(Call {
            room: room.clone(),
            ice_refresh: refresh_at(configuration.expires_at),
            ice_servers: ice_servers(configuration.ice_servers),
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
            muted,
            deafened,
            speaking: false,
            last_loud: None,
        });
        self.lists.known.set_joined(Some(room.clone()));
        self.apply_mute();
        if let Err(error) = self.enter().await {
            self.call = None;
            self.lists.known.set_joined(None);
            // The server may have let this side in without the answer arriving.
            self.realtime.emit::<LeaveVoice>(&room);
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
    /// What does not work yet is tried again, and the member reads of none of it: the
    /// window shows how the connection is.
    async fn recover(&mut self) -> Result<()> {
        self.recovery = None;
        if let Err(error) = self.catch_up().await {
            if let Some(outdated) = error.downcast_ref::<Outdated>() {
                self.leave(None);
                self.tell(ClientEvent::Outdated(*outdated));
                return Ok(());
            }
            if error.is::<Refused>() {
                log::info!("not let back into the call: {error}");
                self.leave(Some(Removed::NotLetBack));
                // Out of the call, the channels still have to load.
                self.recovery = Some(Instant::now());
                return Ok(());
            }
            self.recovery = Some(Instant::now() + RECOVERY_RETRY);
            if session::refused(&error).is_some() {
                return Err(error);
            }
            let text = self.session.without_address(&format!("{error:#}"));
            log::info!("not everything is back yet: {text}");
        }
        Ok(())
    }

    /// The call, the version the server has by now, and the lists.
    async fn catch_up(&mut self) -> Result<()> {
        // The server may have been updated in between. Asked beside the return to the
        // call, which cannot wait for it.
        let session = self.session.clone();
        let check = tokio::spawn(async move { session.check_version().await });
        let returned = self.return_to_call().await;
        let checked = check.await?;
        // It may also be why the return failed, and then trying again cannot help.
        if checked.as_ref().is_err_and(|error| error.is::<Outdated>()) {
            return checked;
        }
        returned?;
        checked?;
        self.lists.fetch_all();
        Ok(())
    }

    async fn return_to_call(&mut self) -> Result<()> {
        self.enter().await?;
        if self.call.is_some() {
            let kept = self.away.take().unwrap_or_default();
            if let Some(call) = &self.call {
                for (user, peer) in &call.peers {
                    let _ = peer.commands.send(connection::Command::Rejoined);
                    if let Some((_, signal)) = kept
                        .get(user)
                        .filter(|(generation, _)| *generation == peer.generation)
                    {
                        self.send_signal(&call.room, user, signal.clone());
                    }
                }
            }
        }
        self.away = None;
        Ok(())
    }

    /// Also after a reconnect: the same media instance keeps every connection up.
    async fn enter(&mut self) -> Result<()> {
        let Some(call) = &self.call else {
            return Ok(());
        };
        let answer = self
            .realtime
            .request::<JoinVoice>(&VoiceJoinRequest {
                media_instance_id: Some(self.instance.clone()),
                room_id: call.room.clone(),
                media: media(call),
            })
            .await?;
        accepted::<JoinVoice, _, _>(answer)?;
        if let Some(call) = self.call.as_mut() {
            // The server forgot this side's subscriptions with its old connection.
            call.subscribed.clear();
            call.entered = Instant::now();
        }
        Ok(())
    }

    fn leave(&mut self, reason: Option<Removed>) {
        let Some(call) = self.call.take() else { return };
        self.realtime.emit::<LeaveVoice>(&call.room);
        self.lists.known.set_joined(None);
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
            .request::<SetMediaState>(&VoiceSetMedia {
                room_id: call.room.clone(),
                media: media(call).into(),
            })
            .await?;
        accepted::<SetMediaState, _, _>(answer)
    }

    fn send_signal(&self, room: &str, user: &str, signal: PeerSignal) {
        self.realtime.emit::<SendRtcSignal>(&RtcSignalSent {
            room_id: room.into(),
            to_user_id: user.into(),
            signal,
        });
    }

    /// An owner's mute and deafen are the server's word; only this side can keep them.
    fn apply_mute(&self) {
        let Some(call) = &self.call else { return };
        let members = self.lists.known.people(&call.room);
        let moderation = members
            .iter()
            .find(|member| member.user.user_id == self.own)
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
        let members = self.lists.known.people(&call.room);
        let ready: HashSet<_> = call
            .watching
            .iter()
            .filter(|(user, kind)| is_live(members, user, *kind) == Some(true))
            .cloned()
            .collect();
        if ready == call.subscribed {
            return Ok(());
        }
        let targets = ready
            .iter()
            .filter_map(|(user, kind)| {
                Some(VisualTarget {
                    publisher_user_id: user.clone(),
                    kind: kind.visual()?,
                })
            })
            .collect();
        let answer = self
            .realtime
            .request::<SetVisualSubscriptions>(&VoiceSetVisualSubscriptions {
                room_id: call.room.clone(),
                targets,
            })
            .await?;
        accepted::<SetVisualSubscriptions, _, _>(answer)?;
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
                    if matches!(signal, PeerSignal::IceRestartRequest) {
                        kept.insert(user.into(), (generation, signal));
                    }
                    return Ok(());
                }
                let room = call.room.clone();
                self.send_signal(&room, user, signal);
            }
            Report::Track {
                kind,
                track: MediaStreamTrack::Audio(track),
            } => {
                let playing = call.audio.play(track, kind == MediaKind::Audio);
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
                let mut signals: Vec<PeerSignal> = replay.into_iter().collect();
                while let Ok(command) = queue.try_recv() {
                    if let connection::Command::Signal(signal) = command
                        && (!signals.is_empty() || matches!(signal, PeerSignal::Offer { .. }))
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
                    if ask_peer && !should_initiate_peer_connection(&self.own, user) {
                        let generation = peer.generation;
                        if let Some(kept) = &mut self.away {
                            kept.insert(user.into(), (generation, PeerSignal::RecoveryRequest));
                        } else {
                            self.send_signal(&call.room, user, PeerSignal::RecoveryRequest);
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
                self.connected = true;
                // The server takes whoever connects for somebody who is there.
                if self.idle.is_idle() {
                    self.say_whether_idle();
                }
                return self.recover().await;
            }
            RealtimeEvent::Disconnected => {
                self.connected = false;
                self.recovery = None;
                self.away.get_or_insert_default();
                self.lists.stop();
                self.ask_standing();
            }
            RealtimeEvent::Message(name, arguments) => {
                let payload = arguments.into_iter().next().unwrap_or_default();
                match ServerEvent::read(&name, payload) {
                    Some(Ok(event)) => self.server_event(event).await?,
                    Some(Err(unreadable)) => log::warn!("{unreadable}"),
                    // A newer server may have events this app has never heard of.
                    None => {}
                }
            }
        }
        Ok(())
    }

    async fn server_event(&mut self, event: ServerEvent) -> Result<()> {
        self.lists.hear(&event);
        let in_call = |room: &str| self.call.as_ref().is_some_and(|call| call.room == room);
        match event {
            ServerEvent::VoiceSnapshot(snapshot) => self.snapshot(snapshot).await?,
            ServerEvent::PresenceChoice(status) => self.tell(ClientEvent::Status(status)),
            // The server ends the connection next, and would then only say "refused".
            ServerEvent::AccountDeleted(deleted) => {
                let why = match deleted.reason {
                    AccountDeletedReason::RequestApproved => Why::DeletionApproved,
                    AccountDeletedReason::OwnerInitiated => Why::DeletedByOwner,
                    AccountDeletedReason::Unknown(_) => Why::Revoked,
                };
                self.session.end(why);
                self.signed_out = Some(why);
            }
            ServerEvent::VoiceForceLeave(left) if in_call(&left.room_id) => {
                self.leave(Some(Removed::By(left.reason)));
            }
            // The server cannot move a member's connections, so a move is a request.
            ServerEvent::VoiceMoveTo(target) => {
                let kept = self.call.as_ref().map(|call| (call.muted, call.deafened));
                if let Some((muted, deafened)) = kept {
                    self.join(target.room_id, muted, deafened).await?;
                }
            }
            ServerEvent::VoiceVisualSubscriberState(state) if in_call(&state.room_id) => {
                let viewer = state.viewer_user_id;
                let kinds = state.subscribed_kinds.into_iter().map(MediaKind::from);
                if let Some(call) = self.call.as_mut() {
                    call.viewers.insert(viewer.clone(), kinds.collect());
                }
                self.ensure_peer(&viewer)?;
                self.publish_to(&viewer);
            }
            ServerEvent::RtcSignal(received) if in_call(&received.room_id) => {
                self.signal(received)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn signal(&mut self, received: events::RtcSignalReceived) -> Result<()> {
        let from = received.from_user_id;
        let Some(call) = self.call.as_mut() else {
            return Ok(());
        };
        if let Some(instance) = received.media_instance_id {
            let known = call
                .instances
                .entry(from.clone())
                .or_insert_with(|| instance.clone());
            if *known != instance {
                return Ok(());
            }
        }
        self.ensure_peer(&from)?;
        if let Some(peer) = self.call.as_ref().and_then(|call| call.peers.get(&from)) {
            let _ = peer
                .commands
                .send(connection::Command::Signal(received.signal));
        }
        Ok(())
    }

    async fn snapshot(&mut self, snapshot: VoiceSnapshot) -> Result<()> {
        self.lists.set_voice(&snapshot);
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
            self.realtime.emit::<SetMediaState>(&VoiceSetMedia {
                room_id: call.room.clone(),
                media: VoiceMediaChange {
                    speaking: Some(speaking),
                    ..VoiceMediaChange::default()
                },
            });
        }
        if speaking {
            self.hear_activity(Activity::Input);
        }
        Ok(())
    }

    async fn refresh_ice_servers(&mut self) -> Result<()> {
        let configuration = self.session.ask::<GetRtcConfig>(&()).await;
        let Some(call) = self.call.as_mut() else {
            return Ok(());
        };
        call.ice_refresh = Instant::now() + Duration::from_secs(30);
        let configuration = match configuration {
            Ok(configuration) => configuration,
            Err(error) => {
                let reason = self.session.without_address(&format!("{error:#}"));
                log::info!("could not renew the connection servers: {reason}");
                return Ok(());
            }
        };
        call.ice_refresh = refresh_at(configuration.expires_at);
        call.ice_servers = ice_servers(configuration.ice_servers);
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
fn is_live(members: &[VoiceMemberState], user: &str, kind: MediaKind) -> Option<bool> {
    let member = members.iter().find(|member| member.user.user_id == user)?;
    Some(match kind {
        MediaKind::Camera => member.media.camera,
        MediaKind::Screen => member.media.screen,
        MediaKind::Audio => true,
    })
}

fn media(call: &Call) -> VoiceMediaState {
    VoiceMediaState {
        mic: !call.muted && !call.deafened && call.audio.no_microphone.is_none(),
        camera: false,
        screen: call.share.is_some(),
        deafened: call.deafened,
        speaking: false,
    }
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

fn accepted<E, T, W>(answer: Answer<T, Refusal<W>>) -> Result<()>
where
    E: events::Acknowledged<Answer = Answer<T, Refusal<W>>>,
    W: std::fmt::Display,
{
    match answer {
        Answer::Yes(_) => Ok(()),
        Answer::No(refusal) => {
            Err(Refused(format!("{} was refused: {}", E::NAME, refusal.error)).into())
        }
    }
}

fn ice_servers(servers: Vec<RtcIceServer>) -> Vec<IceServer> {
    servers
        .into_iter()
        .map(|server| IceServer {
            urls: server.urls.into(),
            username: server.username.unwrap_or_default(),
            password: server.credential.unwrap_or_default(),
        })
        .collect()
}

fn refresh_at(expires_at: Option<i64>) -> Instant {
    Instant::now() + renew_in(expires_at, jiff::Timestamp::now().as_second())
}

/// Halfway to the credentials' end, in seconds since 1970. Without a relay there is
/// nothing to renew.
fn renew_in(expires_at: Option<i64>, now: i64) -> Duration {
    let wait = expires_at.map_or(24 * 60 * 60, |end| (end.saturating_sub(now) / 2).max(30));
    Duration::from_secs(wait.unsigned_abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_credentials_are_renewed_halfway_to_their_end() {
        let now = 1_798_550_000;
        assert_eq!(renew_in(Some(now + 3600), now), Duration::from_secs(1800));
        assert_eq!(renew_in(Some(now - 5), now), Duration::from_secs(30));
        assert_eq!(renew_in(None, now), Duration::from_secs(24 * 60 * 60));
    }
}
