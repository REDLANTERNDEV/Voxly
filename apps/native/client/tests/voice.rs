//! What a call does with the microphone and the headset, whatever else goes on.
//!
//! The computer writes down every instant at which the microphone opens or the member can be
//! heard, so a promise that is broken only for a moment is broken here, too.

mod support;
#[path = "../../media/tests/wire/mod.rs"]
mod wire;

use std::time::Duration;

use serde_json::{Value, json};
use support::{Folder, Server, channels, in_voice, room, with};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};
use voxly_client::{
    CallTrouble, Client, ClientCommand, ClientEvent, MicrophoneTest, OwnVoice, Removed,
    cues::Cue,
    health::Socket,
    shortcuts::{MicrophoneMode, Shortcuts},
    sound::{Setup, SoundSettings},
};
use voxly_contract::{
    signal::{MediaKind, PeerSignal},
    voice::VoiceForceLeaveReason,
};
use voxly_media::{
    audio::Audio,
    connection::{Command, Connection, LocalStream, Report},
    devices::{Device, Devices, End, Noted, Pretend, There, Unheard},
    libwebrtc::{
        media_stream_track::MediaStreamTrack,
        peer_connection_factory::{PeerConnectionFactory, native::PeerConnectionFactoryExt},
    },
    recovery::{History, Link},
};
use voxly_platform::{
    activity::Activity,
    shortcuts::{self, Action, Binding, Draft, Keys},
};
use wire::Wire;

struct Member {
    server: Server,
    computer: Pretend,
    commands: mpsc::UnboundedSender<ClientCommand>,
    events: mpsc::UnboundedReceiver<ClientEvent>,
    room: Option<String>,
    voice: OwnVoice,
    troubles: Vec<CallTrouble>,
    removed: Option<Removed>,
    not_joined: usize,
    links: Vec<Option<Link>>,
    is_sharing: bool,
    is_lost: bool,
    test: MicrophoneTest,
    /// Every step a test went through.
    tests: Vec<MicrophoneTest>,
    there: There,
    not_picked: Vec<End>,
    settings: SoundSettings,
    keyboard: shortcuts::Pretend,
    /// What was recorded, as it is written, and how it ended.
    recorded: Vec<String>,
    /// Which one ended last.
    recording: Option<u32>,
    _folder: Folder,
}

impl Member {
    async fn start() -> Self {
        Self::start_with(Setup::from).await
    }

    async fn start_with(setup: impl FnOnce(Devices) -> Setup) -> Self {
        let (server, folder) = (Server::start().await, Folder::new());
        let afk = json!({ "isAfk": true });
        let rooms = [
            room("a", "lobby", "voice", 0),
            room("a", "stage", "voice", 1),
            with(room("a", "away", "voice", 2), afk),
        ];
        server.set_channels("a", "Friends", channels(&rooms, &[]));
        server.instead("GET /api/rtc/config", no_relays());
        let session = server.sign_in(folder.keep()).await;
        let user = session.me().await.unwrap();
        let computer = Pretend::default();
        let setup = setup(Devices::Pretend(computer.clone()));
        let keyboard = match &setup.keys {
            Keys::Pretend(keyboard) => keyboard.clone(),
            _ => shortcuts::Pretend::default(),
        };
        let settings = setup.settings.clone();
        let (commands, events) = Client::start(session, user, setup);
        let mut member = Self {
            server,
            computer,
            commands,
            events,
            room: None,
            voice: OwnVoice::default(),
            troubles: Vec::new(),
            removed: None,
            not_joined: 0,
            links: Vec::new(),
            is_sharing: false,
            is_lost: false,
            test: MicrophoneTest::Off,
            tests: Vec::new(),
            there: There::default(),
            not_picked: Vec::new(),
            settings,
            keyboard,
            recorded: Vec::new(),
            recording: None,
            _folder: folder,
        };
        while !matches!(member.next().await, ClientEvent::Listed) {}
        member
    }

    async fn in_a_call() -> Self {
        Self::in_a_call_with(Setup::from).await
    }

    async fn in_a_call_with(setup: impl FnOnce(Devices) -> Setup) -> Self {
        let mut member = Self::start_with(setup).await;
        member.press(ClientCommand::Join("lobby".into()));
        member.until("heard", |it| it.voice.heard).await;
        member
    }

    fn press(&self, command: ClientCommand) {
        assert!(self.commands.send(command).is_ok());
    }

    async fn next(&mut self) -> ClientEvent {
        let event = timeout(Duration::from_secs(12), self.events.recv());
        let event = event.await.expect("nothing happened").expect("it ended");
        match &event {
            ClientEvent::Joined { room, voice } => {
                self.room = Some(room.clone());
                self.voice = *voice;
            }
            ClientEvent::Voice(voice) => self.voice = *voice,
            ClientEvent::Troubles(troubles) => self.troubles.clone_from(troubles),
            ClientEvent::NotJoined => self.not_joined += 1,
            ClientEvent::Left(reason) => {
                self.room = None;
                self.removed.clone_from(reason);
            }
            ClientEvent::Sharing(name) => self.is_sharing = name.is_some(),
            ClientEvent::Connection(it) => self.is_lost = it.socket == Socket::Lost,
            ClientEvent::PeerLink { link, .. } => self.links.push(*link),
            ClientEvent::MicrophoneTest(test) => {
                self.test = *test;
                self.tests.push(*test);
            }
            ClientEvent::Devices(there) => self.there = there.clone(),
            ClientEvent::Picked(end, false) => self.not_picked.push(*end),
            ClientEvent::Recorded { draft, .. } => self.recorded.push(match draft {
                None => "nothing".into(),
                Some(Draft::Unusable) => "unusable".into(),
                Some(Draft::Chord { binding, is_held }) => {
                    let more = if *is_held { "…" } else { "" };
                    format!("{}{more}", binding.written())
                }
            }),
            ClientEvent::NotRecording { recording, failed } => {
                self.recording = Some(*recording);
                self.recorded.push(format!("over, failed: {failed}"));
            }
            _ => {}
        }
        event
    }

    async fn until(&mut self, what: &str, wanted: impl Fn(&Self) -> bool) {
        let seen = async {
            while !wanted(self) {
                self.next().await;
            }
        };
        let seen = timeout(Duration::from_secs(12), seen).await;
        seen.unwrap_or_else(|_| panic!("never: {what}"));
    }

    /// Until the server has heard that event so often.
    async fn server_hears(&mut self, event: &str, times: usize) {
        for _ in 0..1000 {
            if self.server.times_heard(event) >= times {
                return;
            }
            self.wait(10).await;
        }
        panic!("the server never heard {event}");
    }

    async fn server_hears_offers(&mut self, times: usize) {
        for _ in 0..500 {
            if offers(self) == times {
                return;
            }
            self.wait(10).await;
        }
        panic!("{} offers instead of {times}", offers(self));
    }

    /// Follows what happens for so long.
    async fn wait(&mut self, milliseconds: u64) {
        let all = async {
            loop {
                self.next().await;
            }
        };
        let _: Result<(), _> = timeout(Duration::from_millis(milliseconds), all).await;
    }

    fn noted(&self, noted: Noted) -> usize {
        let all = self.computer.noted();
        all.into_iter().filter(|it| *it == noted).count()
    }

    fn opened(&self) -> usize {
        self.noted(Noted::MicrophoneOpened)
    }

    /// What the server was told last of the microphone and the headset.
    fn told(&self) -> (Value, Value) {
        let own = self.server.own_state();
        (
            own["media"]["mic"].clone(),
            own["media"]["deafened"].clone(),
        )
    }

    async fn owner(&mut self, muted: bool, deafened: bool) {
        self.server.moderate(muted, deafened);
        self.server.show_voice(&[]);
        self.until("the owner's word", |it| {
            (it.voice.owner_muted, it.voice.owner_deafened) == (muted, deafened)
        })
        .await;
    }

    async fn lose_the_connection(&mut self, on_purpose: bool) {
        let joins = self.server.times_heard("voice:join");
        if on_purpose {
            self.server.end_sockets();
        } else {
            self.server.close_sockets();
        }
        self.server_hears("voice:join", joins + 1).await;
        self.wait(200).await;
    }
}

fn no_relays() -> support::Instead {
    let answer = json!({ "iceServers": [], "expiresAt": null });
    support::Instead::Say(support::http(200, "", &answer))
}

#[tokio::test]
async fn nobody_hears_the_member_before_they_are_let_in() {
    let mut member = Member::start().await;
    member.server.hold_answers("voice:join");
    member.press(ClientCommand::Join("lobby".into()));
    member.server_hears("voice:join", 1).await;
    member.wait(100).await;
    // Open before the server is asked, so that nobody waits for it in the call.
    assert_eq!(member.computer.noted(), [Noted::MicrophoneOpened]);
    member.server.let_answers_go("voice:join", false);
    member.until("in", |it| it.room.is_some()).await;
    assert!(member.voice.heard);
    let all = [Noted::MicrophoneOpened, Noted::Heard(true)];
    assert_eq!(member.computer.noted(), all);
    assert_eq!(member.told(), (true.into(), false.into()));

    member.press(ClientCommand::Leave);
    member.until("out", |it| it.room.is_none()).await;
    member.wait(100).await;
    let last = member.computer.noted().pop();
    assert_eq!(last, Some(Noted::MicrophoneClosed));
    assert_eq!(member.server.times_heard("voice:leave"), 1);
}

#[tokio::test]
async fn a_refused_join_lets_go_of_the_microphone_and_says_so() {
    let mut member = Member::start().await;
    member.server.refuse_to_let_in("forbidden");
    member.press(ClientCommand::Join("lobby".into()));
    member.until("refused", |it| it.not_joined == 1).await;
    assert_eq!(member.troubles, [CallTrouble::NotJoined]);
    member.wait(100).await;
    let all = [Noted::MicrophoneOpened, Noted::MicrophoneClosed];
    assert_eq!(member.computer.noted(), all);
    // The server said no, so there is nothing to leave.
    assert_eq!(member.server.times_heard("voice:leave"), 0);
}

#[tokio::test]
async fn a_join_without_an_answer_is_given_up_and_taken_back() {
    let mut member = Member::in_a_call().await;
    member.server.hold_answers("voice:join");
    member.press(ClientCommand::Join("stage".into()));
    member.until("given up", |it| it.not_joined == 1).await;
    member.server_hears("voice:leave", 1).await;
    // The server let the member in there, and so took them out of the first channel.
    assert_eq!(member.server.heard("voice:leave"), ["stage"]);
    member.server.let_answers_go("voice:join", false);
    member.server_hears("voice:join", 3).await;
    member.wait(200).await;
    assert_eq!(member.server.heard("voice:join")[2]["roomId"], "lobby");
    assert_eq!(member.room.as_deref(), Some("lobby"));
    assert_eq!(member.noted(Noted::Heard(false)), 0);
}

#[tokio::test]
async fn undeafening_waits_for_the_server_and_opens_no_microphone() {
    let mut member = Member::in_a_call().await;
    member.press(ClientCommand::Deafen(true));
    member.until("deafened", |it| it.voice.deafened).await;
    assert!(!member.voice.heard);
    member.server_hears("voice:setMediaState", 1).await;
    member.wait(100).await;
    assert_eq!(member.told(), (false.into(), true.into()));

    member.server.hold_answers("voice:setMediaState");
    member.press(ClientCommand::Deafen(false));
    member.wait(200).await;
    assert!(member.voice.deafened && !member.voice.heard);
    member.server.let_answers_go("voice:setMediaState", false);
    member.until("heard", |it| it.voice.heard).await;
    assert!(!member.voice.deafened);
    assert_eq!(member.told(), (true.into(), false.into()));
    assert_eq!(member.opened(), 1);

    // Muted before, muted after.
    member.press(ClientCommand::Mute(true));
    member.press(ClientCommand::Deafen(true));
    member.until("deafened", |it| it.voice.deafened).await;
    member.computer.forget();
    member.press(ClientCommand::Deafen(false));
    member.until("undeafened", |it| !it.voice.deafened).await;
    member.wait(100).await;
    assert_eq!(member.computer.noted(), []);
    assert_eq!(member.told(), (false.into(), false.into()));
}

