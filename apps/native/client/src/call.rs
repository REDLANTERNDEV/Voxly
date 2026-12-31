//! The call: who the member is connected to, what they send, and how it survives.
//!
//! The client's task owns it, and nothing here waits. Whatever takes time comes back as
//! something that `Happened`, or as the server's answer in its place among the news. So the
//! newest word is always the one that counts, and a press never finds the call busy.

use std::{
    collections::{HashMap, HashSet},
    mem,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use anyhow::Result;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use voxly_contract::{
    Answer,
    events::{
        Acknowledged, ClientEvent as _, JoinVoice, LeaveVoice, RtcSignalReceived, RtcSignalSent,
        SendRtcSignal, SetMediaState, SetVisualSubscriptions, VoiceSetMedia,
        VoiceSetVisualSubscriptions,
    },
    requests::{GetRtcConfig, RtcConfigResponse},
    signal::{MediaKind, PeerSignal, should_initiate_peer_connection},
    voice::{
        OwnVoiceState, VisualTarget, VoiceForceLeaveReason, VoiceJoinError, VoiceJoinRequest,
        VoiceMediaChange, VoiceMediaState, VoiceMemberState, VoiceSetMediaError, VoiceSnapshot,
    },
};
use voxly_media::{
    audio::{self, Audio, Playing},
    connection::{self, Connection, LocalStream, Report},
    devices::{Change, End, Unheard},
    libwebrtc::{
        media_stream_track::MediaStreamTrack,
        peer_connection_factory::{PeerConnectionFactory, native::PeerConnectionFactoryExt},
    },
    recovery::{History, Link},
    stats::{PeerStats, summarize},
    video::{Share, Watching},
};
use voxly_platform::{
    capture::Source,
    shortcuts::{Action, Binding, Heard, Listening, Wanted},
};

use crate::{
    client::ClientEvent,
    controls::{Controls, Unmuted},
    cues::{Cue, Cues},
    held::Held,
    holds::Holds,
    known::Known,
    outage::{Due, Outage},
    realtime::Realtime,
    relays::Relays,
    session::Session,
    shortcuts::MicrophoneMode,
    sound::{Setup, SoundSettings, gain},
};

/// After this side returns to the channel, the others may still be on their way back.
const RETURN_GRACE: Duration = Duration::from_secs(15);
/// For the server's answer, and for what a join waits for before it asks.
const PATIENCE: Duration = Duration::from_secs(5);
/// A connection that cannot even be made is not tried all the time.
const MAKE_AGAIN: Duration = Duration::from_secs(5);
/// For speakers that open only for a cue.
const OPENING: Duration = Duration::from_secs(2);

/// How a call ended that the member did not leave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removed {
    By(VoiceForceLeaveReason),
    /// The return after a lost connection was refused, or took too long.
    NotLetBack,
}

/// The member's own microphone and headset, as the window shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnVoice {
    /// Whether the others can hear the member.
    pub heard: bool,
    /// Whether they could, as far as mute, deafen and the locks go. With push to talk that is
    /// not the same.
    pub on: bool,
    /// By the member themselves.
    pub deafened: bool,
    pub owner_muted: bool,
    pub owner_deafened: bool,
    /// Nobody is heard in the AFK room.
    pub locked: bool,
}

/// What does not work, for as long as it does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallTrouble {
    NotJoined,
    /// It was in use, and is gone.
    MicrophoneLost,
    Microphone(Unheard),
    NoSpeakers,
    /// The server did not let the member back in yet.
    NotBack,
    /// What the member watched is not back yet.
    NotWatching,
    /// The server did not take the change, so it is as it was.
    Deafen,
    /// Nobody can listen for them.
    Shortcuts,
}

/// The member listens to their own microphone, and is deafened for as long as that takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MicrophoneTest {
    #[default]
    Off,
    Starting,
    Listening,
    /// It ended by itself.
    Failed(Unheard),
}

/// How far a test of the microphone is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Testing {
    /// In a call the member is deafened first, and the server knows.
    Deafening,
    Opening,
    Listening,
}

/// What the client's task hands on to the call.
pub(crate) enum Happened {
    Relays(Result<RtcConfigResponse>),
    Sound(u64, Change),
    Peer(String, u64, Report),
    Keys(u64, Heard),
}

struct Asked {
    ticket: u64,
    what: What,
    until: Instant,
}

enum What {
    Enter,
    Return(VoiceMediaState),
    Media(VoiceMediaState),
    Watch(HashSet<(String, MediaKind)>),
}

/// A channel the server has not let the member into yet. Until then the call before it, if
/// there is one, goes on.
struct Joining {
    room: String,
    controls: Controls,
    instance: String,
    /// What the server was told of the member's media, once it was asked.
    sent: Option<VoiceMediaState>,
    since: Instant,
}

struct Sound {
    number: u64,
    audio: Audio,
    microphone: LocalStream,
    /// The device was asked for, and not given back.
    in_use: bool,
    /// How often it was asked for without an answer yet. Only the last one counts.
    asks: u32,
    /// The last request is still wanted.
    is_opening: bool,
    /// The member hears the microphone themselves.
    is_monitored: bool,
}

/// A connection that is over, and whose next one has to wait.
struct Rest {
    until: Instant,
    ask_peer: bool,
    history: History,
}

struct Peer {
    /// Names the connection, or the wait for the next one.
    generation: u64,
    commands: Option<mpsc::UnboundedSender<connection::Command>>,
    rest: Option<Rest>,
    sound: HashMap<MediaKind, Playing>,
    speaks: bool,
    /// An owner muted them. They are not heard here, whatever they may still send.
    silenced: bool,
}

impl Peer {
    fn tell(&self, command: connection::Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }
}

struct Call {
    room: String,
    controls: Controls,
    /// Names this side's media, so that others can tell a reconnect from a restart.
    instance: String,
    /// Asked of the server. The member stays deafened until it says yes.
    undeafening: bool,
    /// What the server knows of the member's media, if it took it.
    told: Option<VoiceMediaState>,
    /// The server took the member for deafened when it answered last.
    was_deafened: bool,
    /// Only a test of the microphone did it, and it is to be taken back after that.
    deafened_for_test: bool,
    share: Option<Share>,
    /// Captured already, and not allowed yet.
    starting: Option<Share>,
    peers: HashMap<String, Peer>,
    instances: HashMap<String, String>,
    viewers: HashMap<String, HashSet<MediaKind>>,
    watching: HashSet<(String, MediaKind)>,
    /// The part of `watching` the server has accepted.
    subscribed: HashSet<(String, MediaKind)>,
    asking_for: Option<HashSet<(String, MediaKind)>>,
    entered: Instant,
    speaking: bool,
}

/// What the member's keys are watched for.
#[derive(Default, PartialEq, Eq)]
enum Watched {
    #[default]
    Nothing,
    Shortcuts(Vec<(Action, Binding)>),
    Recording(u32),
}

#[derive(Default)]
struct Troubles {
    join: bool,
    microphone: Option<CallTrouble>,
    speakers: bool,
    back: Option<CallTrouble>,
    deafen: bool,
    shortcuts: bool,
}

pub(crate) struct Voice {
    session: Session,
    realtime: Realtime,
    own: String,
    setup: Setup,
    factory: PeerConnectionFactory,
    events: mpsc::UnboundedSender<ClientEvent>,
    happened: mpsc::UnboundedSender<Happened>,
    /// For tickets, connections and sounds alike.
    numbers: u64,
    relays: Relays,
    /// There for as long as something needs it, and not only in a call.
    sound: Option<Sound>,
    /// Somebody wants to know which devices there are.
    lists_devices: bool,
    test: Option<Testing>,
    test_failed: Option<Unheard>,
    cues: Cues,
    /// Those that were played already, ready to play again. `None` for one without a sound.
    ready: HashMap<Cue, Option<audio::Cue>>,
    /// Until when a cue may still be heard.
    rings: Option<Instant>,
    joining: Option<Joining>,
    /// A channel the server may still hold the member in, while on this side they are not.
    strayed: Option<String>,
    /// The program may have died in a call, and nobody has said goodbye there.
    may_owe_goodbye: bool,
    call: Option<Call>,
    outage: Outage,
    held: HashMap<String, Held>,
    asked: Vec<Asked>,
    is_connected: bool,
    holds: Holds,
    /// Whether the shortcuts let the member through now.
    is_let_through: bool,
    recording: Option<u32>,
    watched: Watched,
    listening: Option<(u64, Listening)>,
    troubles: Troubles,
    /// What the window was told.
    shown: (OwnVoice, Vec<CallTrouble>, MicrophoneTest),
}

