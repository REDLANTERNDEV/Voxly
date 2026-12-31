//! Where a session must never turn up: on disk as it is, in the log, in a `Debug`
//! output, or at any other address.

mod support;

use std::{io::Write, sync::Arc, time::Duration};

use log::LevelFilter;
use parking_lot::Mutex;
use serde_json::json;
use support::{Folder, Instead, Server, channels, http, in_voice, is_lost, person, role, room};
use tokio::sync::{mpsc, oneshot};
use voxly_client::{
    Client, ClientCommand, ClientEvent, Profiled, RealtimeEvent,
    keep::Keep,
    known::Channels,
    roster::{Members, Person, Roster},
    session::{Claim, Opened, Session, Standing, Unasked},
    shortcuts::MicrophoneMode,
    sound::{Setup, SoundSettings},
    start_log,
};
use voxly_contract::{
    chat::{ChatMessage, ChatMessageReply},
    events::ServerEvent,
    mention::MessageMention,
    people::{MemberProfile, PresenceUser, PublicUser, RoleSummary},
    requests::{GetServers, RoomsResponse, ServerDirectoryResponse, ServerRolesResponse},
    rooms::{CategorySummary, JoinedServer, RoomSummary},
    voice::{OwnVoiceState, VoiceMemberState, VoiceSnapshot},
};
use voxly_media::devices::Devices;
use voxly_platform::shortcuts::{Action, Binding, Draft, Heard, Keys, Listening, Pretend, Wanted};

/// Fails to compile once the type implements `Debug`.
macro_rules! says_nothing {
    ($($secret:ty),+) => {$(const _: fn() = || {
        trait Either<Which> { fn here() {} }
        impl<T: ?Sized> Either<()> for T {}
        #[allow(dead_code)]
        struct Printable;
        impl<T: ?Sized + std::fmt::Debug> Either<Printable> for T {}
        let _ = <$secret as Either<_>>::here;
    };)+};
}

says_nothing!(Session, Claim, Opened, Standing, Unasked, Keep);
// The member may lose sight of a channel, and the log stays.
says_nothing!(
    RoomSummary,
    CategorySummary,
    JoinedServer,
    Channels,
    RoomsResponse
);
// And of whoever is in a Server.
says_nothing!(
    Roster,
    Members,
    Person,
    RoleSummary,
    MemberProfile,
    Profiled,
    ServerDirectoryResponse,
    ServerRolesResponse,
    PublicUser,
    PresenceUser,
    VoiceMemberState,
    VoiceSnapshot,
    OwnVoiceState,
    ChatMessage,
    ChatMessageReply,
    MessageMention,
    ServerEvent,
    RealtimeEvent,
    SoundSettings
);

// Nor which keys the member presses, or chose.
says_nothing!(
    Binding,
    Draft,
    Heard,
    Wanted,
    Keys,
    Listening,
    ClientEvent,
    ClientCommand
);

#[test]
fn the_settings_show_no_key() {
    let mut setup = Setup::from(Devices::Synthetic);
    let shortcuts = &mut setup.settings.shortcuts;
    let chosen = Binding::read("ControlRight+F13");
    shortcuts.set(Action::PushToTalk, chosen).unwrap();
    let shown = format!("{shortcuts:?} {shortcuts:#?}");
    for part in ["F13", "Control", "KeyM", "KeyD", "Binding"] {
        assert!(!shown.contains(part), "{part} is in {shown}");
    }
}

#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl Write for Written {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

async fn until(
    events: &mut mpsc::UnboundedReceiver<ClientEvent>,
    wanted: impl Fn(&ClientEvent) -> bool,
) {
    let found = async { while !wanted(&events.recv().await.expect("the client ended")) {} };
    let found = tokio::time::timeout(Duration::from_secs(10), found).await;
    found.expect("the client said nothing of the kind");
}

const LAUNCH: &str = "12345678-1234-1234-1234-123456789abc";
const TYPED: [&str; 4] = ["Backquote", "F13", "Numpad7", "Slash"];

