//! What a member sees of their Servers and channels while the server changes them.

mod support;

use std::{path::Path, time::Duration};

use serde_json::json;
use support::{Folder, Instead, Server, channels, http, in_voice, room, with};
use tokio::sync::{mpsc, oneshot};
use voxly_client::{
    Client, ClientCommand, ClientEvent,
    health::{Connection, Socket},
    places::Places,
    session::Session,
    workspace::{Activity, Workspace},
};
use voxly_media::audio::Devices;

struct Member {
    workspace: Workspace,
    commands: mpsc::UnboundedSender<ClientCommand>,
    events: mpsc::UnboundedReceiver<ClientEvent>,
    problems: Vec<String>,
}

impl Member {
    async fn start(server: &Server, folder: &Folder) -> Self {
        let session = server.sign_in(folder.keep()).await;
        let mut member = Self::with(&session, places(server, &folder.file("places.json"))).await;
        member.listed().await;
        member
    }

    async fn with(session: &Session, places: Places) -> Self {
        let user = session.me().await.unwrap();
        let (commands, events) = Client::start(session.clone(), user, Devices::Synthetic);
        Self {
            workspace: Workspace::new(places),
            commands,
            events,
            problems: Vec::new(),
        }
    }

    async fn next(&mut self) -> ClientEvent {
        let event = tokio::time::timeout(Duration::from_secs(10), self.events.recv());
        let event = event.await.expect("nothing happened").expect("it ended");
        if let ClientEvent::Problem(text) = &event {
            self.problems.push(text.clone());
        }
        self.workspace.hear(&event);
        event
    }

    /// Until everything has arrived that is asked for after a connect.
    async fn listed(&mut self) {
        while !matches!(self.next().await, ClientEvent::Listed) {}
    }

    async fn until(&mut self, what: &str, wanted: impl Fn(&Workspace) -> bool) {
        let seen = async {
            while !wanted(&self.workspace) {
                self.next().await;
            }
        };
        let seen = tokio::time::timeout(Duration::from_secs(10), seen).await;
        seen.unwrap_or_else(|_| panic!("never: {what}"));
    }

    /// Long enough for an answer that must change nothing to have done its harm.
    async fn a_moment(&mut self) {
        let _ = tokio::time::timeout(Duration::from_millis(300), async {
            loop {
                self.next().await;
            }
        })
        .await;
    }

    fn open_server(&mut self, server: &str) {
        if let Some(command) = self.workspace.open_server(server) {
            let _ = self.commands.send(command);
        }
    }

    fn names(&self) -> Vec<&str> {
        let channels = self.workspace.channels().expect("no channels yet");
        channels.rooms.iter().map(|room| &*room.name).collect()
    }

    fn at(&self) -> (&str, Option<&str>) {
        let server = self.workspace.server().map_or("", |server| &server.name);
        (server, self.workspace.room().map(|room| &*room.name))
    }
}

fn places(server: &Server, file: &Path) -> Places {
    Places::read(Some(file.to_owned()), &server.at(), "u")
}

async fn two_servers() -> Server {
    let server = Server::start().await;
    let ours = [
        room("a", "general", "text", 0),
        room("a", "lobby", "voice", 1),
    ];
    server.set_channels("a", "Friends", channels(&ours, &[]));
    let theirs = [room("b", "news", "text", 0), room("b", "stage", "voice", 1)];
    server.set_channels("b", "Club", channels(&theirs, &[]));
    server
}