fn wall() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn is_afk(known: &Known, room: &str) -> bool {
    known.room(room).is_some_and(|room| room.is_afk)
}

impl Voice {
    pub fn new(
        session: Session,
        realtime: Realtime,
        own: String,
        setup: Setup,
        events: mpsc::UnboundedSender<ClientEvent>,
        happened: mpsc::UnboundedSender<Happened>,
    ) -> Self {
        let mut holds = Holds::default();
        holds.set_mode(setup.settings.shortcuts.mode());
        Self {
            session,
            realtime,
            own,
            setup,
            factory: PeerConnectionFactory::default(),
            events,
            happened,
            numbers: 0,
            relays: Relays::default(),
            sound: None,
            lists_devices: false,
            test: None,
            test_failed: None,
            cues: Cues::default(),
            ready: HashMap::new(),
            rings: None,
            joining: None,
            strayed: None,
            may_owe_goodbye: true,
            call: None,
            outage: Outage::default(),
            held: HashMap::new(),
            asked: Vec::new(),
            is_connected: false,
            is_let_through: holds.let_through(),
            holds,
            recording: None,
            watched: Watched::Nothing,
            listening: None,
            troubles: Troubles::default(),
            shown: Default::default(),
        }
    }

    fn tell(&self, event: ClientEvent) {
        let _ = self.events.send(event);
    }

    fn number(&mut self) -> u64 {
        self.numbers += 1;
        self.numbers
    }

    fn ask<E: Acknowledged>(&mut self, sent: &E::Sent, what: What) {
        let ticket = self.number();
        self.realtime.ask::<E>(sent, ticket);
        self.asked.push(Asked {
            ticket,
            what,
            until: Instant::now() + PATIENCE,
        });
    }

    /// Whether there is anything to look after between the news.
    pub fn is_busy(&self) -> bool {
        self.call.is_some() || self.joining.is_some() || self.sound.is_some()
    }

    pub fn is_in_a_call(&self) -> bool {
        self.call.is_some()
    }

    /// Whether a member who is away may be moved now.
    pub fn can_be_moved(&self) -> bool {
        self.call.is_some() && self.joining.is_none() && self.outage.is_settled()
    }

    pub fn is_in(&self, room: &str) -> bool {
        self.call.as_ref().is_some_and(|call| call.room == room)
    }

    // Into a channel, and out of it.

    /// The member picked it: they want to be heard there, whatever they were before.
    pub fn join(&mut self, room: String, known: &Known) {
        if self.is_in(&room) {
            return;
        }
        let mut controls = match &self.call {
            Some(call) => call.controls.switching(),
            None => Controls::joining(true, false),
        };
        controls.lock_room(is_afk(known, &room));
        self.begin(room, controls);
    }

    /// Somebody else picked it, or a long absence did. The member keeps what they had.
    pub fn move_to(&mut self, room: String, known: &Known) {
        if self.is_in(&room) {
            return;
        }
        if let Some(call) = &self.call {
            let controls = call.controls.moving(is_afk(known, &room));
            self.begin(room, controls);
        }
    }

    fn begin(&mut self, room: String, controls: Controls) {
        self.stop_joining();
        self.troubles.join = false;
        if self.troubles.microphone != Some(CallTrouble::MicrophoneLost) {
            self.troubles.microphone = None;
        }
        if !self.is_connected {
            return self.not_joined();
        }
        if let Err(error) = self.open_sound() {
            log::warn!("no sound can be made: {error:#}");
            return self.not_joined();
        }
        self.joining = Some(Joining {
            room,
            controls,
            instance: uuid::Uuid::new_v4().to_string(),
            sent: None,
            since: Instant::now(),
        });
        self.renew_relays();
        self.use_microphone();
        self.go_on_joining();
        self.show();
    }

    fn open_sound(&mut self) -> Result<()> {
        if self.sound.is_some() {
            return Ok(());
        }
        let number = self.number();
        let happened = self.happened.clone();
        let (devices, picked) = (self.setup.devices.clone(), self.setup.settings.picked());
        let audio = Audio::open_with(devices, picked, move |change| {
            let _ = happened.send(Happened::Sound(number, change));
        })?;
        if self.lists_devices {
            audio.list_devices(true);
        }
        let id = format!("voxly-microphone-{}", uuid::Uuid::new_v4());
        let track = self
            .factory
            .create_audio_track(&format!("{id}-track"), audio.microphone().clone());
        self.sound = Some(Sound {
            number,
            audio,
            microphone: LocalStream {
                id,
                kind: MediaKind::Audio,
                tracks: vec![track.into()],
            },
            in_use: false,
            asks: 0,
            is_opening: false,
            is_monitored: false,
        });
        self.set_levels();
        Ok(())
    }

    fn close_unused_sound(&mut self) {
        let is_ringing = self.rings.is_some_and(|until| Instant::now() < until);
        if self.call.is_none()
            && self.joining.is_none()
            && self.test.is_none()
            && !self.lists_devices
            && !is_ringing
        {
            self.sound = None;
            self.rings = None;
            // The next one says anew whether it can be heard.
            self.troubles.speakers = false;
            self.show();
        }
    }

    /// Asks the server once the microphone and the relays have had their time.
    fn go_on_joining(&mut self) {
        let is_waiting_for_relays = self.relays.is_asking() && !self.relays.is_fresh(wall());
        let is_let_through = self.holds.let_through_anew();
        let Some(joining) = self
            .joining
            .as_mut()
            .filter(|joining| joining.sent.is_none())
        else {
            return;
        };
        let is_ready = !joining.controls.is_opening() && !is_waiting_for_relays;
        if !is_ready && joining.since.elapsed() < PATIENCE {
            return;
        }
        let media = told(&joining.controls, is_let_through);
        joining.sent = Some(media.clone());
        let request = VoiceJoinRequest {
            media_instance_id: Some(joining.instance.clone()),
            room_id: joining.room.clone(),
            media,
        };
        self.ask::<JoinVoice>(&request, What::Enter);
    }

    /// Forgets a join that is not over. The server may let the member in all the same.
    fn stop_joining(&mut self) {
        if let Some(joining) = self.joining.take()
            && joining.sent.is_some()
        {
            self.strayed = Some(joining.room);
        }
        self.asked
            .retain(|asked| !matches!(asked.what, What::Enter));
    }

    /// Tells the server that the member is not there, as soon as it can hear it.
    fn say_goodbye(&mut self, room: String) {
        if self.is_connected {
            self.realtime.emit::<LeaveVoice>(&room);
        } else {
            self.strayed = Some(room);
        }
    }

    fn not_joined(&mut self) {
        self.stop_joining();
        if let Some(room) = self.strayed.take() {
            self.say_goodbye(room);
            if self.is_connected && self.call.is_some() {
                // Letting the member in there took them out of the channel they are in.
                let now = Instant::now();
                self.outage.lost(now, false);
                self.outage.connected(now);
            }
        }
        self.troubles.join = true;
        self.use_microphone();
        self.show();
        self.close_unused_sound();
        self.tell(ClientEvent::NotJoined);
    }

