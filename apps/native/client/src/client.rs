//! A signed-in member: which channels there are, who is in them, and the call.
//!
//! One task owns all of it. The interface sends commands and reads events, so
//! neither the window nor the headless test can reach the call's state directly.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use tokio::sync::{mpsc, oneshot};
use voxly_contract::{
    Answer,
    events::{ProbeConnection, ServerEvent, SetPresenceChoice, SetPresenceStatus},
    people::{
        AccountDeletedReason, MemberProfile, PresenceChoiceRequest, PresenceChoiceState,
        PresenceStatus, PublicUser,
    },
    requests::{ChangeNickname, GetMemberProfile, GetServers, NicknameChange},
    rooms::JoinedServer,
    signal::MediaKind,
    version::Outdated,
    voice::VoiceMemberState,
};
use voxly_media::{
    devices::{End, There},
    recovery::Link,
    stats::PeerStats,
    video::Watching,
};
use voxly_platform::{
    activity::{self, Activity, Watch},
    capture::Source,
    shortcuts::Draft,
};

use crate::{
    call::{CallTrouble, Happened, MicrophoneTest, OwnVoice, Removed, Voice},
    health,
    idle::{self, Idle},
    known::Channels,
    lists::Lists,
    realtime::{Realtime, RealtimeEvent},
    roster::Roster,
    session::{self, Session, Standing, Why},
    sound::{Setup, SoundSettings},
};

/// Before asking again for what the server did not answer about.
const RECOVERY_RETRY: Duration = Duration::from_secs(2);
/// For the server to hear that the member left. Windows ends a program that does not answer.
const LAST_WORDS: Duration = Duration::from_secs(1);
/// For the reason of a refusal to arrive, which goes over another connection.
const REASON_PATIENCE: Duration = Duration::from_secs(2);
/// How often to look whether the member speaks, as the web client does.
const LISTEN_EVERY: Duration = Duration::from_millis(25);

pub enum ClientCommand {
    Join(String),
    Leave,
    Mute(bool),
    Deafen(bool),
    /// How everything is to sound from now on.
    Sound(SoundSettings),
    /// Whether to say which devices there are, now and whenever that changes.
    ListDevices(bool),
    /// Lets the member hear their own microphone, and nobody else.
    TestMicrophone(bool),
    /// The member chooses a shortcut, or no longer does. Meanwhile what they press does nothing
    /// else here. Each time has a number of its own, for what is said of it.
    RecordShortcut(Option<u32>),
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
    /// Asks whether the link with that `launch` carries an Invite.
    AskAboutLink(String),
    /// The program ends. The answer comes once the server knows that the member left, or
    /// cannot be told.
    Finish(oneshot::Sender<()>),
}

/// The answer to `AskProfile`.
pub enum Profiled {
    Here(MemberProfile),
    /// They are no longer in that Server.
    Former,
    /// It can be asked again.
    Failed,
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
        voice: OwnVoice,
    },
    /// The member's own microphone and headset, whoever changed them.
    Voice(OwnVoice),
    /// Everything about the call that does not work now.
    Troubles(Vec<CallTrouble>),
    /// The answer to `ListDevices`.
    Devices(There),
    /// Whether the picked device opened. Told when it did not, and the one before is still in
    /// use, and once it does after all.
    Picked(End, bool),
    MicrophoneTest(MicrophoneTest),
    /// What the member pressed so far while they choose a shortcut.
    Recorded {
        recording: u32,
        draft: Option<Draft>,
    },
    /// The choosing ended by itself, and whether it never began: nobody can listen here.
    NotRecording {
        recording: u32,
        failed: bool,
    },
    /// Without a reason, the member left by themselves or is on the way to another channel.
    Left(Option<Removed>),
    /// The channel asked for could not be joined.
    NotJoined,
    /// The connection to one member. `None` once there is none.
    PeerLink {
        user: String,
        link: Option<Link>,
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
    /// The link carries an Invite. Nothing is said of one that does not, or that nobody could
    /// say anything about.
    LinkIsInvite,
    Problem(String),
}

pub struct Client {
    session: Session,
    realtime: Realtime,
    own: String,
    events: mpsc::UnboundedSender<ClientEvent>,
    lists: Lists,
    voice: Voice,
    versions: mpsc::UnboundedSender<Result<()>>,
    /// When to ask for the server's version and the lists again.
    recovery: Option<Instant>,
    /// Where the answer goes when the server is asked whether the session still stands.
    standings: mpsc::UnboundedSender<Standing>,
    asking: bool,
    signed_out: Option<Why>,
    /// The server refuses the session. If it says why, it does so until then.
    refused_until: Option<Instant>,
    /// Who waits for the end.
    ending: Option<oneshot::Sender<()>>,
    idle: Idle,
    watch: Watch,
    connected: bool,
}