#[tokio::test]
async fn undeafening_opens_nothing_for_whoever_came_without_a_microphone() {
    let mut member = Member::start().await;
    member.computer.refuse(Some(Unheard::Refused));
    member.press(ClientCommand::Join("lobby".into()));
    member.until("in", |it| it.room.is_some()).await;
    // Listening without a microphone is still a call.
    assert!(!member.voice.heard);
    let why = CallTrouble::Microphone(Unheard::Refused);
    member.until("why", |it| it.troubles == [why]).await;
    member.computer.refuse(None);
    for deafened in [true, false] {
        member.press(ClientCommand::Deafen(deafened));
        member.until("so", |it| it.voice.deafened == deafened).await;
    }
    member.wait(100).await;
    assert_eq!(member.computer.noted(), []);
    // Pressing for it does.
    member.press(ClientCommand::Mute(false));
    let heard = |it: &Member| it.voice.heard && it.troubles.is_empty();
    member.until("heard", heard).await;
}

#[tokio::test]
async fn a_change_to_deafen_that_was_refused_is_undone_and_said() {
    let mut member = Member::in_a_call().await;
    let said = |it: &Member| it.troubles == [CallTrouble::Deafen];
    member.server.refuse_media(Some("rate_limited"));
    member.press(ClientCommand::Deafen(true));
    member.until("undone", said).await;
    assert!(member.voice.heard && !member.voice.deafened);

    member.server.refuse_media(None);
    member.press(ClientCommand::Deafen(true));
    member
        .until("deafened", |it| it.voice.deafened && it.troubles.is_empty())
        .await;
    member.computer.forget();
    member.server.refuse_media(Some("rate_limited"));
    member.press(ClientCommand::Deafen(false));
    member.until("said", said).await;
    assert!(member.voice.deafened);
    assert_eq!(member.computer.noted(), []);
}

/// Sound still reaches the others while the server says nothing.
#[tokio::test]
async fn without_an_answer_nobody_is_heard_again() {
    let mut member = Member::in_a_call().await;
    member.server.hold_answers("voice:setMediaState");
    member.press(ClientCommand::Deafen(true));
    member.until("deafened", |it| it.voice.deafened).await;
    member.computer.forget();
    member.wait(5_500).await;
    assert!(member.voice.deafened);
    member.press(ClientCommand::Deafen(false));
    let said = |it: &Member| it.troubles == [CallTrouble::Deafen];
    member.until("said", said).await;
    assert!(member.voice.deafened);
    assert_eq!(member.computer.noted(), []);
}

/// Windows would share a real screen here.
#[cfg(not(windows))]
#[tokio::test]
async fn a_refusal_of_something_else_leaves_deafen_alone() {
    let mut member = Member::in_a_call().await;
    member.press(ClientCommand::Deafen(true));
    member.server_hears("voice:setMediaState", 1).await;
    member.wait(200).await;
    member.computer.forget();
    member.server.refuse_media(Some("visual_limit_reached"));
    let source = voxly_platform::capture::sources().remove(0);
    let sound = false;
    member.press(ClientCommand::Share { source, sound });
    member.server_hears("voice:setMediaState", 3).await;
    member.wait(200).await;
    assert!(member.voice.deafened && !member.voice.heard && !member.is_sharing);
    assert_eq!(member.computer.noted(), []);
}

#[tokio::test]
async fn what_is_pressed_on_the_way_into_another_channel_counts_there() {
    let in_stage = |it: &Member| it.room.as_deref() == Some("stage");
    let silent = [
        ClientCommand::Mute as fn(bool) -> _,
        ClientCommand::Deafen as fn(bool) -> _,
    ];
    for command in silent {
        let mut member = Member::in_a_call().await;
        member.server.hold_answers("voice:join");
        let stage = json!({ "roomId": "stage" });
        member.server.send("voice:moveTo", stage);
        member.server_hears("voice:join", 2).await;
        member.press(command(true));
        member.until("silent", |it| !it.voice.heard).await;
        member.computer.forget();
        member.server.let_answers_go("voice:join", false);
        member.until("moved", in_stage).await;
        member.wait(200).await;
        assert!(!member.voice.heard);
        assert_eq!(member.computer.noted(), []);
        assert_eq!(member.told().0, false);

        // And it can be taken back there.
        member.press(command(false));
        member.until("heard", |it| it.voice.heard).await;
    }

    // Also the other way round: it is not forgotten that they can hear again.
    let mut member = Member::in_a_call().await;
    member.press(ClientCommand::Deafen(true));
    member.until("deafened", |it| it.voice.deafened).await;
    member.wait(100).await;
    member.server.hold_answers("voice:join");
    let stage = json!({ "roomId": "stage" });
    member.server.send("voice:moveTo", stage);
    member.server_hears("voice:join", 2).await;
    member.press(ClientCommand::Deafen(false));
    member.wait(100).await;
    member.server.let_answers_go("voice:join", false);
    member.until("moved", in_stage).await;
    member.until("undeafened", |it| !it.voice.deafened).await;
}

#[tokio::test]
async fn a_microphone_that_goes_before_the_answer_is_not_said_to_be_there() {
    let mut member = Member::start().await;
    member.server.hold_answers("voice:join");
    member.press(ClientCommand::Join("lobby".into()));
    member.server_hears("voice:join", 1).await;
    assert_eq!(member.told().0, true);
    member.computer.set_microphones(&[]);
    member.wait(200).await;
    member.server.let_answers_go("voice:join", false);
    member.server_hears("voice:setMediaState", 1).await;
    member.wait(100).await;
    assert_eq!(member.told().0, false);
}

#[tokio::test]
async fn a_lost_microphone_is_not_promised_to_come_back_after_a_move() {
    let mut member = Member::in_a_call().await;
    member.computer.set_microphones(&[]);
    let lost = |it: &Member| it.troubles == [CallTrouble::MicrophoneLost];
    member.until("said", lost).await;
    let stage = json!({ "roomId": "stage" });
    member.server.send("voice:moveTo", stage);
    member
        .until("moved", |it| it.room.as_deref() == Some("stage"))
        .await;
    member
        .until("no promise", |it| it.troubles.is_empty())
        .await;
    member.computer.set_microphones(&["microphone"]);
    member.computer.forget();
    member.wait(300).await;
    assert_eq!(member.computer.noted(), []);
}

#[tokio::test]
async fn leaving_without_a_connection_is_said_once_there_is_one() {
    let mut member = Member::in_a_call().await;
    member.server.close_sockets();
    member.until("lost", |it| it.is_lost).await;
    member.press(ClientCommand::Leave);
    member.until("left", |it| it.room.is_none()).await;
    assert_eq!(member.server.times_heard("voice:leave"), 0);
    member.server_hears("voice:leave", 1).await;
    assert_eq!(member.server.heard("voice:leave"), ["lobby"]);
    assert_eq!(member.server.times_heard("voice:join"), 1);
}

/// Whoever ends the program does not wait for more than this.
async fn end(member: &Member) -> Duration {
    let (tell, ended) = oneshot::channel();
    let start = std::time::Instant::now();
    member.press(ClientCommand::Finish(tell));
    let _ = timeout(Duration::from_secs(5), ended)
        .await
        .expect("no end");
    start.elapsed()
}

#[tokio::test]
async fn the_end_is_over_once_the_server_knows_that_the_member_left() {
    let member = Member::in_a_call().await;
    end(&member).await;
    assert_eq!(member.server.heard("voice:leave"), ["lobby"]);

    // On the way in, the server may let them in all the same.
    let mut member = Member::start().await;
    member.server.hold_answers("voice:join");
    member.press(ClientCommand::Join("lobby".into()));
    member.server_hears("voice:join", 1).await;
    end(&member).await;
    assert_eq!(member.server.heard("voice:leave"), ["lobby"]);
}

#[tokio::test]
async fn the_end_does_not_wait_long_for_a_server_that_says_nothing() {
    let member = Member::in_a_call().await;
    member.server.fall_silent(true);
    let took = end(&member).await;
    assert!(took < Duration::from_secs(2), "{took:?}");
    assert_eq!(member.server.heard("voice:leave"), ["lobby"]);

    let mut member = Member::in_a_call().await;
    member.server.close_sockets();
    member.until("lost", |it| it.is_lost).await;
    let took = end(&member).await;
    assert!(took < Duration::from_millis(300), "{took:?}");
}

/// The program died in a call, and the server holds the place for whoever comes back.
#[tokio::test]
async fn a_place_from_before_a_crash_is_given_back_once() {
    let mut member = Member::start().await;
    let there = |member: &Member| {
        let there = [in_voice("z"), in_voice("u")];
        let snapshot = member.server.set_voice("stage", &there, None);
        member.server.send("voice:snapshot", snapshot);
    };
    // Somebody else's place is theirs.
    let snapshot = member.server.set_voice("lobby", &[in_voice("z")], None);
    member.server.send("voice:snapshot", snapshot);
    member.wait(100).await;
    assert_eq!(member.server.times_heard("voice:leave"), 0);
    there(&member);
    member.server_hears("voice:leave", 1).await;
    // Still there, it is another Device's.
    there(&member);
    member.wait(100).await;
    assert_eq!(member.server.heard("voice:leave"), ["stage"]);
}

#[tokio::test]
async fn no_place_is_given_back_by_whoever_is_in_a_call_or_on_the_way() {
    let mut member = Member::start().await;
    member.server.hold_answers("voice:join");
    member.press(ClientCommand::Join("lobby".into()));
    member.server_hears("voice:join", 1).await;
    let snapshot = member.server.set_voice("lobby", &[in_voice("u")], None);
    member.server.send("voice:snapshot", snapshot.clone());
    member.wait(100).await;
    member.server.let_answers_go("voice:join", false);
    member.until("joined", |it| it.room.is_some()).await;
    member.server.send("voice:snapshot", snapshot.clone());
    member.wait(100).await;
    // On the way back it is their own, too.
    member.server.close_sockets();
    member.until("lost", |it| it.is_lost).await;
    member.server.hold_answers("voice:join");
    member.server_hears("voice:join", 2).await;
    member.server.send("voice:snapshot", snapshot);
    member.wait(100).await;
    assert_eq!(member.server.times_heard("voice:leave"), 0);
    assert_eq!(member.room.as_deref(), Some("lobby"));
}

#[tokio::test]
async fn a_return_does_not_undo_a_switch() {
    let mut member = Member::in_a_call().await;
    member.server.refuse_to_let_in("visual_limit_reached");
    member.lose_the_connection(false).await;
    member
        .until("said", |it| it.troubles == [CallTrouble::NotBack])
        .await;
    member.server.let_in_again();
    member.server.hold_answers("voice:join");
    member.press(ClientCommand::Join("stage".into()));
    member.wait(3_000).await;
    member.server.let_answers_go("voice:join", false);
    member
        .until("moved", |it| it.room.as_deref() == Some("stage"))
        .await;
    member.wait(300).await;
    let joins = member.server.heard("voice:join");
    assert_eq!(joins.last().unwrap()["roomId"], "stage");
    assert_eq!(member.troubles, []);
}