    fn entered(&mut self, own: &VoiceMemberState, known: &mut Known) {
        let Some(joining) = self.joining.take() else {
            return;
        };
        self.strayed = None;
        let mut undeafened = false;
        let mut deafened_for_test = false;
        if let Some(old) = self.call.take() {
            undeafened = old.undeafening || !old.controls.is_deafened();
            deafened_for_test = old.deafened_for_test;
            self.put_away(old);
            self.tell(ClientEvent::Left(None));
        }
        self.outage.restored();
        self.troubles.back = None;
        self.asked.clear();
        self.holds.cut();
        if self.troubles.shortcuts {
            // Another channel is another try.
            self.watched = Watched::Nothing;
        }
        let mut controls = joining.controls;
        // Whatever changed since then is still to be said.
        let media = told(&controls, self.holds.let_through());
        let is_unchanged = joining.sent.as_ref() == Some(&media);
        controls.entered(&own.moderation, is_afk(known, &joining.room));
        if is_unchanged {
            controls.answered(media.mic, &own.media, &own.moderation);
        }
        known.set_joined(Some(joining.room.clone()));
        self.call = Some(Call {
            room: joining.room.clone(),
            // Pressed on the way here, and the server has the last word on it.
            undeafening: undeafened && controls.is_deafened(),
            deafened_for_test: deafened_for_test && controls.is_deafened(),
            controls,
            instance: joining.instance,
            told: joining.sent,
            was_deafened: own.media.deafened,
            share: None,
            starting: None,
            peers: HashMap::new(),
            instances: HashMap::new(),
            viewers: HashMap::new(),
            watching: HashSet::new(),
            subscribed: HashSet::new(),
            asking_for: None,
            entered: Instant::now(),
            speaking: false,
        });
        self.set_apart_for_test();
        self.use_microphone();
        self.shown.0 = self.own_voice();
        self.tell(ClientEvent::Joined {
            room: joining.room,
            voice: self.shown.0,
        });
        self.show();
        self.send_media();
    }

    /// Ends what belongs to a call, without a word to the server.
    fn put_away(&mut self, call: Call) {
        self.held.clear();
        self.nothing_to_see(&call.watching, call.share);
    }

    fn nothing_to_see(&self, watching: &HashSet<(String, MediaKind)>, share: Option<Share>) {
        for (user, kind) in watching.iter().cloned() {
            self.tell(ClientEvent::VideoGone { user, kind });
        }
        if share.is_some() {
            self.tell(ClientEvent::Sharing(None));
        }
    }

    pub fn leave(&mut self, reason: Option<Removed>, known: &mut Known) {
        let was_joining = self.joining.is_some();
        self.stop_joining();
        self.end_call(reason, known);
        if was_joining {
            self.tell(ClientEvent::NotJoined);
        }
    }

    /// The client ends, and nobody is there to hear a cue to its end.
    pub fn end(&mut self, known: &mut Known) {
        self.setup.settings.cues.on = false;
        self.recording = None;
        self.test = None;
        self.lists_devices = false;
        self.leave(None, known);
    }

    /// The server took the member out of a channel. One they are on the way to stays.
    pub fn removed(&mut self, room: &str, reason: VoiceForceLeaveReason, known: &mut Known) {
        if self.is_in(room) {
            self.end_call(Some(Removed::By(reason)), known);
        }
    }

    fn end_call(&mut self, reason: Option<Removed>, known: &mut Known) {
        if let Some(room) = self.strayed.take() {
            self.say_goodbye(room);
        }
        self.outage.restored();
        self.asked.retain(|asked| matches!(asked.what, What::Enter));
        self.troubles = Troubles::default();
        if let Some(call) = self.call.take() {
            self.say_goodbye(call.room.clone());
            known.set_joined(None);
            self.put_away(call);
            self.tell(ClientEvent::Left(reason));
        }
        self.go_on_testing();
        self.use_microphone();
        self.show();
        self.close_unused_sound();
    }

    // The microphone and the headset.

    /// An owner may have muted the member since the connection was lost, so nobody goes live
    /// before they are back.
    ///
    /// On the way into another channel the press counts there, too.
    pub fn mute(&mut self, muted: bool) {
        if self.test.is_some() {
            return;
        }
        let is_away = self.outage.is_away();
        let Some(call) = self.call.as_mut() else {
            return;
        };
        let on_the_way = self.joining.as_mut().map(|joining| &mut joining.controls);
        if muted && call.controls.mute() {
            on_the_way.map(Controls::mute);
        } else if !muted && !is_away && call.controls.unmute() != Unmuted::Refused {
            on_the_way.map(Controls::unmute);
        } else {
            return;
        }
        self.changed();
    }

    pub fn deafen(&mut self, deafened: bool) {
        if self.test.is_some() {
            return;
        }
        let is_away = self.outage.is_away();
        let Some(call) = self.call.as_mut() else {
            return;
        };
        if deafened {
            call.deafened_for_test = false;
            call.undeafening = false;
            call.controls.deafen(true);
            if let Some(joining) = self.joining.as_mut() {
                joining.controls.deafen(true);
            }
        } else if is_away || !call.controls.clone().deafen(false) {
            return;
        } else {
            call.undeafening = true;
        }
        self.changed();
    }

    /// After whatever may have changed what is heard or said. The sound first.
    fn changed(&mut self) {
        self.go_on_testing();
        self.use_microphone();
        self.show();
        self.send_media();
    }

    /// Makes the microphone and deafen follow the controls, the shortcuts that are held, and a
    /// test. Nothing else touches either.
    fn use_microphone(&mut self) {
        self.watch_keys();
        let is_on = self.is_on();
        if !is_on {
            // Whatever silenced the member, holding on to a key does not undo it.
            self.holds.cut();
        }
        self.is_let_through = self.lets_through();
        let is_heard = is_on && self.is_let_through;
        let Some(sound) = self.sound.as_mut() else {
            return;
        };
        let is_monitored = self.test == Some(Testing::Listening);
        if sound.is_monitored && !is_monitored {
            sound.audio.listen_to_microphone(false);
        }
        let call = self.call.as_ref().map(|call| &call.controls);
        let is_apart = self.test.is_some();
        sound.audio.set_muted(!is_heard);
        let is_deafened = call.is_some_and(|controls| is_apart || !controls.hears_members());
        sound.audio.set_deafened(is_deafened);
        let joining = self.joining.as_ref().map(|joining| &joining.controls);
        let all = || call.into_iter().chain(joining);
        let is_opening = all().any(Controls::is_opening) || self.test == Some(Testing::Opening);
        if is_opening && !sound.is_opening {
            sound.in_use = true;
            sound.asks += 1;
            sound.audio.open_microphone();
        }
        sound.is_opening = is_opening;
        let is_used = all().any(Controls::uses_microphone)
            || matches!(self.test, Some(Testing::Opening | Testing::Listening));
        if sound.in_use && !is_used {
            sound.in_use = false;
            sound.audio.close_microphone();
        }
        if is_monitored && !sound.is_monitored {
            sound.audio.listen_to_microphone(true);
        }
        sound.is_monitored = is_monitored;
    }

    /// Whether the member would be heard without the shortcuts. During a test nobody hears them,
    /// whatever the controls say meanwhile.
    fn is_on(&self) -> bool {
        let is_heard = |call: &Call| call.controls.is_heard();
        self.test.is_none() && self.call.as_ref().is_some_and(is_heard)
    }

    /// While the server is away nobody goes live: an owner may have muted the member since.
    fn lets_through(&self) -> bool {
        self.holds.let_through() && (self.is_let_through || !self.outage.is_away())
    }

    // The shortcuts.

    /// In a call with a shortcut, or while the member chooses one. Otherwise nobody looks at a
    /// key.
    fn watch_keys(&mut self) {
        let used = self.setup.settings.shortcuts.used();
        let watched = if let Some(recording) = self.recording {
            Watched::Recording(recording)
        } else if self.call.is_some() && !used.is_empty() {
            Watched::Shortcuts(used)
        } else {
            Watched::Nothing
        };
        if self.watched == watched {
            return;
        }
        self.troubles.shortcuts = false;
        self.listening = None;
        self.holds.cut();
        let wanted = match &watched {
            Watched::Nothing => {
                self.holds.is_unwatched();
                None
            }
            Watched::Shortcuts(all) => Some(Wanted::Shortcuts(all.clone())),
            Watched::Recording(_) => Some(Wanted::Recording),
        };
        self.watched = watched;
        if let Some(wanted) = wanted {
            let number = self.number();
            let happened = self.happened.clone();
            let listening = self.setup.keys.listen(wanted, move |heard| {
                let _ = happened.send(Happened::Keys(number, heard));
            });
            self.listening = Some((number, listening));
        }
    }

