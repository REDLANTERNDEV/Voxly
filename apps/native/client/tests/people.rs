//! Who a member sees in a Server, as what, and what they are told of one person.

mod member;
mod support;

use std::time::Duration;

use member::Member;
use serde_json::{Value, json};
use support::{Folder, Instead, Server, channels, http, is_lost, me, person, role, room, with};
use tokio::sync::oneshot;
use voxly_client::{
    ClientCommand, ClientEvent, Profiled,
    roster::{Heading, Presence},
    workspace::Workspace,
};
use voxly_contract::people::{PresenceChoiceRequest, PresenceDuration};
use voxly_platform::activity::Activity;

/// One Server with Ada online, Bo offline and a Music bot.
async fn a_server() -> Server {
    let server = Server::start().await;
    let rooms = [room("a", "general", "text", 0)];
    server.set_channels("a", "Friends", channels(&rooms, &[]));
    let bot = with(person("music"), json!({ "isBot": true }));
    let everybody = [person("ada"), person("bo"), me(), bot.clone()];
    server.set_people("a", &everybody, &[person("ada"), me(), bot]);
    server
}

/// A heading, how many people it counts, and who is below it.
type Group = (String, usize, Vec<(String, Presence)>);

/// The list beside a channel.
fn list(workspace: &Workspace, search: &str) -> Vec<Group> {
    let sections = workspace.members(search).map(|members| members.sections);
    let sections = sections.unwrap_or_default().into_iter().map(|section| {
        let heading = match section.heading {
            Heading::Role(role) => role.name.clone().unwrap_or_default(),
            Heading::Online => "Online".into(),
            Heading::Offline => "Offline".into(),
        };
        let people = section.people.iter();
        let people = people.map(|person| (person.user.nickname.clone(), person.presence));
        (heading, section.count, people.collect())
    });
    sections.collect()
}

fn names(workspace: &Workspace, heading: &str) -> Vec<String> {
    let sections = list(workspace, "").into_iter();
    let mut people = sections.filter(|(name, ..)| name == heading);
    let people = people.next().map(|(_, _, people)| people);
    let people = people.unwrap_or_default().into_iter();
    people.map(|(name, _)| name).collect()
}

fn presence(workspace: &Workspace, nickname: &str) -> Option<Presence> {
    let mut everybody = list(workspace, "")
        .into_iter()
        .flat_map(|(_, _, people)| people);
    everybody
        .find(|(name, _)| name == nickname)
        .map(|(_, it)| it)
}

fn news(user: Value) -> Value {
    json!({ "serverId": "a", "user": user })
}

#[tokio::test]
async fn whatever_changes_elsewhere_shows_without_opening_anything_again() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    member
        .until("everybody", |it| names(it, "Offline") == ["BO"])
        .await;
    // The Bot is among them and counts for nobody.
    let everybody = [
        ("ADA", Presence::Online),
        ("Deniz", Presence::Online),
        ("MUSIC", Presence::Online),
    ];
    let everybody = everybody.map(|(name, presence)| (name.to_owned(), presence));
    let seen = list(&member.workspace, "");
    assert_eq!(seen[0], ("Online".to_owned(), 2, everybody.to_vec()));
    assert_eq!(member.workspace.members("").unwrap().online, 2);

    // Presence.
    server.send("presence:serverOnline", news(person("bo")));
    let away = json!({ "serverId": "a", "userId": "ada", "status": "dnd" });
    server.send("presence:serverStatus", away);
    member
        .until("Bo online", |it| names(it, "Offline").is_empty())
        .await;
    member
        .until("Ada busy", |it| {
            presence(it, "ADA") == Some(Presence::DoNotDisturb)
        })
        .await;
    server.send(
        "presence:serverOffline",
        json!({ "serverId": "a", "userId": "bo" }),
    );
    member
        .until("Bo offline", |it| names(it, "Offline") == ["BO"])
        .await;

    // A nickname, which says nothing of a Status.
    let renamed = with(person("ada"), json!({ "nickname": "Zoe" }));
    server.send("server:memberUpdated", news(renamed.clone()));
    member
        .until("the nickname", |it| presence(it, "Zoe").is_some())
        .await;
    assert_eq!(
        presence(&member.workspace, "Zoe"),
        Some(Presence::DoNotDisturb)
    );

    // A Role that is shown separately, and somebody who gets it.
    let guides = with(
        role("a", "guides", 2),
        json!({ "separate": true, "color": "#14958a" }),
    );
    server.set_roles("a", &[guides]);
    server.send("server:rolesChanged", json!({ "serverId": "a" }));
    let held = with(renamed, json!({ "roleIds": ["guides"] }));
    server.send("server:memberUpdated", news(held));
    member
        .until("the group", |it| names(it, "GUIDES") == ["Zoe"])
        .await;
    assert_eq!(names(&member.workspace, "Online"), ["Deniz", "MUSIC"]);

    // Somebody new, and somebody gone.
    server.set_people("a", &[me(), person("cy")], &[]);
    server.send("server:directoryChanged", json!({ "serverId": "a" }));
    member
        .until("the newcomer", |it| names(it, "Offline") == ["CY"])
        .await;
}