/// Everything that restores something must not restore this.
#[tokio::test]
async fn an_owners_mute_holds_through_everything() {
    let mut member = Member::in_a_call().await;
    member.owner(true, false).await;
    assert!(!member.voice.heard);
    member.computer.forget();

    member.press(ClientCommand::Mute(false));
    for deafened in [true, false] {
        member.press(ClientCommand::Deafen(deafened));
        member.until("so", |it| it.voice.deafened == deafened).await;
    }
    // Another microphone, none at all, and the first one again.
    for there in [&["another"][..], &[], &["microphone"]] {
        member.computer.set_microphones(there);
        member.wait(100).await;
    }
    // A connection built anew, twice: by a snapshot with new media, and when asked to.
    for instance in ["one", "two"] {
        let other = with(in_voice("z"), json!({ "mediaInstanceId": instance }));
        member.server.show_voice(&[other]);
        member.wait(100).await;
    }
    let again = json!({ "roomId": "lobby", "fromUserId": "z", "mediaInstanceId": "two",
        "signal": { "type": "recovery-request" } });
    member.server.send("rtc:signal", again);
    member.wait(100).await;
    // A lost connection, and one that ended everything.
    for on_purpose in [false, true] {
        member.lose_the_connection(on_purpose).await;
        assert!(member.voice.owner_muted);
    }
    // Moved, and into another channel by the member's own choice.
    member
        .server
        .send("voice:moveTo", json!({ "roomId": "stage" }));
    let in_stage = |it: &Member| it.room.as_deref() == Some("stage");
    member.until("moved", in_stage).await;
    member.press(ClientCommand::Join("lobby".into()));
    member
        .until("back", |it| it.room.as_deref() == Some("lobby"))
        .await;
    member.wait(100).await;
    assert!(member.voice.owner_muted && !member.voice.heard);
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    // Nor did this side ever claim it, before or after the server's own correction.
    let claims = |event: &str| {
        let heard = member.server.heard(event).into_iter();
        heard.filter(|sent| sent["media"]["mic"] == true).count()
    };
    assert_eq!(
        (claims("voice:join"), claims("voice:setMediaState")),
        (1, 0)
    );

    // What the member wanted all along.
    member.owner(false, false).await;
    member.until("heard", |it| it.voice.heard).await;
    assert_eq!(member.noted(Noted::Heard(true)), 1);
    member.wait(100).await;
    assert_eq!(member.told().0, true);
}

/// The first that is heard of it is the answer to the return, and older news may follow.
#[tokio::test]
async fn an_owners_mute_during_an_outage_counts_from_the_return() {
    let mut member = Member::in_a_call().await;
    member.server.moderate(true, false);
    member.lose_the_connection(false).await;
    assert!(member.voice.owner_muted && !member.voice.heard);
    member.computer.forget();
    // About the others, and nothing about the member.
    let news = json!({ "roomId": "stage", "viewerInVoiceRoom": false, "members": [] });
    member.server.send("voice:snapshot", news);
    member.press(ClientCommand::Deafen(true));
    member.press(ClientCommand::Deafen(false));
    member.wait(300).await;
    assert_eq!(member.computer.noted(), []);

    // Nobody goes live before the server had a say, and what was pressed meanwhile does not
    // hide what it says.
    member.owner(false, false).await;
    member.press(ClientCommand::Mute(true));
    member.until("muted", |it| !it.voice.heard).await;
    member.computer.forget();
    member.server.moderate(true, false);
    member.server.hold_answers("voice:join");
    member.lose_the_connection(false).await;
    member.press(ClientCommand::Mute(false));
    member.press(ClientCommand::Deafen(true));
    member.wait(100).await;
    // The answer to the return alone has to be enough.
    member.server.hold_answers("voice:setMediaState");
    member.server.let_answers_go("voice:join", false);
    member
        .until("the owner's word", |it| it.voice.owner_muted)
        .await;
    member.wait(300).await;
    assert!(!member.voice.heard);
    assert_eq!(member.computer.noted(), []);
}

#[tokio::test]
async fn an_owners_deafen_leaves_the_microphone_and_the_members_own_alone() {
    let mut member = Member::in_a_call().await;
    member.owner(false, true).await;
    assert!(member.voice.heard && !member.voice.deafened);
    member.press(ClientCommand::Mute(true));
    member.until("muted", |it| !it.voice.heard).await;
    member.owner(false, false).await;
    assert!(!member.voice.deafened && !member.voice.heard);
}

#[tokio::test]
async fn a_lost_microphone_keeps_the_call_and_comes_back_to_what_it_was() {
    let mut member = Member::in_a_call().await;
    member.computer.set_microphones(&[]);
    member.until("lost", |it| !it.voice.heard).await;
    let lost = |it: &Member| it.troubles == [CallTrouble::MicrophoneLost];
    member.until("said", lost).await;
    member.wait(100).await;
    assert_eq!(member.told().0, false);
    assert_eq!(member.room.as_deref(), Some("lobby"));

    // Also over a lost connection.
    member.lose_the_connection(false).await;
    member.computer.set_microphones(&["microphone"]);
    let heard = |it: &Member| it.voice.heard && it.troubles.is_empty();
    member.until("heard", heard).await;
    member.wait(100).await;
    assert_eq!(member.told().0, true);

    // Whoever was muted misses nothing, and stays muted.
    member.press(ClientCommand::Mute(true));
    member.until("muted", |it| !it.voice.heard).await;
    member.computer.forget();
    member.computer.set_microphones(&[]);
    member.wait(100).await;
    assert!(member.troubles.is_empty());
    member.computer.set_microphones(&["microphone"]);
    member.wait(100).await;
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    member.press(ClientCommand::Mute(false));
    member.until("heard", |it| it.voice.heard).await;
}

#[tokio::test]
async fn missing_speakers_are_said_and_keep_the_call() {
    let mut member = Member::in_a_call().await;
    member.computer.set_speakers(&[]);
    member
        .until("said", |it| it.troubles == [CallTrouble::NoSpeakers])
        .await;
    assert!(member.voice.heard);
    member.computer.set_speakers(&["others"]);
    member.until("back", |it| it.troubles.is_empty()).await;
}

#[tokio::test]
async fn a_refused_switch_changes_nothing() {
    let mut member = Member::in_a_call().await;
    member.computer.forget();
    member.server.refuse_to_let_in("forbidden");
    member.press(ClientCommand::Join("stage".into()));
    member.until("refused", |it| it.not_joined == 1).await;
    member.wait(100).await;
    assert_eq!(member.room.as_deref(), Some("lobby"));
    assert_eq!(member.computer.noted(), []);
    assert_eq!(member.server.times_heard("voice:leave"), 0);
    member.press(ClientCommand::Mute(true));
    member.until("muted", |it| !it.voice.heard).await;
}

#[tokio::test]
async fn a_move_keeps_what_the_member_had_and_a_choice_starts_afresh() {
    let mut member = Member::in_a_call().await;
    let in_stage = |it: &Member| it.room.as_deref() == Some("stage");
    let in_lobby = |it: &Member| it.room.as_deref() == Some("lobby");
    member.press(ClientCommand::Mute(true));
    member.press(ClientCommand::Deafen(true));
    member.until("deafened", |it| it.voice.deafened).await;
    member.computer.forget();
    member
        .server
        .send("voice:moveTo", json!({ "roomId": "stage" }));
    member.until("moved", in_stage).await;
    assert!(member.voice.deafened && !member.voice.heard);
    member.press(ClientCommand::Deafen(false));
    member.until("undeafened", |it| !it.voice.deafened).await;
    member.wait(100).await;
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    assert_eq!(member.opened(), 0);

    member.press(ClientCommand::Join("lobby".into()));
    member.until("there", in_lobby).await;
    assert!(member.voice.heard);
    // The server takes the member out of the channel before by itself.
    assert_eq!(member.server.times_heard("voice:leave"), 0);
}

#[tokio::test]
async fn nobody_is_heard_in_the_afk_channel() {
    let mut member = Member::in_a_call().await;
    member
        .server
        .send("voice:moveTo", json!({ "roomId": "away" }));
    member
        .until("moved", |it| it.room.as_deref() == Some("away"))
        .await;
    assert!(member.voice.locked && !member.voice.heard);
    member.wait(100).await;
    member.computer.forget();
    member.press(ClientCommand::Mute(false));
    for deafened in [true, false] {
        member.press(ClientCommand::Deafen(deafened));
        member.until("so", |it| it.voice.deafened == deafened).await;
    }
    member.lose_the_connection(false).await;
    assert_eq!(member.computer.noted(), []);
    // Coming here by choice opens none either, and leaving for another channel does.
    member.press(ClientCommand::Join("lobby".into()));
    member.until("heard", |it| it.voice.heard).await;
}

#[tokio::test]
async fn an_owner_ends_the_call_and_says_why() {
    let mut member = Member::in_a_call().await;
    let left = json!({ "roomId": "lobby", "reason": "owner_disconnect" });
    member.server.send("voice:forceLeave", left);
    member.until("out", |it| it.room.is_none()).await;
    let by_owner = Removed::By(VoiceForceLeaveReason::OwnerDisconnect);
    assert_eq!(member.removed, Some(by_owner));
    member.wait(100).await;
    let last = member.computer.noted().pop();
    assert_eq!(last, Some(Noted::MicrophoneClosed));
}

#[tokio::test]
async fn a_return_without_an_answer_is_tried_again_and_a_refused_one_ends_the_call() {
    let mut member = Member::in_a_call().await;
    member.server.hold_answers("voice:join");
    member.server.close_sockets();
    let not_back = |it: &Member| it.troubles == [CallTrouble::NotBack];
    member.until("not back", not_back).await;
    assert_eq!(member.room.as_deref(), Some("lobby"));
    member.server.let_answers_go("voice:join", true);
    member.until("back", |it| it.troubles.is_empty()).await;
    // It is the same call: nothing was closed or silenced meanwhile.
    let all = [Noted::MicrophoneOpened, Noted::Heard(true)];
    assert_eq!(member.computer.noted(), all);
    let joins = member.server.heard("voice:join");
    let instances: Vec<_> = joins.iter().map(|join| &join["mediaInstanceId"]).collect();
    assert!(instances.iter().all(|instance| *instance == instances[0]));

    member.server.refuse_to_let_in("room_not_found");
    member.server.close_sockets();
    member.until("out", |it| it.room.is_none()).await;
    assert_eq!(member.removed, Some(Removed::NotLetBack));
}

#[tokio::test]
async fn an_offer_waits_for_the_return() {
    let mut member = Member::in_a_call().await;
    member.server.hold_answers("voice:join");
    // Out of the news about others there comes an offer, and the server takes none of it
    // before the member is back in the channel.
    member.server.close_sockets();
    member.server_hears("voice:join", 2).await;
    member.server.show_voice(&[in_voice("z")]);
    member.wait(300).await;
    assert_eq!(member.links, [Some(Link::Connecting)]);
    assert_eq!(member.server.times_heard("rtc:signal"), 0);
    member.server.let_answers_go("voice:join", false);
    member.server_hears("rtc:signal", 1).await;
    let first = &member.server.heard("rtc:signal")[0];
    assert_eq!(first["signal"]["type"], "offer");
    assert_eq!(first["toUserId"], "z");
}