#[tokio::test]
async fn both_servers_are_there_and_every_change_shows_at_once() {
    let (server, folder) = (two_servers().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let servers = member.workspace.servers().iter();
    assert_eq!(
        servers.map(|it| &*it.name).collect::<Vec<_>>(),
        ["Friends", "Club"]
    );
    assert_eq!(member.names(), ["GENERAL", "LOBBY"]);
    assert_eq!(member.at(), ("Friends", Some("GENERAL")));

    // Created and moved into a category, both elsewhere.
    let games = json!({ "id": "games", "serverId": "a", "name": "Games", "position": 1 });
    let moved = with(
        room("a", "lobby", "voice", 1),
        json!({ "categoryId": "games" }),
    );
    let rooms = [
        room("a", "general", "text", 0),
        moved,
        room("a", "new", "text", 2),
    ];
    server.set_channels("a", "Friends", channels(&rooms, &[games]));
    server.send("server:roomsChanged", json!({ "serverId": "a" }));
    member
        .until("the new channel", |it| {
            it.channels().unwrap().rooms.len() == 3
        })
        .await;
    let groups = member.workspace.channels().unwrap().groups();
    let names = groups.iter().map(|group| {
        let rooms = group.rooms.iter().map(|room| &*room.name);
        (
            group.category.map(|it| &*it.name),
            rooms.collect::<Vec<_>>(),
        )
    });
    let wanted = [
        (None, vec!["GENERAL", "NEW"]),
        (Some("Games"), vec!["LOBBY"]),
    ];
    assert_eq!(names.collect::<Vec<_>>(), wanted);

    server.send(
        "server:updated",
        json!({ "serverId": "a", "name": "Old friends" }),
    );
    member
        .until("the new name", |it| {
            it.server().unwrap().name == "Old friends"
        })
        .await;

    // The list of the other Server is in memory, so it takes no waiting.
    member.open_server("b");
    assert_eq!(member.at(), ("Club", Some("NEWS")));
    assert_eq!(member.names(), ["NEWS", "STAGE"]);
}

/// Nothing says so but the presence of a Server this side has never heard of.
#[tokio::test]
async fn a_server_joined_in_a_browser_appears() {
    let (server, folder) = (two_servers().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    server.set_channels("c", "New", channels(&[room("c", "hello", "text", 0)], &[]));
    server.send(
        "presence:serverSnapshot",
        json!({ "serverId": "c", "users": [] }),
    );
    member
        .until("the new Server", |it| it.servers().len() == 3)
        .await;
    member.open_server("c");
    member.until("its channels", |it| it.room().is_some()).await;
    assert_eq!(member.at(), ("New", Some("HELLO")));
}

#[tokio::test]
async fn a_lost_channel_moves_the_member_off_and_takes_everything_along() {
    let (server, folder) = (two_servers().await, Folder::new());
    let private = json!({ "isPrivate": true });
    let secret = with(room("a", "secret", "text", 2), private.clone());
    let den = with(room("a", "den", "voice", 3), private);
    let before = [room("a", "general", "text", 0), secret, den];
    server.set_channels("a", "Friends", channels(&before, &[]));
    server.set_voice("den", &[in_voice("ada")], Some(5000));
    let mut member = Member::start(&server, &folder).await;
    member.until("Ada", |it| !it.people("den").is_empty()).await;
    member.workspace.open_room("secret");
    member.open_server("b");
    member.open_server("a");
    assert_eq!(member.at(), ("Friends", Some("SECRET")));

    server.set_channels(
        "a",
        "Friends",
        channels(&[room("a", "general", "text", 0)], &[]),
    );
    server.send("server:roomsChanged", json!({ "serverId": "a" }));
    member
        .until("the shorter list", |it| {
            it.channels().unwrap().rooms.len() == 1
        })
        .await;
    assert_eq!(member.at(), ("Friends", Some("GENERAL")));
    assert!(member.workspace.people("den").is_empty());
    assert!(member.workspace.call_start("den").is_none());
    assert!(member.workspace.activity("a").is_none());

    // Late news of it from before.
    let late = server.set_voice("den", &[in_voice("ada")], Some(6000));
    server.send("voice:snapshot", late);
    member.a_moment().await;
    assert!(member.workspace.people("den").is_empty());

    // No way back into it, now or the next time.
    while member.workspace.go_back() {
        assert!(member.at().1.is_some_and(|name| name != "SECRET"));
    }
    while member.workspace.go_forward() {
        assert!(member.at().1.is_some_and(|name| name != "SECRET"));
    }
    member.workspace.settle();
    let kept = std::fs::read_to_string(folder.file("places.json")).unwrap();
    assert!(
        kept.contains("general") && !kept.contains("secret"),
        "{kept}"
    );
}

#[tokio::test]
async fn a_lost_server_moves_the_member_to_the_next_one() {
    for (event, more) in [
        (
            "server:accessRevoked",
            json!({ "serverId": "a", "reason": "kicked" }),
        ),
        ("server:deleted", json!({ "serverId": "a" })),
    ] {
        let (server, folder) = (two_servers().await, Folder::new());
        let mut member = Member::start(&server, &folder).await;
        member.open_server("b");
        member.open_server("a");
        server.remove_server("a");
        server.send(event, more);
        member
            .until("it is gone", |it| it.servers().len() == 1)
            .await;
        assert_eq!(member.at(), ("Club", Some("NEWS")), "{event}");
        assert!(!member.workspace.go_back() && !member.workspace.go_forward());

        server.remove_server("b");
        server.send("server:deleted", json!({ "serverId": "b" }));
        member
            .until("nothing is left", |it| it.servers().is_empty())
            .await;
        assert!(member.workspace.is_loaded() && member.workspace.server().is_none());
        member.workspace.settle();
        let kept = std::fs::read_to_string(folder.file("places.json")).unwrap_or_default();
        assert!(
            !kept.contains("general") && !kept.contains("news"),
            "{kept}"
        );
    }
}

#[tokio::test]
async fn a_late_answer_for_a_server_already_left_changes_nothing() {
    let (server, folder) = (two_servers().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let (tell, told) = oneshot::channel();
    server.instead("GET /api/servers/a/rooms", Instead::Wait(told));
    let asked = server.times_asked("GET /api/servers/a/rooms");
    server.send("server:roomsChanged", json!({ "serverId": "a" }));
    while server.times_asked("GET /api/servers/a/rooms") == asked {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // The answer is held back while the member goes to the other Server, and then loses this one.
    member.open_server("b");
    server.remove_server("a");
    server.send(
        "server:accessRevoked",
        json!({ "serverId": "a", "reason": "banned" }),
    );
    member
        .until("it is gone", |it| it.servers().len() == 1)
        .await;
    tell.send(()).ok();
    member.a_moment().await;
    assert_eq!(member.at(), ("Club", Some("NEWS")));
    assert_eq!(member.workspace.servers().len(), 1);
    member.open_server("a");
    assert_eq!(member.at(), ("Club", Some("NEWS")));
}

#[tokio::test]
async fn an_older_answer_does_not_undo_a_new_name() {
    let (server, folder) = (two_servers().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let (tell, told) = oneshot::channel();
    server.instead("GET /api/servers", Instead::Wait(told));
    let asked = server.times_asked("GET /api/servers");
    // A Server this member does not know yet makes the client ask for all of them.
    let new = json!({ "serverId": "new", "users": [] });
    server.send("presence:serverSnapshot", new);
    while server.times_asked("GET /api/servers") == asked {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let ours = [room("a", "general", "text", 0)];
    server.set_channels("a", "Buddies", channels(&ours, &[]));
    server.send(
        "server:updated",
        json!({ "serverId": "a", "name": "Buddies" }),
    );
    let is_new = |it: &Workspace| it.servers()[0].name == "Buddies";
    member.until("the new name", is_new).await;
    tell.send(()).ok();
    member.a_moment().await;
    assert!(is_new(&member.workspace));
}

#[tokio::test]
async fn an_older_answer_does_not_replace_a_newer_one() {
    let (server, folder) = (two_servers().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let secret = [
        room("a", "general", "text", 0),
        room("a", "secret", "text", 1),
    ];
    server.set_channels("a", "Friends", channels(&secret, &[]));
    let (tell, told) = oneshot::channel();
    server.instead("GET /api/servers/a/rooms", Instead::Wait(told));
    let asked = server.times_asked("GET /api/servers/a/rooms");
    server.send("server:roomsChanged", json!({ "serverId": "a" }));
    while server.times_asked("GET /api/servers/a/rooms") == asked {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    server.set_channels(
        "a",
        "Friends",
        channels(&[room("a", "general", "text", 0)], &[]),
    );
    server.send("server:roomsChanged", json!({ "serverId": "a" }));
    member
        .until("the newer list", |it| {
            it.channels().unwrap().rooms.len() == 1
        })
        .await;
    tell.send(()).ok();
    member.a_moment().await;
    assert_eq!(member.names(), ["GENERAL"]);
}

#[tokio::test]
async fn after_a_lost_connection_the_lists_are_fresh_and_there_is_one_connection() {
    let (server, folder) = (two_servers().await, Folder::new());
    server.set_voice("lobby", &[in_voice("ada")], Some(1000));
    server.set_voice("stage", &[in_voice("bo")], Some(1000));
    let mut member = Member::start(&server, &folder).await;
    member
        .until("Bo", |it| !it.people("stage").is_empty())
        .await;

    // All of this happens while nobody can be told.
    server.close_sockets();
    let ours = [
        room("a", "renamed", "text", 0),
        room("a", "lobby", "voice", 1),
    ];
    server.set_channels("a", "Friends", channels(&ours, &[]));
    server.set_voice("lobby", &[], None);
    server.remove_server("b");
    member.listed().await;
    member
        .until("nobody is in the lobby", |it| it.people("lobby").is_empty())
        .await;
    assert_eq!(member.workspace.servers().len(), 1);
    assert_eq!(member.names(), ["RENAMED", "LOBBY"]);
    assert_eq!(member.at(), ("Friends", Some("RENAMED")));
    assert!(member.workspace.people("stage").is_empty());
    assert_eq!(server.sockets(), 1);
}

#[tokio::test]
async fn an_answer_that_never_came_is_asked_for_again() {
    let (server, folder) = (two_servers().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    server.instead("GET /api/servers/a/rooms", Instead::Lose);
    let broken = http(500, "", &json!({ "error": "broken" }));
    server.instead("GET /api/servers", Instead::Say(broken));
    let mut member = Member::with(&session, Places::default()).await;
    member.until("it says so", Workspace::is_late).await;
    member
        .until("both came after all", |it| it.room().is_some())
        .await;
    assert!(!member.workspace.is_late());
    assert_eq!(member.at(), ("Friends", Some("GENERAL")));
    assert_eq!(member.problems, Vec::<String>::new());
}

#[tokio::test]
async fn who_is_in_voice_shows_for_every_server() {
    let (server, folder) = (two_servers().await, Folder::new());
    server.set_voice("stage", &[in_voice("bo")], Some(60_000));
    let mut member = Member::start(&server, &folder).await;
    member
        .until("Bo", |it| !it.people("stage").is_empty())
        .await;
    assert_eq!(member.workspace.activity("b"), Some(Activity::Occupied));
    assert_eq!(member.workspace.activity("a"), None);
    let ran = member.workspace.call_start("stage").unwrap().elapsed();
    assert!((60..70).contains(&ran.as_secs()));

    // A Bot alone is nobody.
    let mut bot = in_voice("bot");
    bot["user"]["isBot"] = true.into();
    server.send("voice:snapshot", server.set_voice("stage", &[bot], None));
    member
        .until("the call is over", |it| it.call_start("stage").is_none())
        .await;
    assert_eq!(member.workspace.people("stage").len(), 1);
    assert_eq!(member.workspace.activity("b"), None);
}

#[tokio::test]
async fn a_call_opens_its_channel_and_a_listed_one_cannot_be_entered() {
    let (server, folder) = (two_servers().await, Folder::new());
    let listed = json!({ "isPrivate": true, "listed": true, "canEnter": false });
    let ours = [
        room("a", "general", "text", 0),
        room("a", "lobby", "voice", 1),
        with(room("a", "closed", "voice", 2), listed),
    ];
    server.set_channels("a", "Friends", channels(&ours, &[]));
    // An older server might still say how long that Call has run.
    server.set_voice("closed", &[in_voice("ada")], Some(5000));
    let mut member = Member::start(&server, &folder).await;
    member
        .until("Ada", |it| !it.people("closed").is_empty())
        .await;
    assert!(member.workspace.call_start("closed").is_none());
    assert!(member.workspace.enter("closed").is_none());

    // Asked for here, so it opens once they are in, and not before.
    assert!(member.workspace.enter("lobby").is_some());
    // A second press would leave and join again.
    assert!(member.workspace.enter("lobby").is_none());
    assert!(member.workspace.enter("stage").is_none());
    member.workspace.hear(&ClientEvent::NotJoined);
    assert!(member.workspace.enter("lobby").is_some());
    assert_eq!(member.at(), ("Friends", Some("GENERAL")));
    let joined = |room: &str| ClientEvent::Joined {
        room: room.into(),
        muted: false,
        deafened: false,
    };
    member.workspace.hear(&joined("lobby"));
    assert_eq!(member.at(), ("Friends", Some("LOBBY")));
    assert_eq!(member.workspace.activity("a"), Some(Activity::Own));

    // Joining begins with leaving, so without a connection it would only end the call.
    let socket = |socket| {
        ClientEvent::Connection(Connection {
            socket,
            ..member.workspace.connection()
        })
    };
    let (silent, live) = (socket(Socket::Silent), socket(Socket::Live));
    member.workspace.hear(&silent);
    assert!(member.workspace.enter("stage").is_none());
    member.workspace.hear(&live);
    assert!(member.workspace.enter("stage").is_some());
    member.workspace.hear(&ClientEvent::NotJoined);

    // An owner's move is followed by whoever looks at the call, and by nobody else.
    member.workspace.hear(&ClientEvent::Left(None));
    member.workspace.hear(&joined("stage"));
    assert_eq!(member.at(), ("Club", Some("STAGE")));
    member.workspace.open_room("general");
    member.workspace.hear(&ClientEvent::Left(None));
    member.workspace.hear(&joined("lobby"));
    assert_eq!(member.at(), ("Friends", Some("GENERAL")));
}

#[tokio::test]
async fn the_last_channel_and_the_folds_are_there_the_next_time() {
    let (server, folder) = (two_servers().await, Folder::new());
    let games = json!({ "id": "games", "serverId": "a", "name": "Games", "position": 1 });
    let ours = [
        room("a", "general", "text", 0),
        room("a", "photos", "text", 1),
    ];
    server.set_channels("a", "Friends", channels(&ours, &[games]));
    let mut member = Member::start(&server, &folder).await;
    member.workspace.open_room("photos");
    member.workspace.fold("games", true);
    member.open_server("b");
    member.workspace.open_room("stage");
    // Back over two Servers, and forward again.
    assert!(member.workspace.go_back() && member.workspace.go_back());
    assert_eq!(member.at(), ("Friends", Some("PHOTOS")));
    assert!(member.workspace.go_forward());
    assert_eq!(member.at(), ("Club", Some("NEWS")));
    member.workspace.settle();
    drop(member);

    let again = Member::start(&server, &folder).await;
    assert_eq!(again.at(), ("Friends", Some("PHOTOS")));
    assert!(again.workspace.is_folded("games"));
}

#[tokio::test]
async fn a_server_that_says_nothing_is_noticed_and_so_is_its_return() {
    let (server, folder) = (two_servers().await, Folder::new());
    server.fall_silent(true);
    let mut member = Member::start(&server, &folder).await;
    member
        .until("silence", |it| it.connection().socket == Socket::Silent)
        .await;
    server.fall_silent(false);
    member
        .until("an answer", |it| it.connection().socket == Socket::Live)
        .await;
    // Silence is not a lost connection.
    assert!(!member.workspace.connection().blocked);
    assert_eq!(server.sockets(), 1);
    assert_eq!(server.times_heard("connection:probe"), 2);
}

/// The member still sees the channel, and can no longer be in it.
#[tokio::test]
async fn a_voice_channel_that_becomes_listed_closes() {
    let (server, folder) = (two_servers().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    server.set_voice("lobby", &[in_voice("ada")], Some(1000));
    member.workspace.open_room("lobby");
    let listed = json!({ "isPrivate": true, "listed": true, "canEnter": false });
    let ours = [
        room("a", "general", "text", 0),
        with(room("a", "lobby", "voice", 1), listed),
    ];
    server.set_channels("a", "Friends", channels(&ours, &[]));
    server.send("server:roomsChanged", json!({ "serverId": "a" }));
    let seen = |it: &Workspace| !it.channels().unwrap().rooms[1].can_enter;
    member.until("it is only listed", seen).await;
    assert_eq!(member.at(), ("Friends", Some("GENERAL")));
    member.workspace.open_room("lobby");
    assert!(!member.workspace.go_back());
    assert_eq!(member.at(), ("Friends", Some("GENERAL")));
    // Who is in it shows, as on the web.
    member
        .until("Ada", |it| !it.people("lobby").is_empty())
        .await;
}