#[tokio::test]
async fn a_directory_or_a_nickname_never_makes_somebody_look_online() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let bo = |it: &Workspace| presence(it, "BO") == Some(Presence::Offline);
    member.until("Bo offline", bo).await;

    let renamed = with(person("bo"), json!({ "nickname": "Bob" }));
    server.send("server:memberUpdated", news(renamed.clone()));
    member
        .until("the nickname", |it| presence(it, "Bob").is_some())
        .await;
    assert_eq!(names(&member.workspace, "Offline"), ["Bob"]);

    // Nor does a Status, which says how somebody is there and not that they are.
    let status = json!({ "serverId": "a", "userId": "bo", "status": "idle" });
    server.send("presence:serverStatus", status);
    let everybody = [
        renamed,
        me(),
        with(person("cy"), json!({ "status": "online" })),
    ];
    server.set_people("a", &everybody, &[]);
    server.send("server:directoryChanged", json!({ "serverId": "a" }));
    member
        .until("the newcomer", |it| presence(it, "CY").is_some())
        .await;
    assert_eq!(names(&member.workspace, "Offline"), ["Bob", "CY"]);
}

#[tokio::test]
async fn invisible_is_seen_by_the_member_alone() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let picked = |status| json!({ "status": status, "until": null });
    server.send("presence:choice", picked("invisible"));
    member
        .until("Invisible", |it| it.presence() == Presence::Invisible)
        .await;
    // Their own row is where everybody else has them.
    let own = |it: &Workspace| presence(it, "Deniz");
    assert_eq!(own(&member.workspace), Some(Presence::Invisible));
    assert_eq!(names(&member.workspace, "Offline"), ["BO", "Deniz"]);
    assert_eq!(member.workspace.members("").unwrap().online, 1);

    // Another who is, is as offline as anybody.
    server.send(
        "presence:serverOffline",
        json!({ "serverId": "a", "userId": "ada" }),
    );
    member
        .until("Ada offline", |it| {
            presence(it, "ADA") == Some(Presence::Offline)
        })
        .await;

    server.send("presence:choice", picked("dnd"));
    member
        .until("Do Not Disturb", |it| {
            own(it) == Some(Presence::DoNotDisturb)
        })
        .await;
    server.send("presence:choice", picked("a-newer-one"));
    member
        .until("Online", |it| own(it) == Some(Presence::Online))
        .await;
}

#[tokio::test]
async fn a_private_channel_lists_those_with_access() {
    let (server, folder) = (a_server().await, Folder::new());
    let access = json!({ "isPrivate": true, "accessUserIds": ["bo"], "accessRoleIds": ["guides"] });
    let read_only = json!({ "isPrivate": true, "listed": true, "canEnter": false });
    let rooms = [
        room("a", "general", "text", 0),
        with(room("a", "diary", "text", 1), access),
        with(room("a", "news", "text", 2), read_only),
    ];
    server.set_channels("a", "Friends", channels(&rooms, &[]));
    let role = |id, changes| with(role("a", id, 1), changes);
    server.set_roles(
        "a",
        &[
            role("guides", json!({})),
            role("chiefs", json!({ "permissions": ["administrator"] })),
        ],
    );
    let having = |id, role| with(person(id), json!({ "roleIds": [role] }));
    let owner = with(person("olga"), json!({ "role": "owner" }));
    let bot = with(having("music", "chiefs"), json!({ "isBot": true }));
    let everybody = [
        me(),
        person("ada"),
        person("bo"),
        having("cy", "guides"),
        having("di", "chiefs"),
        owner,
        bot,
    ];
    server.set_people("a", &everybody, &[]);
    let mut member = Member::start(&server, &folder).await;
    member
        .until("everybody", |it| names(it, "Offline").len() == 6)
        .await;
    assert!(!member.workspace.members("").unwrap().scoped);

    member.workspace.open_room("diary");
    assert!(member.workspace.members("").unwrap().scoped);
    assert_eq!(
        names(&member.workspace, "Offline"),
        ["BO", "CY", "DI", "OLGA"]
    );
    assert_eq!(names(&member.workspace, "Online"), ["Deniz"]);
    // Who may enter is not told to those who may only read.
    member.workspace.open_room("news");
    assert!(!member.workspace.members("").unwrap().scoped);
    assert_eq!(names(&member.workspace, "Offline").len(), 6);
}