/// As long as a connection has to come up.
#[tokio::test]
async fn a_request_for_a_new_connection_waits_for_the_return_too() {
    let mut member = Member::in_a_call().await;
    // It falls to them to offer, and they never do.
    member.server.show_voice(&[in_voice("a")]);
    member.wait(8_500).await;
    assert_eq!(member.server.times_heard("rtc:signal"), 0);
    member.server.hold_answers("voice:join");
    member.server.close_sockets();
    member.server_hears("voice:join", 2).await;
    member.wait(2_000).await;
    assert_eq!(member.links.last(), Some(&Some(Link::Reconnecting)));
    assert_eq!(member.server.times_heard("rtc:signal"), 0);
    member.server.let_answers_go("voice:join", false);
    member.server_hears("rtc:signal", 1).await;
    member.wait(300).await;
    let said = member.server.heard("rtc:signal");
    let [request] = said.as_slice() else {
        panic!("{said:?}");
    };
    assert_eq!(request["signal"], json!({ "type": "recovery-request" }));
    assert_eq!(request["toUserId"], "a");
}

#[tokio::test]
async fn whoever_was_disconnected_on_purpose_comes_back_with_new_media() {
    let mut member = Member::in_a_call().await;
    member.server.show_voice(&[in_voice("z")]);
    member.until("a link", |it| !it.links.is_empty()).await;
    member.lose_the_connection(true).await;
    assert_eq!(member.links.last(), Some(&None));
    let joins = member.server.heard("voice:join");
    assert_ne!(joins[0]["mediaInstanceId"], joins[1]["mediaInstanceId"]);
    assert!(member.voice.heard);
}

fn sharing() -> Value {
    let media = json!({ "mic": true, "camera": false, "screen": true, "deafened": false,
        "speaking": false });
    with(in_voice("z"), json!({ "media": media }))
}

impl Member {
    async fn watching_z(&mut self) {
        self.server.show_voice(&[sharing()]);
        self.until("a link", |it| !it.links.is_empty()).await;
        self.press(ClientCommand::Watch {
            user: "z".into(),
            kind: voxly_contract::signal::MediaKind::Screen,
            on: true,
        });
        self.server_hears("voice:setVisualSubscriptions", 1).await;
    }
}

#[tokio::test]
async fn what_was_watched_is_asked_for_again_after_a_short_outage() {
    let mut member = Member::in_a_call().await;
    member.watching_z().await;
    member.server.hold_answers("voice:setVisualSubscriptions");
    member.lose_the_connection(false).await;
    member.server.show_voice(&[sharing()]);
    member.server_hears("voice:setVisualSubscriptions", 2).await;
    member
        .until("said", |it| it.troubles == [CallTrouble::NotWatching])
        .await;
    member
        .server
        .let_answers_go("voice:setVisualSubscriptions", true);
    // It joins again, and the server says who is there after every join.
    member.server_hears("voice:join", 3).await;
    member.server.show_voice(&[sharing()]);
    member.until("back", |it| it.troubles.is_empty()).await;
    let asked = member.server.heard("voice:setVisualSubscriptions");
    assert_eq!(asked.first(), asked.last());
}

#[tokio::test]
async fn what_was_watched_waits_for_whoever_showed_it_also_after_a_long_outage() {
    let mut member = Member::in_a_call().await;
    member.watching_z().await;
    member.lose_the_connection(true).await;
    // The server refuses the whole list over one member who is not there. Who is, it says
    // after the return, and not everybody returns at once.
    assert_eq!(member.server.times_heard("voice:setVisualSubscriptions"), 1);
    member.server.show_voice(&[]);
    member.wait(200).await;
    assert_eq!(member.server.times_heard("voice:setVisualSubscriptions"), 1);
    member.server.show_voice(&[sharing()]);
    member.server_hears("voice:setVisualSubscriptions", 2).await;
    let asked = member.server.heard("voice:setVisualSubscriptions");
    assert_eq!(asked[0], asked[1]);
    assert_eq!(member.troubles, []);
}

fn with_media(user: &str, instance: &str) -> Value {
    with(in_voice(user), json!({ "mediaInstanceId": instance }))
}

fn signal(user: &str, instance: &str, signal: Value) -> Value {
    json!({ "roomId": "lobby", "fromUserId": user, "mediaInstanceId": instance, "signal": signal })
}

fn offers(member: &Member) -> usize {
    let sent = member.server.heard("rtc:signal").into_iter();
    sent.filter(|sent| sent["signal"]["type"] == "offer")
        .count()
}

#[tokio::test]
async fn a_reload_replaces_the_connection_and_the_same_news_does_not() {
    let mut member = Member::in_a_call().await;
    for _ in 0..3 {
        member.server.show_voice(&[with_media("z", "one")]);
        member.wait(100).await;
    }
    assert_eq!((member.links.len(), offers(&member)), (1, 1));
    member.server.show_voice(&[with_media("z", "two")]);
    member.server_hears_offers(2).await;

    // What the page before said last comes too late, and what this one says counts.
    let again = json!({ "type": "recovery-request" });
    let late = signal("z", "one", again.clone());
    member.server.send("rtc:signal", late);
    member.wait(300).await;
    assert_eq!(offers(&member), 2);
    member.server.send("rtc:signal", signal("z", "two", again));
    member.server_hears_offers(3).await;

    // Whoever is no longer there has no connection.
    member.server.show_voice(&[]);
    member
        .until("gone", |it| it.links.last() == Some(&None))
        .await;
}

#[tokio::test]
async fn a_signal_that_comes_before_its_member_makes_one_connection() {
    let mut member = Member::in_a_call().await;
    let route = json!({ "type": "candidate", "candidate": {
        "candidate": "candidate:1 1 udp 1 127.0.0.1 9 typ host", "sdpMid": "0", "sdpMLineIndex": 0 } });
    member.server.send("rtc:signal", signal("z", "one", route));
    member.wait(200).await;
    member.server.show_voice(&[with_media("z", "one")]);
    member.server_hears_offers(1).await;
    member.wait(300).await;
    assert_eq!(offers(&member), 1);
}

/// Windows would share a real screen here.
#[cfg(not(windows))]
#[tokio::test]
async fn a_share_ends_with_a_switch_and_not_with_a_refused_one() {
    let mut member = Member::in_a_call().await;
    let source = voxly_platform::capture::sources().remove(0);
    member.press(ClientCommand::Share {
        source,
        sound: false,
    });
    let shares = |member: &Member| member.server.own_state()["media"]["screen"] == true;
    member.server_hears("voice:setMediaState", 1).await;
    member.wait(300).await;
    assert!(shares(&member));
    member.server.refuse_to_let_in("forbidden");
    member.press(ClientCommand::Join("stage".into()));
    member.until("refused", |it| it.not_joined == 1).await;
    member.press(ClientCommand::Join("lobby".into()));
    member.wait(100).await;
    assert!(shares(&member));
    member.server.let_in_again();
    member.press(ClientCommand::Join("stage".into()));
    let in_stage = |it: &Member| it.room.as_deref() == Some("stage");
    member.until("there", in_stage).await;
    member.wait(200).await;
    let joined = member.server.heard("voice:join").pop().unwrap();
    assert_eq!(joined["media"]["screen"], false);
    assert!(!shares(&member) && !member.is_sharing);

    // Nor does it come back after an interruption that ended everything.
    let source = voxly_platform::capture::sources().remove(0);
    let sound = false;
    member.press(ClientCommand::Share { source, sound });
    member.until("shared", |it| it.is_sharing).await;
    member.lose_the_connection(true).await;
    assert!(!shares(&member) && !member.is_sharing);
}

// How it sounds, and the test of the microphone.

impl Member {
    fn set(&mut self, change: impl FnOnce(&mut SoundSettings)) {
        change(&mut self.settings);
        self.press(ClientCommand::Sound(self.settings.clone()));
    }

    async fn test_starts(&mut self) {
        self.press(ClientCommand::TestMicrophone(true));
        self.until("a test", |it| it.test == MicrophoneTest::Listening)
            .await;
    }

    /// Until it is over and everything it did is taken back.
    async fn test_ends(&mut self) {
        self.press(ClientCommand::TestMicrophone(false));
        self.until("no test", |it| it.test == MicrophoneTest::Off)
            .await;
        self.wait(200).await;
    }

    fn cues(&self) -> Vec<&'static str> {
        let all = self.computer.noted().into_iter();
        let cues = all.filter_map(|noted| match noted {
            Noted::Cue(name) => Some(name),
            _ => None,
        });
        cues.collect()
    }
}

fn device(name: &str) -> Device {
    Device {
        id: name.into(),
        name: format!("The {name}"),
    }
}

/// The web client's own files.
fn cue_file(cue: Cue) -> &'static [u8] {
    let mut name = String::new();
    for letter in cue.name().chars() {
        if letter.is_uppercase() {
            name.push('-');
        }
        name.push(letter.to_ascii_lowercase());
    }
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src/web/sounds");
    std::fs::read(format!("{folder}/{name}.wav"))
        .unwrap()
        .leak()
}

fn with_cues(devices: Devices) -> Setup {
    Setup {
        cues: cue_file,
        ..devices.into()
    }
}

#[tokio::test]
async fn a_test_outside_a_call_opens_the_microphone_for_the_member_alone() {
    let mut member = Member::start().await;
    member.test_starts().await;
    member.wait(100).await;
    let all = [Noted::MicrophoneOpened, Noted::Listening(true)];
    assert_eq!(member.computer.noted(), all);
    member.computer.forget();
    member.press(ClientCommand::TestMicrophone(false));
    member
        .until("over", |it| it.test == MicrophoneTest::Off)
        .await;
    member.wait(200).await;
    let all = [Noted::Listening(false), Noted::MicrophoneClosed];
    assert_eq!(member.computer.noted(), all);
    assert_eq!(member.server.times_heard("voice:join"), 0);
    let steps = [
        MicrophoneTest::Starting,
        MicrophoneTest::Listening,
        MicrophoneTest::Off,
    ];
    assert_eq!(member.tests, steps);
}

#[tokio::test]
async fn a_test_in_a_call_deafens_first_and_then_takes_back_just_that() {
    let mut member = Member::in_a_call().await;
    member.computer.forget();
    member.server.hold_answers("voice:setMediaState");
    member.press(ClientCommand::TestMicrophone(true));
    member.until("deafened", |it| it.voice.deafened).await;
    member.wait(200).await;
    // The server has not said yes, so the member does not listen. Nobody hears them already.
    assert_eq!(member.computer.noted(), [Noted::Heard(false)]);
    assert_eq!(member.test, MicrophoneTest::Starting);
    member.server.let_answers_go("voice:setMediaState", false);
    member
        .until("a test", |it| it.test == MicrophoneTest::Listening)
        .await;
    assert_eq!(member.told(), (false.into(), true.into()));
    member.wait(50).await;

    // None of the buttons ends it halfway.
    for command in [
        ClientCommand::Deafen(false),
        ClientCommand::Mute(false),
        ClientCommand::Mute(true),
    ] {
        member.press(command);
    }
    member.wait(200).await;
    assert!(member.voice.deafened && !member.voice.heard);
    assert_eq!(member.test, MicrophoneTest::Listening);

    member.test_ends().await;
    assert!(member.voice.heard && !member.voice.deafened);
    assert_eq!(member.told(), (true.into(), false.into()));
    let all = [
        Noted::Heard(false),
        Noted::Listening(true),
        Noted::Listening(false),
        Noted::Heard(true),
    ];
    assert_eq!(member.computer.noted(), all);
}