/// The member records a shortcut, joins, uses it and types something else.
async fn type_everywhere(
    keyboard: &Pretend,
    commands: &mpsc::UnboundedSender<ClientCommand>,
    events: &mut mpsc::UnboundedReceiver<ClientEvent>,
    setup: Setup,
) {
    let press = |command| assert!(commands.send(command).is_ok());
    press(ClientCommand::RecordShortcut(Some(1)));
    while !keyboard.is_heard() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    keyboard.press("F13");
    let chosen =
        |event: &ClientEvent| matches!(event, ClientEvent::Recorded { draft: Some(_), .. });
    until(events, chosen).await;
    keyboard.release("F13");
    keyboard.press("Escape");
    let over = |event: &ClientEvent| matches!(event, ClientEvent::NotRecording { .. });
    until(events, over).await;
    let mut settings = setup.settings;
    let shortcuts = &mut settings.shortcuts;
    let chosen = Binding::read("F13");
    shortcuts.set(Action::PushToTalk, chosen).unwrap();
    shortcuts.set_mode(MicrophoneMode::PushToTalk).unwrap();
    press(ClientCommand::Sound(settings));
    press(ClientCommand::Join("vault".into()));
    until(events, |event| matches!(event, ClientEvent::Joined { .. })).await;
    for key in TYPED {
        keyboard.press(key);
        tokio::time::sleep(Duration::from_millis(60)).await;
        keyboard.release(key);
    }
    press(ClientCommand::Leave);
    until(events, |event| matches!(event, ClientEvent::Left(_))).await;
}

/// The whole life of a session with the log at its loudest.
#[tokio::test]
async fn neither_the_log_nor_the_disk_shows_a_secret() {
    let written = Written::default();
    let mut log = env_logger::Builder::new();
    log.filter_level(LevelFilter::Trace);
    // However it is asked for.
    log.parse_filters("trace,tungstenite::handshake=trace,hyper_util::client=trace");
    log.target(env_logger::Target::Pipe(Box::new(written.clone())));
    start_log(log);
    log::trace!("the log is at its loudest");

    let (server, folder) = (Server::start().await, Folder::new());
    let hall = json!({ "id": "hall", "serverId": "a", "name": "The hall", "position": 1 });
    let secret = [
        room("a", "vault", "voice", 0),
        room("a", "diary", "text", 1),
    ];
    server.set_channels("a", "Hideout", channels(&secret, &[hall]));
    server.set_voice("vault", &[in_voice("mallory")], Some(1000));
    server.set_people("a", &[person("nemesis")], &[person("nemesis")]);
    server.set_roles("a", &[role("a", "cabal", 1)]);
    let session = server.sign_in(folder.keep()).await;
    let user = session.me().await.unwrap();
    let keyboard = Pretend::default();
    let mut setup = Setup::from(Devices::Synthetic);
    setup.keys = Keys::Pretend(keyboard.clone());
    let (commands, mut events) = Client::start(session.clone(), user, setup.clone());
    until(&mut events, |event| matches!(event, ClientEvent::Listed)).await;
    type_everywhere(&keyboard, &commands, &mut events, setup).await;
    // Whether a link is an Invite, once without an answer.
    let route = format!("GET /api/invite-launches/{LAUNCH}");
    server.instead(&route, Instead::Lose);
    server.expect_an_invite(LAUNCH);
    for _ in 0..2 {
        let _ = commands.send(ClientCommand::AskAboutLink(LAUNCH.into()));
    }
    until(&mut events, |event| {
        matches!(event, ClientEvent::LinkIsInvite)
    })
    .await;
    assert_eq!(server.times_asked(&route), 2);
    let unreadable = "HTTP/1.1 200 OK\r\n\r\n{\"profile\":\"nemesis\"}";
    server.instead(
        "GET /api/servers/a/members/nemesis/profile",
        Instead::Say(unreadable.into()),
    );
    let (tell, told) = oneshot::channel();
    let _ = commands.send(ClientCommand::AskProfile {
        server: "a".into(),
        user: "nemesis".into(),
        answer: tell,
    });
    assert!(matches!(told.await.unwrap(), Profiled::Failed));
    // The channels are hidden from the member, one of them by being deleted.
    server.set_channels("a", "Hideout", channels(&[], &[]));
    let deleted = json!({ "serverId": "a", "deletedRoomId": "vault" });
    server.send("server:roomsChanged", deleted);
    let is_empty = |event: &ClientEvent| matches!(event, ClientEvent::Channels { channels, .. } if channels.categories.is_empty());
    until(&mut events, is_empty).await;
    server.send("voice:snapshot", json!({ "roomId": "vault", "members": 3 }));
    server.send(
        "server:accessRevoked",
        json!({ "serverId": "a", "reason": "kicked" }),
    );
    server.pass(15.0);
    session.me().await.unwrap();
    let kept = std::fs::read(&folder.files()[0]).unwrap();

    // As GPUI does when no browser opens.
    log::error!(target: "gpui", "Opening url: {}/desktop/sign-in\n\nCaused by: no browser", server.address);

    // What cannot be saved, refused, lost or read is what gets logged.
    let in_the_way = voxly_platform::files::half(&folder.files()[0]);
    std::fs::create_dir(&in_the_way).unwrap();
    server.pass(15.0);
    session.me().await.unwrap();
    std::fs::remove_dir(&in_the_way).unwrap();
    for route in ["GET /api/me", "GET /api/servers"] {
        server.instead(route, Instead::Lose);
        server.instead(
            route,
            Instead::Say("HTTP/1.1 200 OK\r\n\r\n{\"user\":3".into()),
        );
    }
    let _ = session.ask::<GetServers>(&()).await;
    let _ = session.ask::<GetServers>(&()).await;
    let _ = session.me().await;
    let _ = session.me().await;
    server.close_sockets();
    until(&mut events, |event| matches!(event, ClientEvent::Listed)).await;
    server.revoke();
    server.close_sockets();
    until(&mut events, |event| {
        matches!(event, ClientEvent::SignedOut(_))
    })
    .await;

    let mut secrets = server.tokens();
    assert!(secrets.len() >= 3);
    let more = [LAUNCH, "ABCD-EFGH", "claim-token", "voxly_session", "Deniz"];
    let names = [
        "vault", "VAULT", "diary", "DIARY", "hall", "Hideout", "mallory", "MALLORY", "nemesis",
        "NEMESIS", "cabal", "CABAL",
    ];
    secrets.extend(names.map(String::from));
    secrets.extend(more.map(String::from));
    secrets.extend(TYPED.map(String::from));
    secrets.push(server.address.replace("http://", ""));
    let written = written.0.lock().clone();
    let log = String::from_utf8_lossy(&written);
    assert!(log.contains("at its loudest"));
    assert!(log.contains("the old one stays"), "{log}");
    // The rest of such a line is still there.
    assert!(log.contains("Opening url: <address>") && log.contains("Caused by: no browser"));
    let kept = String::from_utf8_lossy(&kept);
    for secret in &secrets {
        assert!(!log.contains(secret), "{secret} is in the log");
        assert!(!kept.contains(secret), "{secret} can be read on disk");
    }
}