    fn keys_changed(&mut self, heard: Heard) {
        let now = Instant::now();
        match heard {
            // While the member records one, push to mute stays as it was. Without its shortcut
            // it stays silent.
            Heard::Ready { .. } if self.recording.is_some() || !self.has_its_shortcut() => {}
            Heard::Ready { is_muting } => self.holds.mute(now, is_muting),
            Heard::Failed => {
                self.holds.is_unwatched();
                if self.recording.is_some() {
                    self.recording_ended(true);
                } else {
                    self.troubles.shortcuts = true;
                }
            }
            Heard::NotRecording => self.recording_ended(false),
            Heard::Recorded(draft) => {
                if let Some(recording) = self.recording {
                    self.tell(ClientEvent::Recorded { recording, draft });
                }
                return;
            }
            Heard::Still => return self.holds.is_still_held(now),
            Heard::Watching => {
                if !self.holds.is_watched(now) {
                    return;
                }
            }
            Heard::Pressed(Action::Mute) => return self.turn_mute(),
            Heard::Pressed(Action::Deafen) => return self.turn_deafen(),
            Heard::Pressed(Action::PushToTalk) => {
                if self.may_press() && self.is_on() {
                    self.holds.talk(now);
                }
            }
            Heard::Pressed(Action::PushToMute) => self.holds.mute(now, true),
            Heard::Released(Action::PushToTalk) => {
                let delay = self.setup.settings.shortcuts.release_delay();
                self.holds
                    .stop_talking(now, Duration::from_millis(delay.into()));
            }
            Heard::Lost(Action::PushToTalk) => self.holds.cut(),
            Heard::Released(Action::PushToMute) | Heard::Lost(Action::PushToMute) => {
                self.holds.mute(now, false);
            }
            Heard::Released(_) | Heard::Lost(_) => return,
        }
        self.changed();
    }

    fn has_its_shortcut(&self) -> bool {
        self.setup.settings.shortcuts.is_complete()
    }

    /// Whether the buttons in the dock could be pressed, too, and no test is still to be taken
    /// back.
    fn may_press(&self) -> bool {
        let is_apart = |call: &Call| self.test.is_some() || call.deafened_for_test;
        let is_apart = self.call.as_ref().is_none_or(is_apart);
        !is_apart && self.is_connected && !self.outage.is_away()
    }

    /// Unlike the button, it never opens a microphone.
    fn turn_mute(&mut self) {
        if !self.may_press() {
            return;
        }
        let is_on = self.is_on();
        if is_on || self.all_controls().all(|controls| controls.is_live()) {
            self.mute(is_on);
        }
    }

    fn turn_deafen(&mut self) {
        let Some(call) = self.call.as_ref().filter(|_| self.may_press()) else {
            return;
        };
        if !call.controls.moderation().deafened {
            let is_deafened = call.controls.is_deafened() && !call.undeafening;
            self.deafen(!is_deafened);
        }
    }

    /// While the member chooses a shortcut none of them does anything.
    pub fn record_shortcut(&mut self, recording: Option<u32>) {
        if mem::replace(&mut self.recording, recording) != recording {
            self.changed();
        }
    }

    fn recording_ended(&mut self, failed: bool) {
        if let Some(recording) = self.recording.take() {
            self.tell(ClientEvent::NotRecording { recording, failed });
        }
    }

    /// When a held shortcut ends by itself.
    pub fn hold_ends(&self) -> Option<Instant> {
        self.holds.ends()
    }

    pub fn end_hold(&mut self) {
        self.holds.end_what_is_due(Instant::now());
        self.changed();
    }

    // A test of the microphone.

    /// In a call it deafens the member, and afterwards takes back that and nothing else.
    pub fn test_microphone(&mut self, on: bool) {
        if on && self.test.is_some() {
            return;
        }
        self.test_failed = None;
        self.test = None;
        if on {
            if let Err(error) = self.open_sound() {
                log::warn!("no sound can be made: {error:#}");
                self.test_failed = Some(Unheard::Unavailable);
                return self.show();
            }
            self.test = Some(Testing::Deafening);
            self.set_apart_for_test();
        }
        self.changed();
        self.close_unused_sound();
    }

    fn set_apart_for_test(&mut self) {
        if self.test.is_some()
            && let Some(call) = self.call.as_mut()
        {
            // Also for whoever asked to hear again, and has no answer yet.
            call.deafened_for_test |=
                mem::take(&mut call.undeafening) || !call.controls.is_deafened();
            call.controls.deafen(true);
        }
    }

    /// The next step of a test, once the one before is done, or what is left to do after it.
    fn go_on_testing(&mut self) {
        let is_away = self.outage.is_away();
        let Some(call) = self.call.as_mut() else {
            if self.test == Some(Testing::Deafening) {
                self.test = Some(Testing::Opening);
            }
            return;
        };
        if !call.controls.is_deafened() {
            // The server refused it.
            self.test = None;
        }
        match self.test {
            Some(Testing::Deafening) if call.was_deafened => self.test = Some(Testing::Opening),
            Some(_) => {}
            // While an owner deafens the member, or the server is away, it waits. An answer that
            // is lost with the connection is asked for again after the return.
            None if call.deafened_for_test && !is_away && call.controls.clone().deafen(false) => {
                call.undeafening = true;
            }
            None => {}
        }
        if !call.controls.is_deafened() {
            call.deafened_for_test = false;
        }
    }

    fn end_test(&mut self, why: Unheard) {
        self.test = None;
        self.test_failed = Some(why);
    }

    // How it all sounds.

    pub fn set_sound(&mut self, settings: SoundSettings) {
        let before = mem::replace(&mut self.setup.settings, settings).picked();
        let now = self.setup.settings.picked();
        if let Some(sound) = &self.sound {
            if before.microphone != now.microphone {
                sound.audio.pick(End::Microphone, now.microphone);
            }
            if before.speakers != now.speakers {
                sound.audio.pick(End::Speakers, now.speakers);
            }
        }
        self.set_levels();
        self.holds.set_mode(self.setup.settings.shortcuts.mode());
        self.changed();
    }

    fn set_levels(&self) {
        let settings = &self.setup.settings;
        if let Some(sound) = &self.sound {
            sound.audio.set_input_level(gain(settings.input));
            sound.audio.set_output_level(gain(settings.output));
            sound.audio.suppress_noise(settings.suppresses_noise);
        }
        for (user, peer) in self.call.iter().flat_map(|call| &call.peers) {
            if let Some(playing) = peer.sound.get(&MediaKind::Audio) {
                playing.set_gain(gain(settings.member(user)));
            }
        }
    }

    pub fn list_devices(&mut self, on: bool) {
        self.lists_devices = on;
        if let Some(sound) = &self.sound {
            sound.audio.list_devices(on);
        } else if on && let Err(error) = self.open_sound() {
            log::warn!("no sound can be made: {error:#}");
        }
        self.close_unused_sound();
    }

    /// Whether the server has been away for so long that the window says so.
    pub fn interrupted(&mut self, so: bool) {
        let cue = self.cues.interrupted(so);
        self.play(cue);
    }

    fn play(&mut self, cues: impl IntoIterator<Item = Cue>) {
        let call = self.call.as_ref();
        let is_deafened = call.is_some_and(|call| !call.controls.hears_members());
        for cue in cues {
            let settings = self.setup.settings.cues;
            if !self.cues.plays(cue, &settings, is_deafened, Instant::now()) {
                continue;
            }
            let file = self.setup.cues;
            let ready = self.ready.entry(cue).or_insert_with(|| {
                let read = audio::Cue::read(cue.name(), file(cue));
                read.inspect_err(|error| log::info!("{} has no sound: {error:#}", cue.name()))
                    .ok()
            });
            let Some(ready) = ready.clone() else {
                continue;
            };
            if let Err(error) = self.open_sound() {
                log::warn!("no sound can be made: {error:#}");
                return;
            }
            if let Some(sound) = &self.sound {
                sound.audio.play_cue(&ready, gain(settings.level));
                self.rings = Some(Instant::now() + ready.length() + OPENING);
            }
        }
    }