#[tokio::test]
async fn after_a_test_the_member_is_as_muted_and_deafened_as_before() {
    let mut member = Member::in_a_call().await;
    member.press(ClientCommand::Mute(true));
    member.until("muted", |it| !it.voice.heard).await;
    member.computer.forget();
    member.test_starts().await;
    member.test_ends().await;
    assert!(!member.voice.deafened && !member.voice.heard);

    member.press(ClientCommand::Deafen(true));
    member.until("deafened", |it| it.voice.deafened).await;
    member.server_hears("voice:setMediaState", 4).await;
    member.test_starts().await;
    member.test_ends().await;
    assert!(member.voice.deafened);
    assert_eq!(member.told(), (false.into(), true.into()));
    let once = [Noted::Listening(true), Noted::Listening(false)];
    assert_eq!(member.computer.noted(), [once, once].concat());
}

#[tokio::test]
async fn a_test_closes_a_microphone_that_only_it_needed() {
    let mut member = Member::start().await;
    member.computer.refuse(Some(Unheard::Refused));
    member.press(ClientCommand::Join("lobby".into()));
    member.until("in", |it| it.room.is_some()).await;
    member.press(ClientCommand::TestMicrophone(true));
    let refused = MicrophoneTest::Failed(Unheard::Refused);
    member.until("refused", |it| it.test == refused).await;
    member.until("undeafened", |it| !it.voice.deafened).await;
    member.computer.refuse(None);
    member.computer.forget();
    member.test_starts().await;
    member.test_ends().await;
    let all = [
        Noted::MicrophoneOpened,
        Noted::Listening(true),
        Noted::Listening(false),
        Noted::MicrophoneClosed,
    ];
    assert_eq!(member.computer.noted(), all);
    assert!(!member.voice.heard && !member.voice.deafened);
}

#[tokio::test]
async fn an_owners_word_during_a_test_changes_nothing_that_is_heard() {
    let mut member = Member::in_a_call().await;
    member.computer.forget();
    member.owner(true, false).await;
    member.test_starts().await;
    member.owner(false, false).await;
    member.owner(false, true).await;
    member.wait(100).await;
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    // An owner deafens the member now, so what the test did cannot be taken back yet.
    member.press(ClientCommand::TestMicrophone(false));
    member
        .until("over", |it| it.test == MicrophoneTest::Off)
        .await;
    member.wait(200).await;
    assert!(member.voice.deafened);
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    member.owner(false, false).await;
    member.until("heard", |it| it.voice.heard).await;
    assert!(!member.voice.deafened);
    assert_eq!(member.noted(Noted::Heard(true)), 1);
}

#[tokio::test]
async fn a_member_who_joins_during_a_test_is_not_heard_until_it_ends() {
    let mut member = Member::start().await;
    member.test_starts().await;
    member.press(ClientCommand::Join("lobby".into()));
    member.until("in", |it| it.room.is_some()).await;
    member.until("deafened", |it| it.voice.deafened).await;
    // From one channel to another, too.
    member.press(ClientCommand::Join("stage".into()));
    let in_stage = |it: &Member| it.room.as_deref() == Some("stage");
    member.until("there", in_stage).await;
    let target = json!({ "roomId": "lobby" });
    member.server.send("voice:moveTo", target);
    let in_lobby = |it: &Member| it.room.as_deref() == Some("lobby");
    member.until("moved", in_lobby).await;
    member.wait(200).await;
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    assert_eq!(member.test, MicrophoneTest::Listening);
    assert!(member.voice.deafened);
    member.test_ends().await;
    assert!(member.voice.heard && !member.voice.deafened);

    // Leaving does not end one, and closes no microphone that it needs.
    member.test_starts().await;
    member.computer.forget();
    member.press(ClientCommand::Leave);
    member.until("out", |it| it.room.is_none()).await;
    member.wait(200).await;
    assert_eq!(member.computer.noted(), []);
    assert_eq!(member.test, MicrophoneTest::Listening);
    member.test_ends().await;
    assert_eq!(member.noted(Noted::MicrophoneClosed), 1);
}

#[tokio::test]
async fn a_test_that_cannot_go_on_ends_and_leaves_nobody_deafened() {
    let mut member = Member::in_a_call().await;
    member.server.refuse_media(Some("rate_limited"));
    member.press(ClientCommand::TestMicrophone(true));
    let said = |it: &Member| it.test == MicrophoneTest::Off && it.troubles == [CallTrouble::Deafen];
    member.until("refused", said).await;
    assert!(member.voice.heard && !member.voice.deafened);
    assert_eq!(member.noted(Noted::Listening(true)), 0);
    member.server.refuse_media(None);

    member.test_starts().await;
    member.computer.set_microphones(&[]);
    let gone = MicrophoneTest::Failed(Unheard::Missing);
    member.until("gone", |it| it.test == gone).await;
    member.until("undeafened", |it| !it.voice.deafened).await;
    assert!(!member.voice.heard);
    // Without the test the others would hear the member, so the window says why they do not.
    assert_eq!(member.troubles, [CallTrouble::MicrophoneLost]);
    member.computer.set_microphones(&["microphone"]);
    member.until("heard", |it| it.voice.heard).await;
    // What went wrong before is not said again.
    member.press(ClientCommand::TestMicrophone(false));
    member
        .until("over", |it| it.test == MicrophoneTest::Off)
        .await;
}

#[tokio::test]
async fn a_test_during_an_outage_is_taken_back_after_the_return() {
    let mut member = Member::in_a_call().await;
    member.test_starts().await;
    member.server.hold_answers("voice:join");
    member.server.close_sockets();
    member.until("lost", |it| it.is_lost).await;
    member.press(ClientCommand::TestMicrophone(false));
    member
        .until("over", |it| it.test == MicrophoneTest::Off)
        .await;
    member.server_hears("voice:join", 2).await;
    member.wait(100).await;
    // Whether an owner muted the member meanwhile, nobody has said yet.
    assert!(member.voice.deafened && !member.voice.heard);
    member.server.let_answers_go("voice:join", false);
    member.until("heard", |it| it.voice.heard).await;
    assert_eq!(member.told(), (true.into(), false.into()));
}

/// The server may or may not have heard that the member wants to hear again.
#[tokio::test]
async fn a_connection_lost_as_a_test_ends_leaves_nobody_deafened() {
    let mut member = Member::in_a_call().await;
    member.test_starts().await;
    member.server.hold_answers("voice:setMediaState");
    member.press(ClientCommand::TestMicrophone(false));
    member
        .until("over", |it| it.test == MicrophoneTest::Off)
        .await;
    member.server_hears("voice:setMediaState", 2).await;
    assert!(member.voice.deafened && !member.voice.heard);
    member.server.close_sockets();
    member.until("lost", |it| it.is_lost).await;
    member.server.let_answers_go("voice:setMediaState", false);
    member.until("heard", |it| it.voice.heard).await;
    assert!(!member.voice.deafened && member.troubles.is_empty());
    assert_eq!(member.told(), (true.into(), false.into()));
}

/// The dialog and a cue use the speakers too, and what was wrong then is over.
#[tokio::test]
async fn speakers_that_were_missing_before_a_call_are_not_missing_in_it() {
    let mut member = Member::start().await;
    member.computer.set_speakers(&[]);
    member.press(ClientCommand::ListDevices(true));
    let said = |it: &Member| it.troubles == [CallTrouble::NoSpeakers];
    member.until("said", said).await;
    member.press(ClientCommand::ListDevices(false));
    member.until("closed", |it| it.troubles.is_empty()).await;
    member.computer.set_speakers(&["speakers"]);
    member.press(ClientCommand::Join("lobby".into()));
    member.until("heard", |it| it.voice.heard).await;
    member.wait(100).await;
    assert_eq!(member.troubles, []);
}

#[tokio::test]
async fn whoever_is_not_heard_through_their_own_microphone_is_heard_through_no_other() {
    let mut member = Member::start_with(|devices| {
        let mut setup = Setup::from(devices);
        setup.settings.microphone = Some(device("headset"));
        setup
    })
    .await;
    member.press(ClientCommand::Join("lobby".into()));
    member.until("in", |it| it.room.is_some()).await;
    let missing = CallTrouble::Microphone(Unheard::Missing);
    member.until("why", |it| it.troubles == [missing]).await;
    assert_eq!(member.computer.noted(), []);

    member.press(ClientCommand::ListDevices(true));
    let listed = |it: &Member| it.there.microphones == [device("microphone")];
    member.until("a list", listed).await;
    let both = ["microphone", "headset"];
    member.computer.set_microphones(&both);
    let listed = |it: &Member| it.there.microphones == both.map(device);
    member.until("a new list", listed).await;
    member.press(ClientCommand::Mute(false));
    member.until("heard", |it| it.voice.heard).await;

    // Its place is not taken by another one while it is away, either.
    member.computer.set_microphones(&["microphone"]);
    let lost = [CallTrouble::MicrophoneLost];
    member.until("lost", |it| it.troubles == lost).await;
    member.set(|it| it.microphone = Some(device("microphone")));
    member.until("heard", |it| it.voice.heard).await;

    // One that does not open leaves the one before in use, and that is said.
    member.computer.set_microphones(&both);
    member.computer.break_device(Some("headset"));
    member.set(|it| it.microphone = Some(device("headset")));
    member
        .until("said", |it| it.not_picked == [End::Microphone])
        .await;
    assert!(member.voice.heard);
}

/// Somebody at the other end of a real connection, with a voice and ears of their own.
struct Other(Pretend);

impl Other {
    async fn join(member: &mut Member) -> Self {
        let computer = Pretend::default();
        computer.record();
        let audio = Audio::open(Devices::Pretend(computer.clone()), |_| {}).unwrap();
        audio.open_microphone();
        audio.set_muted(false);
        let factory = PeerConnectionFactory::default();
        let track = factory.create_audio_track("z-track", audio.microphone().clone());
        let stream = LocalStream {
            id: "z".into(),
            kind: MediaKind::Audio,
            tracks: vec![track.into()],
        };
        let (report, mut reports) = mpsc::unbounded_channel();
        let (none, history) = (Vec::new(), History::default());
        let say = move |said| drop(report.send(said));
        let commands =
            Connection::spawn(&factory, none, "z", "u", vec![stream], history, say).unwrap();
        member.server.show_voice(&[with_media("z", "one")]);
        let (server, wire) = (member.server.clone(), Wire::default());
        tokio::spawn(async move {
            let (mut read, mut playing) = (0, None);
            let mut every = tokio::time::interval(Duration::from_millis(10));
            loop {
                tokio::select! {
                    _ = every.tick() => {
                        for sent in server.heard("rtc:signal").into_iter().skip(read) {
                            read += 1;
                            let sent = sent["signal"].clone();
                            let sent: PeerSignal = serde_json::from_value(sent).unwrap();
                            if let Some(sent) = wire.carry(true, sent).await {
                                let _ = commands.send(Command::Signal(sent));
                            }
                        }
                    }
                    Some(said) = reports.recv() => match said {
                        Report::Send(said) => {
                            if let Some(said) = wire.carry(false, said).await {
                                let said = serde_json::to_value(said).unwrap();
                                server.send("rtc:signal", signal("z", "one", said));
                            }
                        }
                        Report::Track { track: MediaStreamTrack::Audio(track), .. } => {
                            drop(playing.replace(audio.play(track, true)));
                        }
                        _ => {}
                    }
                }
            }
        });
        let connected = Some(Some(Link::Connected));
        member
            .until("a connection", |it| it.links.last().copied() == connected)
            .await;
        Self(computer)
    }
}