impl Client {
    pub fn start(
        session: Session,
        user: PublicUser,
        sound: impl Into<Setup>,
    ) -> (
        mpsc::UnboundedSender<ClientCommand>,
        mpsc::UnboundedReceiver<ClientEvent>,
    ) {
        let (commands, queue) = mpsc::unbounded_channel();
        let (events, incoming) = mpsc::unbounded_channel();
        let (happened, happens) = mpsc::unbounded_channel();
        let (versions, versioned) = mpsc::unbounded_channel();
        let (standings, answers) = mpsc::unbounded_channel();
        let (realtime, messages) = Realtime::connect(session.clone());
        let messages = health::watch(realtime.clone(), messages, events.clone());
        let lists = Lists::new(session.clone(), realtime.clone(), events.clone());
        let voice = Voice::new(
            session.clone(),
            realtime.clone(),
            user.id.clone(),
            sound.into(),
            events.clone(),
            happened,
        );
        let client = Self {
            session,
            realtime,
            own: user.id,
            events,
            lists,
            voice,
            versions,
            recovery: None,
            standings,
            asking: false,
            signed_out: None,
            refused_until: None,
            ending: None,
            idle: Idle::new(Instant::now(), Watch::is_machine_wide()),
            watch: Watch::default(),
            connected: false,
        };
        tokio::spawn(client.run(queue, messages, happens, versioned, answers));
        (commands, incoming)
    }

    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<ClientCommand>,
        mut messages: mpsc::UnboundedReceiver<RealtimeEvent>,
        mut happens: mpsc::UnboundedReceiver<Happened>,
        mut versions: mpsc::UnboundedReceiver<Result<()>>,
        mut answers: mpsc::UnboundedReceiver<Standing>,
    ) {
        let mut tick = tokio::time::interval(Duration::from_millis(100));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut listen = tokio::time::interval(LISTEN_EVERY);
        listen.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut look = tokio::time::interval(activity::LOOK_EVERY);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let lists_at = self.lists.wake();
            let hold_ends = self.voice.hold_ends();
            let result = tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => self.command(command),
                    None => break,
                },
                message = messages.recv() => match message {
                    Some(message) => {
                        self.message(message);
                        Ok(())
                    }
                    None => break,
                },
                Some(happened) = happens.recv() => {
                    let result = self.voice.happened(happened);
                    result.or_else(|error| self.quietly(error))
                },
                Some(checked) = versions.recv() => self.checked(checked),
                Some(standing) = answers.recv() => {
                    self.asking = false;
                    match standing {
                        // The server says why and ends the connection, in this order.
                        Standing::Over(Why::Revoked) if self.connected => {
                            let until = Instant::now() + REASON_PATIENCE;
                            self.refused_until.get_or_insert(until);
                        }
                        Standing::Over(why) => self.signed_out = Some(why),
                        _ => {}
                    }
                    Ok(())
                }
                () = tokio::time::sleep_until(self.refused_until.unwrap_or_else(Instant::now).into()),
                    if self.refused_until.is_some() => {
                    self.signed_out = Some(Why::Revoked);
                    Ok(())
                }
                () = tokio::time::sleep_until(self.recovery.unwrap_or_else(Instant::now).into()),
                    if self.recovery.is_some() => {
                    self.check_version();
                    Ok(())
                }
                fetched = self.lists.next() => self.lists.take(fetched),
                () = tokio::time::sleep_until(lists_at.unwrap_or_else(Instant::now).into()),
                    if lists_at.is_some() => {
                    self.lists.woke();
                    Ok(())
                }
                () = tokio::time::sleep_until(hold_ends.unwrap_or_else(Instant::now).into()),
                    if hold_ends.is_some() => {
                    self.voice.end_hold();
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
                    self.park();
                    Ok(())
                }
                _ = tick.tick(), if self.voice.is_busy() => {
                    self.voice.tick(&mut self.lists.known);
                    Ok(())
                }
                _ = listen.tick(), if self.voice.is_in_a_call() => {
                    if self.voice.begins_to_speak() {
                        self.hear_activity(Activity::Input);
                    }
                    Ok(())
                }
            };
            if let Err(error) = result {
                if session::refused(&error).is_some() {
                    self.ask_standing();
                } else {
                    let text = self.session.without_address(&format!("{error:#}"));
                    self.tell(ClientEvent::Problem(text));
                }
            }
            if self.signed_out.is_some() || self.ending.is_some() {
                break;
            }
        }
        self.voice.end(&mut self.lists.known);
        if let Some(why) = self.signed_out {
            self.tell(ClientEvent::SignedOut(why));
        } else if self.connected {
            // The socket goes with this task. Whatever is answered now was asked after the leave.
            let heard = self.realtime.request::<ProbeConnection>(&());
            let _ = tokio::time::timeout(LAST_WORDS, heard).await;
        }
        if let Some(ending) = self.ending {
            let _ = ending.send(());
        }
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

    fn command(&mut self, command: ClientCommand) -> Result<()> {
        match command {
            ClientCommand::Join(room) => self.voice.join(room, &self.lists.known),
            ClientCommand::Leave => self.voice.leave(None, &mut self.lists.known),
            ClientCommand::Mute(muted) => self.voice.mute(muted),
            ClientCommand::Deafen(deafened) => self.voice.deafen(deafened),
            ClientCommand::Sound(settings) => self.voice.set_sound(settings),
            ClientCommand::ListDevices(on) => self.voice.list_devices(on),
            ClientCommand::TestMicrophone(on) => self.voice.test_microphone(on),
            ClientCommand::RecordShortcut(recording) => self.voice.record_shortcut(recording),
            ClientCommand::Watch { user, kind, on } => {
                self.voice.watch(user, kind, on, &self.lists.known);
            }
            ClientCommand::Share { source, sound } => return self.voice.share(source, sound),
            ClientCommand::StopSharing => self.voice.stop_sharing(),
            ClientCommand::Refresh(server) => {
                self.lists.refresh(server);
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
            }
            ClientCommand::Activity(activity) => {
                self.hear_activity(activity);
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
            }
            ClientCommand::Stats(answer) => self.voice.stats(answer),
            ClientCommand::AskAboutLink(launch) => {
                let events = self.events.clone();
                self.beside(async move |session| {
                    if session.is_invite(&launch).await? {
                        let _ = events.send(ClientEvent::LinkIsInvite);
                    }
                    Ok(())
                });
            }
            ClientCommand::Finish(answer) => self.ending = Some(answer),
        }
        Ok(())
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

    /// Whoever has been away for long goes where nobody expects an answer.
    fn park(&mut self) {
        let known = &self.lists.known;
        if self.voice.can_be_moved()
            && let Some(room) = self.idle.moves_to(Instant::now(), known)
        {
            log::info!("nobody has been at this computer for long: to the AFK room");
            self.voice.move_to(room.to_owned(), known);
        }
    }

    /// The server may have been updated since this side saw it last. Beside the return to
    /// the call, which cannot wait for it.
    fn check_version(&mut self) {
        self.recovery = None;
        let (session, versions) = (self.session.clone(), self.versions.clone());
        tokio::spawn(async move { versions.send(session.check_version().await) });
    }

    /// What does not work yet is tried again, and the member reads of none of it: the
    /// window shows how the connection is.
    fn checked(&mut self, checked: Result<()>) -> Result<()> {
        let Err(error) = checked else {
            if self.connected {
                self.lists.fetch_all();
            }
            return Ok(());
        };
        if let Some(outdated) = error.downcast_ref::<Outdated>() {
            self.voice.leave(None, &mut self.lists.known);
            self.tell(ClientEvent::Outdated(*outdated));
            return Ok(());
        }
        if self.connected {
            self.recovery = Some(Instant::now() + RECOVERY_RETRY);
        }
        self.quietly(error)
    }

    fn message(&mut self, message: RealtimeEvent) {
        match message {
            RealtimeEvent::Connected => {
                self.connected = true;
                // The channel first: the server only holds a place for so long.
                self.voice.connected(&mut self.lists.known);
                // The server takes whoever connects for somebody who is there.
                if self.idle.is_idle() {
                    self.say_whether_idle();
                }
                self.check_version();
            }
            RealtimeEvent::Disconnected { on_purpose } => {
                self.connected = false;
                self.recovery = None;
                self.voice.disconnected(on_purpose);
                self.lists.stop();
                if self.refused_until.is_some() {
                    self.signed_out = Some(Why::Revoked);
                } else {
                    self.ask_standing();
                }
            }
            RealtimeEvent::Answered(ticket, answer) => {
                self.voice.answered(ticket, answer, &mut self.lists.known);
            }
            RealtimeEvent::Interrupted(so) => self.voice.interrupted(so),
            RealtimeEvent::Message(name, arguments) => {
                let payload = arguments.into_iter().next().unwrap_or_default();
                match ServerEvent::read(&name, payload) {
                    Some(Ok(event)) => self.server_event(event),
                    Some(Err(unreadable)) => log::warn!("{unreadable}"),
                    // A newer server may have events this app has never heard of.
                    None => {}
                }
            }
        }
    }

    fn server_event(&mut self, event: ServerEvent) {
        self.lists.hear(&event);
        match event {
            ServerEvent::VoiceSnapshot(snapshot) => {
                self.lists.set_voice(&snapshot);
                self.voice.snapshot(&snapshot, &self.lists.known);
            }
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
            ServerEvent::VoiceForceLeave(left) => {
                let known = &mut self.lists.known;
                self.voice.removed(&left.room_id, left.reason, known);
            }
            // The server cannot move a member's connections, so a move is a request.
            ServerEvent::VoiceMoveTo(target) => {
                self.voice.move_to(target.room_id, &self.lists.known);
            }
            ServerEvent::VoiceVisualSubscriberState(state) => {
                let kinds = state.subscribed_kinds.into_iter().map(MediaKind::from);
                self.voice
                    .viewer(&state.room_id, state.viewer_user_id, kinds.collect());
            }
            ServerEvent::RtcSignal(received) => self.voice.signal(received),
            _ => {}
        }
    }

    /// Trouble that is tried again by itself is for the log, unless it is about the session.
    fn quietly(&self, error: anyhow::Error) -> Result<()> {
        if session::refused(&error).is_some() {
            return Err(error);
        }
        let text = self.session.without_address(&format!("{error:#}"));
        log::info!("not everything is there yet: {text}");
        Ok(())
    }
}