#[tokio::test]
async fn a_name_is_found_and_sorted_whatever_marks_its_letters_have() {
    let (server, folder) = (a_server().await, Folder::new());
    let named = |id, name| with(person(id), json!({ "nickname": name }));
    let everybody = [
        me(),
        named("1", "Zeki"),
        named("2", "Şule"),
        named("3", "sam"),
        named("4", "Iğdır"),
        named("5", "İpek"),
        named("6", "Tan"),
    ];
    server.set_people("a", &everybody, &[]);
    let mut member = Member::start(&server, &folder).await;
    member
        .until("everybody", |it| names(it, "Offline").len() == 6)
        .await;
    let sorted = ["Iğdır", "İpek", "sam", "Şule", "Tan", "Zeki"];
    assert_eq!(names(&member.workspace, "Offline"), sorted);

    let found = |search| -> Vec<_> {
        let sections = list(&member.workspace, search).into_iter();
        let people = sections.flat_map(|(_, _, people)| people);
        people.map(|(name, _)| name).collect()
    };
    assert_eq!(found(" SULE "), ["Şule"]);
    assert_eq!(found("ipek"), ["İpek"]);
    assert!(found("nobody").is_empty());
    // The figure above the list is of the Server, and not of what is searched for.
    assert_eq!(member.workspace.members("nobody").unwrap().online, 1);
}

#[tokio::test]
async fn nobody_stays_of_a_server_the_member_lost() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    member
        .until("everybody", |it| presence(it, "BO").is_some())
        .await;
    server.remove_server("a");
    let kicked = json!({ "serverId": "a", "reason": "kicked" });
    server.send("server:accessRevoked", kicked);
    member
        .until("it is gone", |it| it.servers().is_empty())
        .await;
    // Late news of it from before.
    server.send("presence:serverOnline", news(person("ada")));
    member.a_moment().await;
    assert!(member.workspace.members("").is_none() && member.workspace.person("ada").is_none());

    // Joined once more, it is as it is by then.
    let rooms = [room("a", "general", "text", 0)];
    server.set_channels("a", "Friends", channels(&rooms, &[]));
    server.set_people("a", &[me(), person("cy")], &[]);
    let nobody = json!({ "serverId": "a", "users": [] });
    server.send("presence:serverSnapshot", nobody);
    member
        .until("everybody by now", |it| names(it, "Offline") == ["CY"])
        .await;
}

#[tokio::test]
async fn an_older_directory_does_not_undo_a_new_nickname() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    member
        .until("everybody", |it| presence(it, "BO").is_some())
        .await;
    let route = "GET /api/servers/a/directory";
    let (tell, told) = oneshot::channel();
    server.instead(route, Instead::Wait(told));
    let asked = server.times_asked(route);
    server.send("server:directoryChanged", json!({ "serverId": "a" }));
    while server.times_asked(route) == asked {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let renamed = with(person("bo"), json!({ "nickname": "Bob" }));
    server.set_people("a", &[me(), renamed.clone()], &[]);
    server.send("server:memberUpdated", news(renamed));
    member
        .until("the nickname", |it| presence(it, "Bob").is_some())
        .await;
    tell.send(()).ok();
    member.a_moment().await;
    assert_eq!(names(&member.workspace, "Offline"), ["Bob"]);
}