/// How loud it is at `speakers` during the next second, after a moment for what is on its way.
/// The tone of a computer that pretends comes and goes twice in it.
async fn loudness(member: &mut Member, computer: &Pretend, speakers: &str) -> f32 {
    let all = || {
        computer
            .recorded()
            .played
            .remove(speakers)
            .unwrap_or_default()
    };
    member.wait(400).await;
    let from = all().len();
    member.wait(1000).await;
    let heard = all().split_off(from);
    let energy: f32 = heard.iter().map(|it| f32::from(*it).powi(2)).sum();
    (energy / heard.len().max(1) as f32).sqrt()
}

#[track_caller]
fn is_about(level: f32, wanted: f32) {
    let is_near = (wanted * 0.75..=wanted * 1.3).contains(&level);
    assert!(is_near, "{level} instead of {wanted}");
}

#[tokio::test]
async fn every_change_is_heard_in_the_same_call_over_the_same_connection() {
    let mut member = Member::in_a_call().await;
    let other = Other::join(&mut member).await.0;
    let own = member.computer.clone();
    own.set_microphones(&["microphone", "headset"]);
    own.set_speakers(&["speakers", "headset"]);
    own.record();
    let usual_in = loudness(&mut member, &own, "speakers").await;
    let usual_out = loudness(&mut member, &other, "speakers").await;
    assert!(
        usual_in > 1000.0 && usual_out > 1000.0,
        "{usual_in} {usual_out}"
    );
    let links = member.links.len();
    let signals = member.server.times_heard("rtc:signal");
    own.forget();

    // What the member hears, and what is heard of them, at once: they do not touch each other.
    member.set(|it| {
        it.set_member("z", 150);
        it.input = 50;
    });
    is_about(
        loudness(&mut member, &own, "speakers").await,
        usual_in * 1.5,
    );
    is_about(
        loudness(&mut member, &other, "speakers").await,
        usual_out * 0.5,
    );
    member.set(|it| {
        it.output = 40;
        it.input = 0;
    });
    is_about(
        loudness(&mut member, &own, "speakers").await,
        usual_in * 0.6,
    );
    assert!(loudness(&mut member, &other, "speakers").await < 5.0);
    member.set(|it| {
        it.set_member("z", 0);
        it.input = 100;
        it.microphone = Some(device("headset"));
        it.suppresses_noise = true;
    });
    assert!(loudness(&mut member, &own, "speakers").await < 5.0);
    assert!(loudness(&mut member, &other, "speakers").await > usual_out * 0.3);
    member.set(|it| {
        it.set_member("z", 100);
        it.output = 100;
        it.speakers = Some(device("headset"));
        it.suppresses_noise = false;
    });
    is_about(loudness(&mut member, &own, "headset").await, usual_in);
    is_about(loudness(&mut member, &other, "speakers").await, usual_out);

    assert_eq!(member.server.times_heard("voice:join"), 1);
    assert_eq!(member.server.times_heard("rtc:signal"), signals);
    assert_eq!(member.links.len(), links);
    assert_eq!(member.noted(Noted::Heard(false)), 0);
    assert_eq!(member.troubles, []);
}

#[tokio::test]
async fn during_a_test_the_member_hears_themselves_and_nobody_else_does() {
    let mut member = Member::in_a_call().await;
    let other = Other::join(&mut member).await.0;
    let own = member.computer.clone();
    own.record();
    let usual = loudness(&mut member, &other, "speakers").await;
    assert!(usual > 1000.0, "{usual}");
    // Without the other one, what is left is the member's own microphone.
    member.set(|it| it.set_member("z", 0));
    assert!(loudness(&mut member, &own, "speakers").await < 5.0);
    member.test_starts().await;
    assert!(loudness(&mut member, &own, "speakers").await > 1000.0);
    assert!(loudness(&mut member, &other, "speakers").await < 5.0);
    member.test_ends().await;
    assert!(loudness(&mut member, &own, "speakers").await < 5.0);
    is_about(loudness(&mut member, &other, "speakers").await, usual);
}

/// What the server was told of the member speaking, every time it was.
fn speaking(member: &Member) -> Vec<Value> {
    let told = member.server.heard("voice:setMediaState").into_iter();
    let told = told.map(|sent| sent["media"]["speaking"].clone());
    told.collect()
}

#[tokio::test]
async fn the_others_are_told_while_the_member_speaks_and_not_at_no_input() {
    let mut member = Member::in_a_call_with(|devices| {
        let mut setup = Setup::from(devices);
        setup.settings.input = 0;
        setup
    })
    .await;
    member.wait(700).await;
    assert_eq!(speaking(&member), [] as [Value; 0]);
    member.set(|it| it.input = 100);
    member.server_hears("voice:setMediaState", 1).await;
    // The pauses of the tone are shorter than what is waited for.
    member.wait(1200).await;
    assert_eq!(speaking(&member), [true]);
    member.set(|it| it.input = 0);
    member.server_hears("voice:setMediaState", 2).await;
    member.wait(700).await;
    assert_eq!(speaking(&member), [true, false]);
}

/// Somebody talks while they lock the computer. That they go on is no sign that they are back.
#[tokio::test]
async fn only_whoever_begins_to_speak_is_there_again() {
    let mut member = Member::in_a_call().await;
    member.server_hears("voice:setMediaState", 1).await;
    assert_eq!(speaking(&member), [true]);
    member.press(ClientCommand::Activity(Activity::Locked));
    member.server_hears("presence:setStatus", 1).await;
    member.wait(500).await;
    assert_eq!(member.server.heard("presence:setStatus"), ["idle"]);
    member.set(|it| it.input = 0);
    member.server_hears("voice:setMediaState", 2).await;
    member.set(|it| it.input = 100);
    member.server_hears("presence:setStatus", 2).await;
    member.wait(200).await;
    assert_eq!(
        member.server.heard("presence:setStatus"),
        ["idle", "online"]
    );
}

#[tokio::test]
async fn a_call_has_its_cues_and_deafen_silences_all_but_its_own() {
    let mut member = Member::in_a_call_with(with_cues).await;
    let show = |member: &Member, others: &[&str]| {
        let others: Vec<_> = others.iter().map(|name| in_voice(name)).collect();
        member.server.show_voice(&others);
    };
    show(&member, &["z"]);
    member.wait(100).await;
    assert_eq!(member.cues(), ["voiceJoin"]);
    show(&member, &["z", "y"]);
    member.wait(100).await;
    show(&member, &["z"]);
    member.wait(100).await;
    member.press(ClientCommand::Mute(true));
    member.until("muted", |it| !it.voice.heard).await;
    member.press(ClientCommand::Mute(false));
    member.until("heard", |it| it.voice.heard).await;
    let all = [
        "voiceJoin",
        "voicePeerJoin",
        "voicePeerLeave",
        "mute",
        "unmute",
    ];
    assert_eq!(member.cues(), all);

    member.computer.forget();
    member.press(ClientCommand::Deafen(true));
    member.until("deafened", |it| it.voice.deafened).await;
    member.server_hears("voice:setMediaState", 3).await;
    member.wait(700).await;
    show(&member, &["z", "y"]);
    member.wait(100).await;
    assert_eq!(member.cues(), ["deafen"]);
    member.press(ClientCommand::Deafen(false));
    member.until("undeafened", |it| !it.voice.deafened).await;
    assert_eq!(member.cues(), ["deafen", "undeafen"]);

    // An owner's deafen silences what the channel does as well.
    member.computer.forget();
    member.server.moderate(false, true);
    show(&member, &["z", "y"]);
    member.until("said", |it| it.voice.owner_deafened).await;
    show(&member, &["z", "y", "x"]);
    member.wait(100).await;
    assert_eq!(member.cues(), [] as [&str; 0]);
    member.server.moderate(false, false);
    show(&member, &["z", "y", "x"]);
    member.until("said", |it| !it.voice.owner_deafened).await;

    member.press(ClientCommand::Leave);
    member.until("out", |it| it.room.is_none()).await;
    member.wait(100).await;
    assert_eq!(member.cues(), ["voiceLeave"]);
    assert_eq!(member.noted(Noted::MicrophoneClosed), 1);
}

#[tokio::test]
async fn a_return_makes_no_sound_and_a_switched_off_cue_neither() {
    let mut member = Member::in_a_call_with(with_cues).await;
    member.server.show_voice(&[in_voice("z")]);
    member.wait(100).await;
    member.computer.forget();
    member.lose_the_connection(false).await;
    member.server.show_voice(&[in_voice("z")]);
    member.wait(200).await;
    member.lose_the_connection(true).await;
    member.server.show_voice(&[in_voice("z")]);
    member.wait(200).await;
    assert_eq!(member.cues(), [] as [&str; 0]);
    member.set(|it| it.cues.voice = false);
    member.press(ClientCommand::Mute(true));
    member.until("muted", |it| !it.voice.heard).await;
    member.wait(50).await;
    assert_eq!(member.cues(), [] as [&str; 0]);
}

/// Also for whoever is in no channel, and through the speakers they picked.
#[tokio::test]
async fn a_long_outage_is_heard_as_it_begins_and_ends() {
    let mut member = Member::start_with(|devices| {
        let mut setup = with_cues(devices);
        setup.settings.speakers = Some(device("headset"));
        setup
    })
    .await;
    member.computer.set_speakers(&["speakers", "headset"]);
    member.computer.record();
    for _ in 0..3 {
        let refusal = support::http(503, "", &Value::Null);
        let refusal = support::Instead::Say(refusal);
        let route = "GET /socket.io/?EIO=4&transport=websocket";
        member.server.instead(route, refusal);
    }
    member.server.close_sockets();
    member.until("lost", |it| it.is_lost).await;
    for _ in 0..1200 {
        if member.cues().len() == 2 {
            break;
        }
        member.wait(10).await;
    }
    assert_eq!(member.cues(), ["connectionLost", "connectionRestored"]);
    member.wait(300).await;
    let played = member.computer.recorded().played;
    let loudest = |name: &str| {
        let all = played.get(name).into_iter().flatten();
        all.map(|it| it.unsigned_abs()).max().unwrap_or_default()
    };
    assert!(loudest("headset") > 500, "{}", loudest("headset"));
    assert_eq!(loudest("speakers"), 0);
}

// The shortcuts.

/// A member with a keyboard, who talks as long as they hold V, or is silent as long as they
/// hold B.
fn with_keys(mode: MicrophoneMode) -> impl FnOnce(Devices) -> Setup {
    with_shortcuts(move |it| {
        it.set_mode(mode).unwrap();
        it.set_release_delay(0);
    })
}

fn with_shortcuts(change: impl FnOnce(&mut Shortcuts)) -> impl FnOnce(Devices) -> Setup {
    move |devices| {
        let mut setup = with_cues(devices);
        setup.keys = Keys::Pretend(shortcuts::Pretend::default());
        let all = &mut setup.settings.shortcuts;
        all.set(Action::PushToTalk, Binding::read("KeyV")).unwrap();
        all.set(Action::PushToMute, Binding::read("KeyB")).unwrap();
        change(all);
        setup
    }
}

const MUTE: &str = "ControlLeft+ShiftLeft+KeyM";
const DEAFEN: &str = "ControlLeft+ShiftLeft+KeyD";

impl Member {
    /// In a call, where nobody hears them yet, and nothing is noted.
    async fn with_push_to_talk() -> Self {
        let mut member = Self::start_with(with_keys(MicrophoneMode::PushToTalk)).await;
        member.press(ClientCommand::Join("lobby".into()));
        member.until("in", |it| it.room.is_some()).await;
        member.wait(200).await;
        assert!(!member.voice.heard && member.voice.on);
        assert_eq!(member.noted(Noted::Heard(true)), 0);
        member.computer.forget();
        member
    }