#[tokio::test]
async fn a_server_that_points_elsewhere_is_not_followed() {
    let (server, elsewhere) = (Server::start().await, Server::start().await);
    let session = server.sign_in(Keep::nowhere()).await;
    let user = session.me().await.unwrap();
    let to = |path: &str| {
        let headers = format!("Location: {}{path}\r\n", elsewhere.address);
        Instead::Say(http(307, &headers, &json!({})))
    };
    let requests = ["/api/me", "/api/config", "/api/servers", "/api/health"];
    for path in requests {
        server.instead(&format!("GET {path}"), to(path));
    }
    server.instead("POST /api/logout", to("/api/logout"));
    assert!(session.me().await.is_err());
    assert!(session.claim("ABCD-EFGH").await.is_err());
    assert!(session.ask::<GetServers>(&()).await.is_err());
    assert!(session.sign_out().await.is_err());
    assert!(Session::open(server.at(), Keep::nowhere()).await.is_err());

    // The socket too.
    let socket = "GET /socket.io/?EIO=4&transport=websocket";
    server.instead(socket, to("/socket.io/"));
    let (_commands, mut events) = Client::start(session, user, Devices::Synthetic);
    until(&mut events, is_lost).await;
    assert_eq!(server.times_asked(socket), 1);
    assert!(elsewhere.heads().is_empty());
    // And every request that was made named its own origin.
    for head in server.heads() {
        let head = head.to_lowercase();
        assert!(
            head.contains(&format!("origin: {}", server.address)) || head.contains("\"origin\"")
        );
    }
}