#[tokio::test]
async fn idle_is_told_when_it_changes_and_once_more_after_a_reconnect() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let told = |server: &Server| server.heard("presence:setStatus");
    let is = |wanted| move |it: &Workspace| it.presence() == wanted;
    let does = |member: &Member, activity| {
        let _ = member.commands.send(ClientCommand::Activity(activity));
    };
    // The server takes a new connection for somebody who is there.
    does(&member, Activity::Input);
    member.a_moment().await;
    assert!(told(&server).is_empty());

    does(&member, Activity::Locked);
    member.until("Idle", is(Presence::Idle)).await;
    does(&member, Activity::Locked);
    member.a_moment().await;
    assert_eq!(told(&server), ["idle"]);
    assert_eq!(presence(&member.workspace, "Deniz"), Some(Presence::Idle));

    server.close_sockets();
    while !is_lost(&member.next().await) {}
    member.listed().await;
    member.a_moment().await;
    assert_eq!(told(&server), ["idle", "idle"]);

    does(&member, Activity::Input);
    member.until("Online", is(Presence::Online)).await;
    member.a_moment().await;
    assert_eq!(told(&server), ["idle", "idle", "online"]);
    server.close_sockets();
    while !is_lost(&member.next().await) {}
    // Nobody is there to be told until the connection is back.
    does(&member, Activity::Locked);
    member.until("Idle", is(Presence::Idle)).await;
    member.listed().await;
    member.a_moment().await;
    assert_eq!(told(&server), ["idle", "idle", "online", "idle"]);
}

#[tokio::test]
async fn a_picked_status_is_what_the_server_answers() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let hour = PresenceDuration::Timed {
        duration_minutes: 60,
    };
    let pick = |member: &Member, status| {
        let _ = member.commands.send(ClientCommand::SetStatus(status));
    };
    pick(&member, PresenceChoiceRequest::Dnd { duration: hour });
    member
        .until("Do Not Disturb", |it| {
            it.presence() == Presence::DoNotDisturb
        })
        .await;
    assert!(member.workspace.status().until.is_some());
    let sent = json!({ "status": "dnd", "duration": { "mode": "timed", "durationMinutes": 60 } });
    assert_eq!(server.heard("presence:setChoice"), [sent]);

    // It is the member's word, whatever is measured.
    let _ = member
        .commands
        .send(ClientCommand::Activity(Activity::Locked));
    member.a_moment().await;
    assert_eq!(member.workspace.presence(), Presence::DoNotDisturb);
    pick(&member, PresenceChoiceRequest::Online);
    member
        .until("Idle, as measured", |it| it.presence() == Presence::Idle)
        .await;
}

#[tokio::test]
async fn a_profile_is_asked_for_and_says_when_somebody_is_gone() {
    let (server, folder) = (a_server().await, Folder::new());
    server.set_profile("a", "ada", &[("a", "Friends")]);
    let mut member = Member::start(&server, &folder).await;
    let ask = async |member: &Member, user: &str| {
        let (tell, told) = oneshot::channel();
        let _ = member.commands.send(ClientCommand::AskProfile {
            server: "a".into(),
            user: user.into(),
            answer: tell,
        });
        told.await.unwrap()
    };
    let Profiled::Here(profile) = ask(&member, "ada").await else {
        panic!("no profile");
    };
    assert_eq!(profile.account_nickname, "account ada");
    let mutual = profile.mutual_servers.iter();
    assert_eq!(mutual.map(|it| &*it.name).collect::<Vec<_>>(), ["Friends"]);
    assert!(matches!(ask(&member, "bo").await, Profiled::Former));

    let busy = http(502, "", &json!({}));
    server.instead("GET /api/servers/a/members/ada/profile", Instead::Say(busy));
    assert!(matches!(ask(&member, "ada").await, Profiled::Failed));
    assert!(matches!(ask(&member, "ada").await, Profiled::Here(_)));
    // It is said where it was asked, and is no trouble of the whole window.
    member.a_moment().await;
    assert!(member.problems.is_empty(), "{:?}", member.problems);
}

#[tokio::test]
async fn the_members_own_nickname_is_saved_for_one_server() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let (tell, told) = oneshot::channel();
    let _ = member.commands.send(ClientCommand::AskServers(tell));
    let servers = told.await.unwrap().expect("no Servers");
    assert_eq!(servers.len(), 1);

    let save = async |member: &Member, nickname: Option<&str>| {
        let (tell, told) = oneshot::channel();
        let _ = member.commands.send(ClientCommand::SetNickname {
            server: "a".into(),
            nickname: nickname.map(str::to_owned),
            answer: tell,
        });
        told.await.unwrap()
    };
    assert!(save(&member, Some("Captain")).await);
    member
        .until("the nickname", |it| presence(it, "Captain").is_some())
        .await;
    assert!(save(&member, None).await);
    member
        .until("the account nickname", |it| presence(it, "Deniz").is_some())
        .await;

    let busy = http(502, "", &json!({}));
    server.instead(
        "PATCH /api/servers/a/members/u/nickname",
        Instead::Say(busy),
    );
    assert!(!save(&member, Some("Skipper")).await);
    member.a_moment().await;
    assert!(presence(&member.workspace, "Deniz").is_some() && member.problems.is_empty());
}