    async fn talks(&mut self) {
        self.keyboard.press("KeyV");
        self.until("heard", |it| it.voice.heard).await;
    }

    async fn is_silent(&mut self) {
        self.until("silent", |it| !it.voice.heard).await;
    }

    /// Nothing the member does with the key now lets anybody hear them.
    async fn cannot_talk(&mut self) {
        self.computer.forget();
        self.wait(150).await;
        self.keyboard.release("KeyV");
        self.wait(50).await;
        self.keyboard.press("KeyV");
        self.wait(150).await;
        assert!(!self.voice.heard);
        assert_eq!(self.noted(Noted::Heard(true)), 0);
        self.keyboard.release("KeyV");
    }

    /// Holding on to the key is not enough, and a new press is.
    async fn needs_a_new_press(&mut self) {
        self.wait(300).await;
        self.keyboard.press("KeyV");
        self.wait(100).await;
        assert!(!self.voice.heard);
        assert_eq!(self.noted(Noted::Heard(true)), 0);
        self.keyboard.release("KeyV");
        self.wait(50).await;
        self.talks().await;
        assert_eq!(self.noted(Noted::Heard(true)), 1);
    }

    /// Presses it and lets it go.
    async fn strikes(&mut self, names: &str) {
        self.keyboard.press(names);
        self.wait(100).await;
        self.keyboard.release(names);
        self.wait(100).await;
    }
}

#[tokio::test]
async fn push_to_talk_is_heard_exactly_while_it_is_held() {
    let mut member = Member::with_push_to_talk().await;
    assert_eq!(member.told(), (false.into(), false.into()));
    for _ in 0..2 {
        member.talks().await;
        member.wait(1_300).await;
        assert!(member.voice.heard, "it goes on for as long as it is held");
        assert_eq!(member.told().0, true);
        member.keyboard.release("KeyV");
        member.is_silent().await;
        member.wait(100).await;
        // The server's answer to that is no wish of the member.
        assert!(member.voice.on);
        assert_eq!(member.told().0, false);
    }
    let once = [Noted::Heard(true), Noted::Heard(false)];
    // Nor is there a cue every time.
    assert_eq!(member.computer.noted(), [once, once].concat());
}

#[tokio::test]
async fn push_to_talk_goes_on_for_the_delay_and_not_after_a_lock() {
    let mut member = Member::with_push_to_talk().await;
    member.set(|it| it.shortcuts.set_release_delay(600));
    member.talks().await;
    member.keyboard.release("KeyV");
    member.wait(350).await;
    assert!(member.voice.heard);
    member.is_silent().await;

    // The delay is the member's own, and an owner does not wait for it.
    member.set(|it| it.shortcuts.set_release_delay(2_000));
    member.wait(50).await;
    member.talks().await;
    member.keyboard.release("KeyV");
    member.owner(true, false).await;
    assert!(!member.voice.heard);
    member.computer.forget();
    member.owner(false, false).await;
    member.wait(200).await;
    assert!(!member.voice.heard);
    assert_eq!(member.noted(Noted::Heard(true)), 0);

    // Nor does it count for a key whose release nobody saw.
    member.talks().await;
    member.wait(100).await;
    member.keyboard.slip("KeyV");
    member.wait(300).await;
    assert!(!member.voice.heard);
}

/// They never join a call, never open a microphone, and are not even listened for.
#[tokio::test]
async fn shortcuts_do_nothing_outside_a_call() {
    let mut member = Member::start_with(with_keys(MicrophoneMode::PushToTalk)).await;
    assert!(!member.keyboard.is_heard());
    for names in ["KeyV", MUTE, DEAFEN] {
        member.strikes(names).await;
    }
    assert_eq!(member.computer.noted(), []);
    assert_eq!(member.server.times_heard("voice:join"), 0);

    // What is held on the way in needs a new press there.
    member.keyboard.press("KeyV");
    member.press(ClientCommand::Join("lobby".into()));
    member.until("in", |it| it.room.is_some()).await;
    assert_eq!(member.server.heard("voice:join")[0]["media"]["mic"], false);
    assert!(member.keyboard.is_heard());
    member.needs_a_new_press().await;

    member.press(ClientCommand::Leave);
    member.until("out", |it| it.room.is_none()).await;
    member.wait(100).await;
    assert!(!member.keyboard.is_heard());
    member.computer.forget();
    for names in ["KeyV", MUTE, DEAFEN] {
        member.strikes(names).await;
    }
    assert_eq!(member.computer.noted(), []);
    assert_eq!(member.server.times_heard("voice:join"), 1);
}

#[tokio::test]
async fn the_shortcuts_for_mute_and_deafen_do_what_the_buttons_do() {
    let mut member = Member::in_a_call_with(with_keys(MicrophoneMode::Open)).await;
    member.wait(100).await;
    member.computer.forget();
    member.strikes(MUTE).await;
    assert!(!member.voice.on && !member.voice.heard);
    assert_eq!(member.told(), (false.into(), false.into()));
    member.strikes(MUTE).await;
    assert!(member.voice.heard);
    member.strikes(DEAFEN).await;
    assert!(member.voice.deafened && !member.voice.heard);
    // A deafened member is not unmuted, and neither does it change what they come back to.
    member.strikes(MUTE).await;
    assert!(member.voice.deafened && !member.voice.heard);
    member.strikes(DEAFEN).await;
    member.until("heard", |it| it.voice.heard).await;
    let noted = [
        Noted::Heard(false),
        Noted::Heard(true),
        Noted::Heard(false),
        Noted::Heard(true),
    ];
    let mut all = member.computer.noted();
    all.retain(|it| !matches!(it, Noted::Cue(_)));
    assert_eq!(all, noted);
    assert_eq!(member.cues(), ["mute", "unmute", "deafen", "undeafen"]);
    // The modes that are not chosen have no keys.
    member.computer.forget();
    for names in ["KeyV", "KeyB"] {
        member.strikes(names).await;
    }
    assert_eq!(member.computer.noted(), []);
}

#[tokio::test]
async fn a_shortcut_never_opens_a_microphone() {
    let mut member = Member::start_with(with_keys(MicrophoneMode::Open)).await;
    member.computer.refuse(Some(Unheard::Refused));
    member.press(ClientCommand::Join("lobby".into()));
    member.until("in", |it| it.room.is_some()).await;
    member.until("why", |it| !it.troubles.is_empty()).await;
    member.computer.refuse(None);
    for names in [MUTE, DEAFEN, DEAFEN, MUTE, "KeyV"] {
        member.strikes(names).await;
    }
    member.set(|it| it.shortcuts.set_mode(MicrophoneMode::PushToTalk).unwrap());
    member.wait(100).await;
    member.strikes("KeyV").await;
    assert_eq!((member.opened(), member.noted(Noted::Heard(true))), (0, 0));

    // One that was lost comes back by itself, and not by a key.
    let mut member = Member::with_push_to_talk().await;
    member.talks().await;
    member.computer.set_microphones(&[]);
    member.is_silent().await;
    member.cannot_talk().await;
    member.strikes(MUTE).await;
    assert_eq!(member.opened(), 0);
}

#[tokio::test]
async fn an_owners_locks_block_the_shortcuts_as_they_block_the_buttons() {
    let mut member = Member::with_push_to_talk().await;
    member.talks().await;
    member.owner(true, false).await;
    assert!(!member.voice.heard);
    member.cannot_talk().await;
    member.strikes(MUTE).await;
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    // Whoever holds it while the lock goes is not heard by surprise.
    member.keyboard.press("KeyV");
    member.owner(false, false).await;
    member.needs_a_new_press().await;
    member.keyboard.release("KeyV");
    member.is_silent().await;

    // Deafened by an owner: nothing the shortcut does undoes that, or is remembered.
    member.owner(false, true).await;
    member.strikes(DEAFEN).await;
    assert!(member.voice.owner_deafened && !member.voice.deafened);
    member.owner(false, false).await;
    member.wait(100).await;
    assert!(!member.voice.deafened);

    // The same with an open microphone.
    let mut member = Member::in_a_call_with(with_keys(MicrophoneMode::Open)).await;
    member.owner(true, false).await;
    member.computer.forget();
    member.strikes(MUTE).await;
    member.strikes(MUTE).await;
    assert_eq!(member.computer.noted(), []);
    member.owner(false, false).await;
    member.until("heard", |it| it.voice.heard).await;
}

#[tokio::test]
async fn deafen_and_mute_end_what_is_held() {
    for command in [ClientCommand::Deafen as fn(bool) -> _, ClientCommand::Mute] {
        let mut member = Member::with_push_to_talk().await;
        member.talks().await;
        member.press(command(true));
        member.is_silent().await;
        member.cannot_talk().await;
        member.keyboard.press("KeyV");
        member.wait(50).await;
        member.press(command(false));
        member.until("on", |it| it.voice.on).await;
        member.needs_a_new_press().await;
    }
}

#[tokio::test]
async fn a_test_of_the_microphone_blocks_every_shortcut() {
    let mut member = Member::with_push_to_talk().await;
    member.talks().await;
    member.test_starts().await;
    assert!(!member.voice.heard);
    member.cannot_talk().await;
    member.strikes(MUTE).await;
    member.strikes(DEAFEN).await;
    assert_eq!(member.test, MicrophoneTest::Listening);
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    member.keyboard.press("KeyV");
    member.test_ends().await;
    assert!(member.voice.on && !member.voice.deafened);
    member.needs_a_new_press().await;

    // Nor while the end of the test waits for the server.
    member.test_starts().await;
    member.computer.forget();
    member.server.hold_answers("voice:setMediaState");
    member.test_ends().await;
    member.strikes(DEAFEN).await;
    member.strikes(MUTE).await;
    member.server.let_answers_go("voice:setMediaState", false);
    member.until("on", |it| it.voice.on).await;
    assert!(!member.voice.deafened);
    member.needs_a_new_press().await;

    // Outside a call it is no call either.
    let mut member = Member::start_with(with_keys(MicrophoneMode::PushToTalk)).await;
    member.test_starts().await;
    assert!(!member.keyboard.is_heard());
    member.cannot_talk().await;
}

/// A window of an administrator, the lock screen and sleep all take the release with them.
#[tokio::test]
async fn push_to_talk_ends_when_nobody_can_see_the_key_go_up() {
    let mut member = Member::with_push_to_talk().await;
    // Another program comes to the front, and the key goes up there as anywhere.
    member.talks().await;
    member.keyboard.set_in_front(false);
    member.wait(200).await;
    assert!(member.voice.heard);
    member.keyboard.release("KeyV");
    member.is_silent().await;
    member.talks().await;
    member.wait(120).await;
    member.keyboard.slip("KeyV");
    member.is_silent().await;

    member.talks().await;
    member.keyboard.set_blind(true);
    member.is_silent().await;
    // The member still holds it as they unlock the computer.
    member.computer.forget();
    member.keyboard.set_blind(false);
    member.needs_a_new_press().await;

    // After a sleep nothing was said for long, and neither is it if the hook hangs.
    member.keyboard.stop();
    member.is_silent().await;
    member.cannot_talk().await;
}