    fn all_controls(&mut self) -> impl Iterator<Item = &mut Controls> {
        let call = self.call.as_mut().map(|call| &mut call.controls);
        let joining = self.joining.as_mut().map(|joining| &mut joining.controls);
        call.into_iter().chain(joining)
    }

    fn sound_changed(&mut self, change: Change) {
        if let Change::MicrophoneOpened | Change::MicrophoneNotOpened(_) = change
            && let Some(sound) = self.sound.as_mut()
        {
            sound.asks -= 1;
            if sound.asks > 0 {
                return;
            }
        }
        match change {
            Change::Speakers(there) => self.troubles.speakers = !there,
            Change::Listed(there) => return self.tell(ClientEvent::Devices(there)),
            Change::Picked(end, opened) => return self.tell(ClientEvent::Picked(end, opened)),
            Change::MicrophoneOpened | Change::MicrophoneBack => {
                if self.test == Some(Testing::Opening) {
                    self.test = Some(Testing::Listening);
                }
                self.troubles.microphone = None;
                for controls in self.all_controls() {
                    controls.opened();
                }
            }
            Change::MicrophoneNotOpened(why) => {
                if self.test == Some(Testing::Opening) {
                    self.end_test(why);
                }
                let mut was_opening = false;
                for controls in self.all_controls() {
                    was_opening |= controls.is_opening();
                    controls.not_opened();
                }
                if was_opening {
                    self.troubles.microphone = Some(CallTrouble::Microphone(why));
                }
            }
            Change::MicrophoneLost => {
                if self.test == Some(Testing::Listening) {
                    self.end_test(Unheard::Missing);
                }
                let was_heard = self.call.as_ref().is_some_and(|call| {
                    let mut controls = call.controls.clone();
                    if call.deafened_for_test {
                        controls.deafen(false);
                    }
                    controls.is_heard()
                });
                self.all_controls().for_each(Controls::lost);
                // Whoever was not heard anyway misses nothing.
                if was_heard {
                    self.troubles.microphone = Some(CallTrouble::MicrophoneLost);
                }
            }
        }
        self.changed();
        self.go_on_joining();
        self.close_unused_sound();
    }

    fn own_voice(&self) -> OwnVoice {
        let Some(controls) = self.call.as_ref().map(|call| &call.controls) else {
            return OwnVoice::default();
        };
        OwnVoice {
            heard: controls.is_heard() && self.is_let_through,
            on: controls.is_heard(),
            deafened: controls.is_deafened(),
            owner_muted: controls.moderation().muted,
            owner_deafened: controls.moderation().deafened,
            locked: controls.is_locked_by_room(),
        }
    }

    /// On a computer that never hears them that is no news, unless nobody hears the member
    /// without them.
    fn lacks_shortcuts(&self) -> bool {
        let shortcuts = &self.setup.settings.shortcuts;
        let is_needed = shortcuts.mode() != MicrophoneMode::Open;
        let is_broken = self.troubles.shortcuts && (is_needed || self.setup.keys.are_heard());
        self.call.is_some() && (is_broken || !self.has_its_shortcut())
    }

    /// Tells the window what changed, and nothing twice.
    fn show(&mut self) {
        // It returns by itself only while something waits for it.
        if self.troubles.microphone == Some(CallTrouble::MicrophoneLost)
            && !self.all_controls().any(|controls| controls.is_waiting())
        {
            self.troubles.microphone = None;
        }
        let voice = self.own_voice();
        if self.call.is_some() && self.shown.0 != voice {
            self.tell(ClientEvent::Voice(voice));
        }
        let is_so = |so: bool, trouble| so.then_some(trouble);
        let all = [
            is_so(self.troubles.join, CallTrouble::NotJoined),
            self.troubles.back,
            self.troubles.microphone,
            is_so(self.troubles.speakers, CallTrouble::NoSpeakers),
            is_so(self.troubles.deafen, CallTrouble::Deafen),
            is_so(self.lacks_shortcuts(), CallTrouble::Shortcuts),
        ];
        let troubles: Vec<_> = all.into_iter().flatten().collect();
        if self.shown.1 != troubles {
            self.tell(ClientEvent::Troubles(troubles.clone()));
        }
        let test = match self.test {
            Some(Testing::Listening) => MicrophoneTest::Listening,
            Some(_) => MicrophoneTest::Starting,
            None => self
                .test_failed
                .map_or(MicrophoneTest::Off, MicrophoneTest::Failed),
        };
        if self.shown.2 != test {
            self.tell(ClientEvent::MicrophoneTest(test));
        }
        self.shown = (voice, troubles, test);
        let room = self.call.as_ref().map(|call| &*call.room);
        let cue = self.cues.own(room, voice.on, voice.deafened);
        self.play(cue);
    }

    /// What the server is to know. An undeafen counts in it before it counts here.
    fn media(call: &Call, is_let_through: bool) -> VoiceMediaState {
        let mut controls = call.controls.clone();
        if call.undeafening {
            controls.deafen(false);
        }
        VoiceMediaState {
            screen: call.share.is_some() || call.starting.is_some(),
            ..told(&controls, is_let_through)
        }
    }

    /// Tells the server, if it does not know yet. After an outage the return does.
    fn send_media(&mut self) {
        if self.outage.is_away() {
            return;
        }
        let Some(call) = self.call.as_mut() else {
            return;
        };
        let media = Self::media(call, self.is_let_through);
        if call.told.as_ref() == Some(&media) {
            return;
        }
        call.told = Some(media.clone());
        call.speaking = false;
        let change = VoiceSetMedia {
            room_id: call.room.clone(),
            media: media.clone().into(),
        };
        self.ask::<SetMediaState>(&change, What::Media(media));
    }

    /// `None` when no answer came.
    fn media_answered(
        &mut self,
        sent: &VoiceMediaState,
        answer: Option<Answer<OwnVoiceState, voxly_contract::Refusal<VoiceSetMediaError>>>,
    ) {
        let is_media = |asked: &Asked| matches!(asked.what, What::Media(_));
        let is_newest = !self.asked.iter().any(is_media);
        let Some(call) = self.call.as_mut() else {
            return;
        };
        let was_refused = answer.is_some();
        let refusal = match answer {
            Some(Answer::Yes(own)) => {
                call.was_deafened = own.state.media.deafened;
                // An owner's word holds whatever else is still on its way.
                call.controls.moderate(&own.state.moderation);
                if is_newest {
                    if mem::take(&mut call.undeafening) {
                        call.deafened_for_test = false;
                        if !own.state.media.deafened {
                            call.controls.deafen(false);
                        }
                    }
                    let (media, moderation) = (&own.state.media, &own.state.moderation);
                    call.controls.answered(sent.mic, media, moderation);
                    self.troubles.deafen = false;
                }
                if sent.screen
                    && let Some(share) = call.starting.take()
                {
                    let name = share.source.name.clone();
                    let silent = share.silent.clone();
                    call.share = Some(share);
                    self.tell(ClientEvent::Sharing(Some(name)));
                    if let Some(reason) = silent {
                        let text = format!("The share has no sound: {reason}");
                        self.tell(ClientEvent::Problem(text));
                    }
                    self.publish();
                }
                return self.changed();
            }
            Some(Answer::No(refusal)) => format!("was refused: {}", refusal.error),
            None => "was not answered".into(),
        };
        let text = format!("{} {refusal}", SetMediaState::NAME);
        log::info!("{text}");
        if is_newest {
            if mem::take(&mut call.undeafening) {
                // The window says so, and the member decides what is next.
                call.deafened_for_test = false;
                self.troubles.deafen = true;
            } else if was_refused && sent.deafened && !call.was_deafened {
                call.controls.undo_deafen();
                self.troubles.deafen = true;
            }
        }
        // Without an answer the member stays deafened: nobody may be heard who asked not to be.
        call.was_deafened |= sent.deafened && !was_refused;
        if sent.screen && call.starting.take().is_some() {
            self.tell(ClientEvent::Problem(text));
        }
        // A change that was only not answered may have been taken.
        self.changed();
    }

    // Shares, and what is watched.