#[tokio::test]
async fn how_long_a_server_waits_can_change_meanwhile() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let waits = |minutes| {
        move |it: &Workspace| {
            it.server()
                .is_some_and(|server| server.afk_timeout_minutes == minutes)
        }
    };
    member.until("an hour", waits(60)).await;
    let news = json!({ "serverId": "a", "afkTimeoutMinutes": 15 });
    server.send("server:afkUpdated", news);
    member.until("a quarter", waits(15)).await;
}

#[tokio::test]
async fn the_members_own_mark_is_what_everybody_else_sees() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let is = |wanted| move |it: &Workspace| it.presence() == wanted;
    let _ = member
        .commands
        .send(ClientCommand::Activity(Activity::Locked));
    member.until("Idle", is(Presence::Idle)).await;
    // The same Account is in use in a browser on another computer.
    server.measure(&json!("online"));
    member.until("Online", is(Presence::Online)).await;
    assert_eq!(presence(&member.workspace, "Deniz"), Some(Presence::Online));
}

#[tokio::test]
async fn an_older_answer_does_not_undo_how_long_a_server_waits() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    let route = "GET /api/servers";
    let (tell, told) = oneshot::channel();
    server.instead(route, Instead::Wait(told));
    let asked = server.times_asked(route);
    let new = json!({ "serverId": "new", "users": [] });
    server.send("presence:serverSnapshot", new);
    while server.times_asked(route) == asked {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let news = json!({ "serverId": "a", "afkTimeoutMinutes": 15 });
    server.send("server:afkUpdated", news);
    member.a_moment().await;
    assert_eq!(server.times_asked(route), asked + 2);
    tell.send(()).ok();
}

#[tokio::test]
async fn nobody_has_left_before_everybody_is_known() {
    let (server, folder) = (a_server().await, Folder::new());
    let (tell, told) = oneshot::channel();
    server.instead("GET /api/servers/a/directory", Instead::Wait(told));
    let session = server.sign_in(folder.keep()).await;
    let places = member::places(&server, &folder.file("places.json"));
    let mut member = Member::with(&session, places).await;
    member
        .until("who is online", |it| presence(it, "ADA").is_some())
        .await;
    server.send("server:memberUpdated", news(person("ada")));
    member.a_moment().await;
    assert!(!member.workspace.has_left("bo"));
    tell.send(()).ok();
    member
        .until("everybody", |it| presence(it, "BO").is_some())
        .await;
    assert!(member.workspace.has_left("nobody"));
}

#[tokio::test]
async fn a_status_without_an_answer_holds_nothing_up_and_is_told() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    server.fall_silent(true);
    let away = PresenceChoiceRequest::Invisible {
        duration: PresenceDuration::Indefinite,
    };
    let _ = member.commands.send(ClientCommand::SetStatus(away));
    let _ = member
        .commands
        .send(ClientCommand::Activity(Activity::Locked));
    member.a_moment().await;
    assert_eq!(server.heard("presence:setStatus"), ["idle"]);
    server.close_sockets();
    while !matches!(member.next().await, ClientEvent::StatusFailed) {}
    assert_ne!(member.workspace.presence(), Presence::Invisible);
    assert!(member.problems.is_empty(), "{:?}", member.problems);
}

/// Unlike somebody who left, whose name the card that is open still says.
#[tokio::test]
async fn a_deleted_account_is_told_apart_from_a_former_member() {
    let (server, folder) = (a_server().await, Folder::new());
    let mut member = Member::start(&server, &folder).await;
    server.set_people("a", &[person("ada"), me()], &[person("ada"), me()]);
    let gone = json!({ "serverId": "a", "userId": "bo" });
    server.send("server:memberDeleted", gone);
    member
        .until("it is deleted", |it| {
            it.is_deleted("bo") && it.has_left("bo")
        })
        .await;
    assert!(!member.workspace.is_deleted("ada"));
}