#[tokio::test]
async fn push_to_talk_ends_with_the_connection() {
    for on_purpose in [false, true] {
        let mut member = Member::with_push_to_talk().await;
        member.talks().await;
        member.server.hold_answers("voice:join");
        member.lose_the_connection(on_purpose).await;
        assert!(!member.voice.heard);
        member.cannot_talk().await;
        // Nor do the others do anything while an owner cannot be asked.
        member.strikes(MUTE).await;
        member.strikes(DEAFEN).await;
        assert!(member.voice.on && !member.voice.deafened);
        member.keyboard.press("KeyV");
        member.computer.forget();
        member.server.let_answers_go("voice:join", false);
        member.wait(200).await;
        member.needs_a_new_press().await;
        let joins = member.server.heard("voice:join");
        assert!(joins.iter().all(|join| join["media"]["mic"] == false));
    }
}

#[tokio::test]
async fn push_to_talk_does_not_follow_into_another_channel() {
    let in_room = |room: &'static str| move |it: &Member| it.room.as_deref() == Some(room);
    let mut member = Member::with_push_to_talk().await;
    member.talks().await;
    let stage = json!({ "roomId": "stage" });
    member.server.send("voice:moveTo", stage);
    member.until("moved", in_room("stage")).await;
    member.computer.forget();
    member.needs_a_new_press().await;
    member.press(ClientCommand::Join("lobby".into()));
    member.until("there", in_room("lobby")).await;
    member.computer.forget();
    member.needs_a_new_press().await;
    let joins = member.server.heard("voice:join");
    assert!(joins.iter().all(|join| join["media"]["mic"] == false));

    // Nobody is heard in the AFK room.
    let away = json!({ "roomId": "away" });
    member.server.send("voice:moveTo", away);
    member.until("moved", in_room("away")).await;
    assert!(member.voice.locked && !member.voice.heard);
    member.wait(100).await;
    member.cannot_talk().await;
    member.strikes(MUTE).await;
    assert_eq!((member.opened(), member.noted(Noted::Heard(true))), (0, 0));

    // A channel that was closed is no call at all.
    member.press(ClientCommand::Join("lobby".into()));
    member.until("there", in_room("lobby")).await;
    member.wait(100).await;
    member.talks().await;
    let left = json!({ "roomId": "lobby", "reason": "room_deleted" });
    member.server.send("voice:forceLeave", left);
    member.until("out", |it| it.room.is_none()).await;
    member.wait(100).await;
    assert!(!member.keyboard.is_heard());
    member.computer.forget();
    member.strikes("KeyV").await;
    assert_eq!(member.computer.noted(), []);
}

#[tokio::test]
async fn push_to_mute_silences_while_it_is_held() {
    let mut member = Member::in_a_call_with(with_keys(MicrophoneMode::PushToMute)).await;
    member.wait(100).await;
    member.computer.forget();
    member.keyboard.press("KeyB");
    member.is_silent().await;
    assert!(member.voice.on);
    member.wait(100).await;
    assert_eq!(member.told().0, false);
    // An outage, a test and the lock screen change nothing about that.
    member.lose_the_connection(false).await;
    member.test_starts().await;
    member.test_ends().await;
    member.keyboard.set_blind(true);
    member.wait(200).await;
    member.keyboard.set_blind(false);
    member.wait(200).await;
    assert!(!member.voice.heard);
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    member.keyboard.release("KeyB");
    member.until("heard", |it| it.voice.heard).await;
    member.wait(100).await;
    assert_eq!(member.told().0, true);

    // Let go during an outage, an owner's word comes first.
    member.keyboard.press("KeyB");
    member.is_silent().await;
    member.computer.forget();
    member.server.moderate(true, false);
    member.server.hold_answers("voice:join");
    member.lose_the_connection(false).await;
    member.keyboard.release("KeyB");
    member.wait(200).await;
    assert!(!member.voice.heard);
    member.server.let_answers_go("voice:join", false);
    member.until("said", |it| it.voice.owner_muted).await;
    member.wait(200).await;
    assert_eq!(member.noted(Noted::Heard(true)), 0);
}

/// If nobody watches the key, holding it would silence nobody.
#[tokio::test]
async fn push_to_mute_is_silent_once_nobody_watches_the_key() {
    let mut member = Member::in_a_call_with(with_keys(MicrophoneMode::PushToMute)).await;
    member.wait(1_500).await;
    assert!(member.voice.heard, "it goes on while somebody does");
    // Also while the member chooses a shortcut.
    member.press(ClientCommand::RecordShortcut(Some(1)));
    member.wait(1_500).await;
    assert!(member.voice.heard);
    member.press(ClientCommand::RecordShortcut(None));
    member.wait(100).await;
    member.keyboard.stop();
    member.is_silent().await;
    member.computer.forget();
    member.strikes("KeyB").await;
    member.wait(1_500).await;
    assert!(!member.voice.heard && member.voice.on);
    assert_eq!(member.noted(Noted::Heard(true)), 0);
}

#[tokio::test]
async fn no_key_is_watched_when_no_shortcut_is_chosen() {
    let mut member = Member::in_a_call_with(with_keys(MicrophoneMode::Open)).await;
    member.wait(50).await;
    assert!(member.keyboard.is_heard());
    for action in [Action::Mute, Action::Deafen] {
        member.set(|it| it.shortcuts.set(action, None).unwrap());
    }
    member.wait(50).await;
    assert!(!member.keyboard.is_heard() && member.voice.heard);
}

#[tokio::test]
async fn whoever_joins_with_push_to_mute_held_is_not_heard() {
    let mut member = Member::start_with(with_keys(MicrophoneMode::PushToMute)).await;
    member.keyboard.press("KeyB");
    member.press(ClientCommand::Join("lobby".into()));
    member.until("in", |it| it.room.is_some()).await;
    member.wait(300).await;
    assert!(!member.voice.heard && member.voice.on);
    assert_eq!(member.noted(Noted::Heard(true)), 0);
    member.keyboard.release("KeyB");
    member.until("heard", |it| it.voice.heard).await;
}

/// An open microphone goes on. Whoever chose a key for it is not heard without one.
#[tokio::test]
async fn a_computer_that_gives_no_keys_lets_nobody_be_heard_by_mistake() {
    for mode in MicrophoneMode::ALL {
        let mut member = Member::start_with(with_keys(mode)).await;
        member.keyboard.refuse(true);
        member.press(ClientCommand::Join("lobby".into()));
        let said = |it: &Member| it.troubles == [CallTrouble::Shortcuts];
        member.until("said", said).await;
        member.wait(200).await;
        let is_open = mode == MicrophoneMode::Open;
        assert_eq!(member.voice.heard, is_open);
        assert_eq!(member.noted(Noted::Heard(true)), usize::from(is_open));
        // It is a way out, and needs no key.
        member.set(|it| it.shortcuts.set_mode(MicrophoneMode::Open).unwrap());
        member.until("heard", |it| it.voice.heard).await;
    }
    // Another channel is another try.
    let mut member = Member::start_with(with_keys(MicrophoneMode::PushToTalk)).await;
    member.keyboard.refuse(true);
    member.press(ClientCommand::Join("lobby".into()));
    let said = |it: &Member| it.troubles == [CallTrouble::Shortcuts];
    member.until("said", said).await;
    member.keyboard.refuse(false);
    member.press(ClientCommand::Join("stage".into()));
    let there = |it: &Member| it.room.as_deref() == Some("stage") && it.troubles.is_empty();
    member.until("there", there).await;
    member.wait(100).await;
    member.talks().await;
    // Where nobody can listen that is news only to whoever needs it.
    let mut member = Member::in_a_call_with(with_cues).await;
    member.wait(100).await;
    assert_eq!(member.troubles, []);
}

#[tokio::test]
async fn a_change_of_the_mode_or_the_shortcut_counts_at_once() {
    let mut member = Member::in_a_call_with(with_keys(MicrophoneMode::Open)).await;
    member.keyboard.press("KeyV");
    member.set(|it| it.shortcuts.set_mode(MicrophoneMode::PushToTalk).unwrap());
    member.is_silent().await;
    member.computer.forget();
    member.needs_a_new_press().await;
    // Another key takes over, and the one that is held is only a key.
    let other = Binding::read("Mouse4");
    member.set(|it| it.shortcuts.set(Action::PushToTalk, other).unwrap());
    member.is_silent().await;
    member.computer.forget();
    member.cannot_talk().await;
    member.keyboard.press("Mouse4");
    member.until("heard", |it| it.voice.heard).await;
    // Something else about the sound leaves it alone.
    member.computer.forget();
    member.set(|it| it.cues.voice = false);
    member.wait(200).await;
    assert!(member.voice.heard);
    assert_eq!(member.computer.noted(), []);
    member.set(|it| it.shortcuts.set_mode(MicrophoneMode::PushToMute).unwrap());
    member.keyboard.press("KeyB");
    member.is_silent().await;
}

#[tokio::test]
async fn while_a_shortcut_is_recorded_none_does_anything() {
    let mut member = Member::with_push_to_talk().await;
    member.talks().await;
    member.press(ClientCommand::RecordShortcut(Some(1)));
    member.is_silent().await;
    member.keyboard.release("KeyV");
    member.wait(50).await;
    member.computer.forget();
    for names in ["KeyV", "ControlLeft+ShiftLeft+KeyM"] {
        member.strikes(names).await;
    }
    let all = [
        "KeyV…",
        "KeyV",
        "ControlLeft…",
        "ControlLeft+ShiftLeft…",
        "ControlLeft+ShiftLeft+KeyM…",
        "ControlLeft+ShiftLeft+KeyM",
    ];
    assert_eq!(member.recorded, all);
    assert!(member.voice.on);
    assert_eq!(member.computer.noted(), []);

    // Escape ends it, and only then the shortcuts are back.
    member.strikes("Escape").await;
    assert_eq!(member.recorded.pop().unwrap(), "over, failed: false");
    member.strikes("KeyA").await;
    assert_eq!(member.recorded, all);
    member.talks().await;
}

#[tokio::test]
async fn a_recording_needs_no_call_and_ends_with_the_window() {
    let mut member = Member::start_with(with_keys(MicrophoneMode::Open)).await;
    member.press(ClientCommand::RecordShortcut(Some(1)));
    member.wait(50).await;
    member.keyboard.press("Mouse4");
    let first = |it: &Member| it.recorded == ["Mouse4…"];
    member.until("recorded", first).await;
    member.keyboard.set_in_front(false);
    let over = |it: &Member| it.recorded.len() == 2;
    member.until("over", over).await;
    assert_eq!(member.recorded[1], "over, failed: false");
    member.wait(50).await;
    assert!(!member.keyboard.is_heard());
    // Ended by the window itself, nothing more is said.
    member.keyboard.set_in_front(true);
    member.press(ClientCommand::RecordShortcut(Some(1)));
    member.wait(50).await;
    assert!(member.keyboard.is_heard());
    member.press(ClientCommand::RecordShortcut(None));
    member.wait(50).await;
    assert!(!member.keyboard.is_heard());
    member.strikes("KeyA").await;
    assert_eq!(member.recorded.len(), 2);
    // One that begins before the last has ended is another one.
    member.press(ClientCommand::RecordShortcut(Some(2)));
    member.press(ClientCommand::RecordShortcut(Some(3)));
    member.wait(50).await;
    member.strikes("Escape").await;
    assert_eq!(member.recorded.pop().unwrap(), "over, failed: false");
    assert_eq!(member.recording, Some(3));
    member.keyboard.refuse(true);
    member.press(ClientCommand::RecordShortcut(Some(4)));
    member.until("said", |it| it.recorded.len() == 3).await;
    assert_eq!(member.recorded[2], "over, failed: true");
    assert_eq!(member.opened(), 0);
}