    pub fn share(&mut self, source: Source, sound: bool) -> Result<()> {
        let is_live = self.is_connected && !self.outage.is_away();
        let share = Share::start(&self.factory, source, sound)?;
        let Some(call) = self.call.as_mut().filter(|_| is_live) else {
            anyhow::bail!("There is no call");
        };
        call.starting = Some(share);
        // Sharing something else instead is news, although the server knows of a share.
        call.told = None;
        self.send_media();
        Ok(())
    }

    pub fn stop_sharing(&mut self) {
        let Some(call) = self.call.as_mut() else {
            return;
        };
        call.starting = None;
        if call.share.take().is_some() {
            self.tell(ClientEvent::Sharing(None));
            self.publish();
        }
        self.send_media();
    }

    pub fn watch(&mut self, user: String, kind: MediaKind, on: bool, known: &Known) {
        let Some(call) = self.call.as_mut() else {
            return;
        };
        if on {
            call.watching.insert((user, kind));
        } else if call.watching.remove(&(user.clone(), kind)) {
            self.drop_visual(&user, kind);
        }
        self.subscribe(known);
    }

    /// Asks for what can be watched now. The server refuses the whole list over one
    /// member who has not come back yet.
    fn subscribe(&mut self, known: &Known) {
        if self.outage.is_away() {
            return;
        }
        let Some(call) = self.call.as_mut() else {
            return;
        };
        let members = known.people(&call.room);
        let ready: HashSet<_> = call
            .watching
            .iter()
            .filter(|(user, kind)| is_live(members, user, *kind) == Some(true))
            .cloned()
            .collect();
        if ready == *call.asking_for.as_ref().unwrap_or(&call.subscribed) {
            return;
        }
        let targets = ready.iter().filter_map(|(user, kind)| {
            Some(VisualTarget {
                publisher_user_id: user.clone(),
                kind: kind.visual()?,
            })
        });
        let request = VoiceSetVisualSubscriptions {
            room_id: call.room.clone(),
            targets: targets.collect(),
        };
        call.asking_for = Some(ready.clone());
        self.ask::<SetVisualSubscriptions>(&request, What::Watch(ready));
    }

    fn watch_answered(&mut self, asked: HashSet<(String, MediaKind)>, accepted: bool) {
        let Some(call) = self.call.as_mut() else {
            return;
        };
        if accepted {
            call.subscribed.clone_from(&asked);
        }
        if call.asking_for.as_ref() != Some(&asked) {
            return;
        }
        call.asking_for = None;
        if self.outage.is_settled() {
            return;
        }
        if accepted {
            self.is_back();
        } else {
            self.outage.failed(Instant::now());
            self.troubles.back = Some(CallTrouble::NotWatching);
            self.show();
        }
    }

    /// Everyone gets the microphone. A share goes only to those who asked for it.
    fn streams_for(call: &Call, sound: &Sound, user: &str) -> Vec<LocalStream> {
        let wants_screen = call
            .viewers
            .get(user)
            .is_some_and(|kinds| kinds.contains(&MediaKind::Screen));
        let share = call.share.as_ref().filter(|_| wants_screen);
        std::iter::once(sound.microphone.clone())
            .chain(share.map(|share| share.stream.clone()))
            .collect()
    }

    fn publish(&self) {
        if let Some(call) = &self.call {
            call.peers.keys().for_each(|user| self.publish_to(user));
        }
    }

    fn publish_to(&self, user: &str) {
        if let (Some(call), Some(sound)) = (&self.call, &self.sound)
            && let Some(peer) = call.peers.get(user)
        {
            let streams = Self::streams_for(call, sound, user);
            peer.tell(connection::Command::Publish(streams));
        }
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

    // The connections to the others.

    fn ensure_peer(&mut self, user: &str) {
        let Some(call) = self.call.as_ref() else {
            return;
        };
        if user != self.own && !call.peers.contains_key(user) {
            self.connect(user, History::default());
        }
    }

    /// In place of whatever was there.
    fn connect(&mut self, user: &str, history: History) {
        let generation = self.number();
        let (Some(call), Some(sound)) = (self.call.as_mut(), self.sound.as_ref()) else {
            return;
        };
        let (happened, name) = (self.happened.clone(), user.to_owned());
        let commands = Connection::spawn(
            &self.factory,
            self.relays.servers(),
            &self.own,
            user,
            Self::streams_for(call, sound, user),
            history,
            move |report| drop(happened.send(Happened::Peer(name.clone(), generation, report))),
        );
        let commands = commands.inspect_err(|error| {
            // One member who cannot be reached must not end the call.
            log::warn!("no connection could be made: {error:#}");
        });
        let commands = commands.ok();
        let rest = commands.is_none().then(|| Rest {
            until: Instant::now() + MAKE_AGAIN,
            ask_peer: true,
            history,
        });
        let before = call.peers.remove(user);
        let (speaks, silenced) = before.map_or((false, false), |it| (it.speaks, it.silenced));
        let peer = Peer {
            generation,
            commands,
            rest,
            sound: HashMap::new(),
            speaks,
            silenced,
        };
        peer.tell(connection::Command::Speaks(speaks));
        call.peers.insert(user.into(), peer);
    }

    /// Ends the wait for the next connection. An offer among `signals` is what it begins
    /// with. Otherwise it is begun from here.
    fn connect_again(&mut self, user: &str, signals: Vec<PeerSignal>) {
        let peer = self.call.as_mut().and_then(|call| call.peers.get_mut(user));
        let Some(rest) = peer.and_then(|peer| peer.rest.take()) else {
            return;
        };
        self.held.remove(user);
        self.connect(user, rest.history);
        let peer = self.call.as_ref().and_then(|call| call.peers.get(user));
        let Some(peer) = peer.filter(|peer| peer.commands.is_some()) else {
            return;
        };
        if signals.is_empty() {
            peer.tell(connection::Command::Begin);
            if rest.ask_peer && !should_initiate_peer_connection(&self.own, user) {
                self.send_signal(user, peer.generation, PeerSignal::RecoveryRequest);
            }
        } else {
            for signal in signals {
                peer.tell(connection::Command::Signal(signal));
            }
        }
    }

    fn send_signal(&mut self, user: &str, generation: u64, signal: PeerSignal) {
        if self.outage.is_away() {
            let held = self.held.entry(user.into()).or_default();
            return held.keep(generation, signal);
        }
        if let Some(call) = &self.call {
            self.realtime.emit::<SendRtcSignal>(&RtcSignalSent {
                room_id: call.room.clone(),
                to_user_id: user.into(),
                signal,
            });
        }
    }

    /// The server takes signals again.
    fn release_held(&mut self) {
        let mut held = mem::take(&mut self.held);
        let Some(call) = &self.call else { return };
        let mut signals = Vec::new();
        for (user, peer) in &call.peers {
            peer.tell(connection::Command::Rejoined);
            let of_theirs = held.remove(user).unwrap_or_default().of(peer.generation);
            signals.extend(
                of_theirs
                    .into_iter()
                    .map(|it| (user.clone(), peer.generation, it)),
            );
        }
        for (user, generation, signal) in signals {
            self.send_signal(&user, generation, signal);
        }
    }

    fn report(&mut self, user: &str, generation: u64, report: Report) {
        let call = self.call.as_mut();
        let peer = call.and_then(|call| call.peers.get_mut(user));
        let Some(peer) = peer.filter(|peer| peer.generation == generation) else {
            return;
        };
        match report {
            Report::Send(signal) => self.send_signal(user, generation, signal),
            Report::Track {
                kind,
                track: MediaStreamTrack::Audio(track),
            } => {
                if let Some(sound) = &self.sound {
                    let playing = sound.audio.play(track, kind == MediaKind::Audio);
                    if kind == MediaKind::Audio {
                        playing.silence(peer.silenced);
                        playing.set_gain(gain(self.setup.settings.member(user)));
                    }
                    peer.sound.insert(kind, playing);
                }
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
            Report::Link(link) => self.tell(ClientEvent::PeerLink {
                user: user.into(),
                link: Some(link),
            }),
            Report::Replace {
                replaced,
                mut queue,
            } => {
                // Signals sent while the old connection was going. Before a new offer
                // they still belonged to it.
                let mut signals: Vec<PeerSignal> = replaced.replay.into_iter().collect();
                while let Ok(command) = queue.try_recv() {
                    if let connection::Command::Signal(signal) = command
                        && (!signals.is_empty() || matches!(signal, PeerSignal::Offer { .. }))
                    {
                        signals.push(signal);
                    }
                }
                peer.commands = None;
                peer.sound.clear();
                peer.rest = Some(Rest {
                    until: Instant::now() + replaced.after,
                    ask_peer: replaced.ask_peer,
                    history: replaced.history,
                });
                self.tell(ClientEvent::PeerLink {
                    user: user.into(),
                    link: Some(Link::Reconnecting),
                });
                if !signals.is_empty() || replaced.after.is_zero() {
                    self.connect_again(user, signals);
                }
            }
        }
    }

    pub fn signal(&mut self, received: RtcSignalReceived) {
        if !self.is_in(&received.room_id) {
            return;
        }
        let from = received.from_user_id;
        if let Some(call) = self.call.as_mut()
            && let Some(instance) = received.media_instance_id
        {
            let known = call.instances.entry(from.clone());
            if *known.or_insert_with(|| instance.clone()) != instance {
                return;
            }
        }
        self.ensure_peer(&from);
        let Some(peer) = self.call.as_ref().and_then(|call| call.peers.get(&from)) else {
            return;
        };
        if peer.rest.is_none() {
            return peer.tell(connection::Command::Signal(received.signal));
        }
        match received.signal {
            signal @ PeerSignal::Offer { .. } => self.connect_again(&from, vec![signal]),
            PeerSignal::RecoveryRequest | PeerSignal::IceRestartRequest => {
                self.connect_again(&from, Vec::new());
            }
            // To the connection that is over.
            PeerSignal::Answer { .. } | PeerSignal::Candidate { .. } => {}
        }
    }

    pub fn viewer(&mut self, room: &str, viewer: String, kinds: HashSet<MediaKind>) {
        if !self.is_in(room) {
            return;
        }
        if let Some(call) = self.call.as_mut() {
            call.viewers.insert(viewer.clone(), kinds);
        }
        self.ensure_peer(&viewer);
        self.publish_to(&viewer);
    }

    /// The server holds the place of whoever crashed, for good once their session is back.
    /// If another Device is in the call by now, the server does not listen to this one.
    fn give_place_back(&mut self, snapshot: &VoiceSnapshot) {
        let is_own = |it: &VoiceMemberState| it.user.user_id == self.own;
        let is_apart = self.call.is_none() && self.joining.is_none() && self.strayed.is_none();
        if is_apart && snapshot.members.iter().any(is_own) && mem::take(&mut self.may_owe_goodbye) {
            log::info!("a place in a voice channel from before is given back");
            self.say_goodbye(snapshot.room_id.clone());
        }
    }

    /// `known` has already heard it.
    pub fn snapshot(&mut self, snapshot: &VoiceSnapshot, known: &Known) {
        self.give_place_back(snapshot);
        let cues = self.cues.snapshot(snapshot, &self.own);
        if !snapshot.viewer_in_voice_room || !self.is_in(&snapshot.room_id) {
            return;
        }
        let Some(call) = self.call.as_mut() else {
            return;
        };
        let members = &snapshot.members;
        if let Some(own) = members.iter().find(|it| it.user.user_id == self.own) {
            call.controls.moderate(&own.moderation);
        }
        let instance_of = |user: &str| {
            let member = members.iter().find(|member| member.user.user_id == user);
            member.map(|member| member.media_instance_id.as_ref())
        };
        let instances = &call.instances;
        let gone: Vec<String> = call
            .peers
            .keys()
            .filter(|user| match instance_of(user) {
                None => true,
                // They started anew, and this connection leads to nobody.
                Some(now) => now
                    .zip(instances.get(*user))
                    .is_some_and(|(now, before)| now != before),
            })
            .cloned()
            .collect();
        call.peers.retain(|user, _| !gone.contains(user));
        call.viewers.retain(|user, _| instance_of(user).is_some());
        call.instances = members
            .iter()
            .filter_map(|member| {
                let user = &member.user.user_id;
                let instance = member.media_instance_id.as_ref().or(instances.get(user))?;
                Some((user.clone(), instance.clone()))
            })
            .collect();
        // A camera or share that stopped is over for everyone who watched it.
        let returning = call.entered.elapsed() < RETURN_GRACE;
        let over = call
            .watching
            .extract_if(|(user, kind)| match is_live(members, user, *kind) {
                Some(live) => !live,
                None => !returning,
            });
        let over: Vec<_> = over.collect();
        for user in gone {
            self.tell(ClientEvent::PeerLink { user, link: None });
        }
        for (user, kind) in over {
            self.drop_visual(&user, kind);
        }
        self.changed();
        for member in members {
            let user = &member.user.user_id;
            self.ensure_peer(user);
            let call = self.call.as_mut();
            if let Some(peer) = call.and_then(|call| call.peers.get_mut(user)) {
                peer.silenced = member.moderation.muted;
                if let Some(playing) = peer.sound.get(&MediaKind::Audio) {
                    playing.silence(peer.silenced);
                }
                peer.tell(connection::Command::Begin);
                if mem::replace(&mut peer.speaks, member.media.speaking) != member.media.speaking {
                    peer.tell(connection::Command::Speaks(member.media.speaking));
                }
            }
        }
        self.play(cues);
        self.subscribe(known);
        self.is_back_unless_asking();
    }

    // The server, and its absence.

    pub fn disconnected(&mut self, on_purpose: bool) {
        self.is_connected = false;
        let was_joining = self.joining.is_some();
        self.asked.clear();
        if let Some(call) = self.call.as_mut() {
            // Whether the server heard of these is not known. The return tells it anew.
            call.undeafening = false;
            call.asking_for = None;
            if call.starting.take().is_some() {
                let text = "The share did not start, because the connection was lost";
                self.tell(ClientEvent::Problem(text.into()));
            }
            self.outage.lost(Instant::now(), on_purpose);
            // Whoever talks by a key presses it again after the return.
            self.holds.cut();
            self.use_microphone();
            self.show();
        }
        if was_joining {
            self.stop_joining();
            if self.call.is_some() {
                // The return takes the member out of any other channel.
                self.strayed = None;
            }
            self.not_joined();
        }
    }

    pub fn connected(&mut self, known: &mut Known) {
        self.is_connected = true;
        if let Some(room) = self.strayed.take() {
            self.say_goodbye(room);
        }
        self.outage.connected(Instant::now());
        self.tick(known);
    }

    /// The same media instance keeps every connection up.
    fn go_back(&mut self) {
        let Some(call) = &self.call else { return };
        let media = Self::media(call, self.is_let_through);
        let request = VoiceJoinRequest {
            media_instance_id: Some(call.instance.clone()),
            room_id: call.room.clone(),
            media: media.clone(),
        };
        self.ask::<JoinVoice>(&request, What::Return(media));
    }

    fn returned(&mut self, sent: VoiceMediaState, own: &VoiceMemberState, known: &Known) {
        let Some(call) = self.call.as_mut() else {
            return;
        };
        // The server forgot this side's subscriptions with its old connection.
        call.subscribed.clear();
        call.asking_for = None;
        call.entered = Instant::now();
        let is_unchanged = Self::media(call, self.is_let_through) == sent;
        let asked = sent.mic;
        call.told = Some(sent);
        call.was_deafened = own.media.deafened;
        call.controls
            .entered(&own.moderation, is_afk(known, &call.room));
        if is_unchanged {
            call.controls.answered(asked, &own.media, &own.moderation);
        }
        self.outage.rejoined();
        self.changed();
        self.release_held();
        // Who is there to be watched, the server says next.
        if self.call.as_ref().is_some_and(|it| it.watching.is_empty()) {
            self.is_back();
        }
    }

    fn is_back_unless_asking(&mut self) {
        let is_asking = self.call.as_ref().is_some_and(|it| it.asking_for.is_some());
        if !is_asking && !self.outage.is_away() && !self.outage.is_settled() {
            self.is_back();
        }
    }

    fn is_back(&mut self) {
        self.outage.restored();
        self.troubles.back = None;
        self.show();
    }

    fn not_back(&mut self) {
        self.outage.failed(Instant::now());
        self.troubles.back = Some(CallTrouble::NotBack);
        self.show();
    }

    /// The outage was too long for the others to still be there. Whoever comes back later
    /// comes back with new media, and without a camera or a share.
    fn end_connections(&mut self) {
        let Some(call) = self.call.as_mut() else {
            return;
        };
        call.instance = uuid::Uuid::new_v4().to_string();
        call.instances.clear();
        call.viewers.clear();
        call.subscribed.clear();
        let peers = mem::take(&mut call.peers);
        let share = call.share.take();
        // Kept, to be asked for again. Until then there is nothing to see.
        let watching = call.watching.clone();
        self.held.clear();
        for user in peers.into_keys() {
            self.tell(ClientEvent::PeerLink { user, link: None });
        }
        self.nothing_to_see(&watching, share);
    }

    pub fn answered(&mut self, ticket: u64, answer: Value, known: &mut Known) {
        let at = self.asked.iter().position(|asked| asked.ticket == ticket);
        if let Some(at) = at {
            let asked = self.asked.remove(at);
            self.settle(asked.what, Some(answer), known);
        }
    }

    /// Without an answer, it did not come in time.
    fn settle(&mut self, what: What, answer: Option<Value>, known: &mut Known) {
        match what {
            What::Enter => match read::<<JoinVoice as Acknowledged>::Answer>(answer) {
                Some(Answer::Yes(own)) => self.entered(&own.state, known),
                Some(Answer::No(refusal)) => {
                    log::info!("not let into the call: {}", refusal.error);
                    // It said so, and so the member is where they were.
                    self.joining = None;
                    self.not_joined();
                }
                None => self.not_joined(),
            },
            What::Return(sent) => match read::<<JoinVoice as Acknowledged>::Answer>(answer) {
                Some(Answer::Yes(own)) => self.returned(sent, &own.state, known),
                Some(Answer::No(refusal)) => {
                    log::info!("not let back into the call: {}", refusal.error);
                    match refusal.error {
                        VoiceJoinError::RoomNotFound | VoiceJoinError::Forbidden => {
                            self.leave(Some(Removed::NotLetBack), known);
                        }
                        _ => self.not_back(),
                    }
                }
                None => self.not_back(),
            },
            What::Media(sent) => {
                let answer = read::<<SetMediaState as Acknowledged>::Answer>(answer);
                self.media_answered(&sent, answer);
            }
            What::Watch(asked) => {
                let answer = read::<<SetVisualSubscriptions as Acknowledged>::Answer>(answer);
                self.watch_answered(asked, matches!(answer, Some(Answer::Yes(_))));
            }
        }
    }

    pub fn happened(&mut self, happened: Happened) -> Result<()> {
        match happened {
            Happened::Relays(Ok(answer)) => {
                self.relays.answered(answer, wall());
                for peer in self.call.iter().flat_map(|call| call.peers.values()) {
                    let servers = self.relays.servers();
                    peer.tell(connection::Command::IceServers(servers));
                }
                self.go_on_joining();
            }
            Happened::Relays(Err(error)) => {
                self.relays.failed(Instant::now());
                self.go_on_joining();
                return Err(error);
            }
            Happened::Sound(number, change) => {
                if self.sound.as_ref().is_some_and(|it| it.number == number) {
                    self.sound_changed(change);
                }
            }
            Happened::Peer(user, generation, report) => self.report(&user, generation, report),
            Happened::Keys(number, heard) => {
                // One that is over may have had something left to say.
                if self.listening.as_ref().is_some_and(|it| it.0 == number) {
                    self.keys_changed(heard);
                }
            }
        }
        Ok(())
    }

    fn renew_relays(&mut self) {
        if self.relays.ask(Instant::now(), wall()) {
            let (session, happened) = (self.session.clone(), self.happened.clone());
            tokio::spawn(async move {
                let answer = session.ask::<GetRtcConfig>(&()).await;
                let _ = happened.send(Happened::Relays(answer));
            });
        }
    }

    /// Ten times a second while there is anything to look after.
    pub fn tick(&mut self, known: &mut Known) {
        let now = Instant::now();
        while let Some(at) = self.asked.iter().position(|asked| asked.until <= now) {
            let asked = self.asked.remove(at);
            self.settle(asked.what, None, known);
        }
        self.go_on_joining();
        while let Some(due) = self.outage.due(now) {
            match due {
                Due::EndConnections => self.end_connections(),
                // The server would take the member out of the channel it is letting them into.
                Due::Rejoin if self.joining.as_ref().is_some_and(|it| it.sent.is_some()) => {
                    self.outage.failed(now);
                }
                Due::Rejoin => self.go_back(),
                Due::GiveUp => self.leave(Some(Removed::NotLetBack), known),
            }
        }
        self.close_unused_sound();
        let Some(call) = self.call.as_mut() else {
            return;
        };
        let is_over = |share: &Share| share.ended.load(Ordering::Acquire);
        if call.share.as_ref().is_some_and(is_over) {
            self.stop_sharing();
        }
        if self.is_connected {
            self.renew_relays();
        }
        self.follow_the_room(known);
        self.rested(now);
    }

    /// An owner may make the channel the AFK room, or back.
    fn follow_the_room(&mut self, known: &Known) {
        if let Some(call) = self.call.as_mut()
            && let Some(room) = known.room(&call.room)
            && room.is_afk != call.controls.is_locked_by_room()
        {
            call.controls.lock_room(room.is_afk);
            self.changed();
        }
    }

    fn rested(&mut self, now: Instant) {
        let peers = self.call.iter().flat_map(|call| &call.peers);
        let is_due = |peer: &Peer| peer.rest.as_ref().is_some_and(|rest| rest.until <= now);
        let due = peers.filter(|(_, peer)| is_due(peer));
        let due: Vec<String> = due.map(|(user, _)| user.clone()).collect();
        for user in due {
            self.connect_again(&user, Vec::new());
        }
    }

    /// Tells the server when the others begin to hear the member speak, and when that ends.
    /// Says whether it has just begun, which is a sign that somebody is there. That they go on
    /// is none: they may have locked the computer meanwhile.
    pub fn begins_to_speak(&mut self) -> bool {
        let (Some(call), Some(sound)) = (self.call.as_mut(), self.sound.as_ref()) else {
            return false;
        };
        let speaking = sound.audio.is_speaking();
        if speaking == call.speaking || self.outage.is_away() {
            return false;
        }
        call.speaking = speaking;
        self.realtime.emit::<SetMediaState>(&VoiceSetMedia {
            room_id: call.room.clone(),
            media: VoiceMediaChange {
                speaking: Some(speaking),
                ..VoiceMediaChange::default()
            },
        });
        speaking
    }

    pub fn stats(&self, answer: oneshot::Sender<Vec<PeerStats>>) {
        let peers = self.call.iter().flat_map(|call| &call.peers);
        let asked: Vec<_> = peers
            .map(|(user, peer)| {
                let (answer, reports) = oneshot::channel();
                peer.tell(connection::Command::Stats(answer));
                let level = peer.sound.values().map(Playing::level).fold(0.0, f32::max);
                (user.clone(), level, reports)
            })
            .collect();
        tokio::spawn(async move {
            let mut all = Vec::new();
            for (user, level, reports) in asked {
                let reports = tokio::time::timeout(Duration::from_secs(2), reports);
                if let Ok(Ok(reports)) = reports.await {
                    all.push(summarize(&user, level, &reports));
                }
            }
            let _ = answer.send(all);
        });
    }
}

/// What others are told of somebody's microphone and headset.
fn told(controls: &Controls, is_let_through: bool) -> VoiceMediaState {
    let media = controls.media();
    VoiceMediaState {
        mic: media.mic && is_let_through,
        ..media
    }
}

/// One that cannot be read is none.
fn read<T: DeserializeOwned>(answer: Option<Value>) -> Option<T> {
    serde_json::from_value(answer?).ok()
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
