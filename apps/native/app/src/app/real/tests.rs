//! The same list on a real Voxly server.
//!
//! `node apps/native/lab/rail.mjs` starts one and runs this.

use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{TestAppContext, VisualTestContext};
use parking_lot::Mutex;
use voxly_client::{ClientCommand, address::Address};
use voxly_platform::activity::Activity;

use super::{everything, title};
use crate::entry::tests::{Computer, choose, go_to, key, nodes, press, shows, wait_for};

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

/// Asks the script for something only it can do.
fn lab(what: &str) -> String {
    let helper = std::env::var("VOXLY_LAB_HELPER").expect("run lab/rail.mjs");
    let mut asked = TcpStream::connect(helper).unwrap();
    write!(asked, "GET /{what} HTTP/1.0\r\n\r\n").unwrap();
    let mut answer = String::new();
    asked.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    assert!(head.contains(" 200 "), "{what}: {head}");
    body.to_owned()
}

/// How long it takes until it is so.
#[track_caller]
fn until(
    cx: &mut VisualTestContext,
    what: &str,
    is_so: impl Fn(&mut VisualTestContext) -> bool,
) -> Duration {
    let start = Instant::now();
    while !is_so(cx) {
        assert!(start.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
    start.elapsed()
}

/// The names in the channel rail, from the top.
fn rows(cx: &mut VisualTestContext) -> Vec<String> {
    cx.run_until_parked();
    let tree = everything(cx);
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let mut rows = Vec::new();
    fn walk(tree: &serde_json::Value, id: &str, rows: &mut Vec<String>) {
        let node = &tree["nodes"][id];
        if node["aria"]["role"] == "Button" {
            rows.push(node["aria"]["label"].as_str().unwrap_or_default().into());
        }
        for child in node["children"].as_array().into_iter().flatten() {
            walk(tree, child.as_str().unwrap_or_default(), rows);
        }
    }
    let root = tree["root"].as_str().unwrap_or_default().to_owned();
    walk(&tree, &root, &mut rows);
    rows
}

#[gpui::test]
#[ignore = "needs lab/rail.mjs"]
fn the_list_stays_right_against_a_real_server(cx: &mut TestAppContext) {
    let written = Written::default();
    let mut log = env_logger::Builder::new();
    log.filter_level(log::LevelFilter::Trace);
    log.target(env_logger::Target::Pipe(Box::new(written.clone())));
    voxly_client::start_log(log);

    let computer = Computer::new();
    let base = std::env::var("VOXLY_LAB").expect("run lab/rail.mjs");
    let address = Address::typed(&base).unwrap();
    computer.saved().remember(&address, "Lab").unwrap();
    lab("enter-hidden");
    let ids = lab("hidden-ids");
    let mut hidden: Vec<&str> = ids.split(' ').collect();
    hidden.extend(["hidden-vault", "hidden-notes", "Ferhunde"]);

    let (voxly, cx) = computer.open(None, cx);
    press(cx, "Launch Lab");
    wait_for(cx, "Link code");
    go_to(cx, "Link code");
    cx.simulate_input(&lab("code"));
    key(cx, "enter");
    lab("approve");
    until(cx, "signed in", |cx| shows(cx, "general"));
    println!("✓ signed in: {:?}", rows(cx));

    let nothing_hidden = |cx: &mut VisualTestContext| {
        let all = everything(cx);
        for name in hidden.iter().filter(|name| **name != "Ferhunde") {
            assert!(!all.contains(name), "“{name}” is there: {all}");
        }
        // They are in the Server, and in a channel that the member cannot see. So they are
        // among the members, and nowhere else.
        let nodes = nodes(cx).into_iter();
        let labels = nodes.map(|aria| aria["label"].as_str().unwrap_or_default().to_owned());
        let theirs: Vec<_> = labels.filter(|label| label.contains("Ferhunde")).collect();
        assert!(theirs.len() <= 1, "{theirs:?}");
        assert!(theirs.iter().all(|label| label == "Ferhunde, Online"));
    };
    nothing_hidden(cx);

    let row = |name: &'static str| {
        move |cx: &mut VisualTestContext| rows(cx).iter().any(|row| row == name)
    };
    let gone =
        |name: &'static str| move |cx: &mut VisualTestContext| !everything(cx).contains(name);
    let place = |cx: &mut VisualTestContext, name: &str| {
        let rows = rows(cx);
        let found = rows.iter().position(|row| row == name);
        found.unwrap_or_else(|| panic!("no “{name}” in {rows:?}"))
    };
    let change =
        |cx: &mut VisualTestContext, what: &str, is_so: &dyn Fn(&mut VisualTestContext) -> bool| {
            lab(what);
            let took = until(cx, what, is_so);
            assert!(took < Duration::from_secs(1), "{what} took {took:?}");
            nothing_hidden(cx);
            println!("✓ {what} shows after {} ms", took.as_millis());
        };
    change(cx, "create-channel", &row("fresh"));
    press(cx, "fresh");
    change(cx, "rename-channel", &row("renamed"));
    assert_eq!(title(cx), "renamed");
    change(cx, "create-category", &row("Collapse Games"));
    change(cx, "rename-category", &row("Collapse Play"));
    assert!(place(cx, "renamed") < place(cx, "Collapse Play"));
    change(cx, "move-channel", &|cx| {
        let rows = rows(cx);
        let at = |name| rows.iter().position(|row| row == name);
        at("Collapse Play") < at("renamed") && at("renamed") < at("general")
    });
    change(cx, "delete-category", &gone("Play"));
    assert_eq!(title(cx), "renamed");
    change(cx, "delete-channel", &gone("renamed"));
    assert_eq!(title(cx), "general");

    // Who is here, and how. None of it is asked for by opening anything.
    let says = |text: &'static str| move |cx: &mut VisualTestContext| shows(cx, text);
    change(cx, "come-online", &says("Şule, Online"));
    change(cx, "be-busy", &says("Şule, Do Not Disturb"));
    change(cx, "rename-member", &says("Selin, Do Not Disturb"));
    change(cx, "create-role", &|cx| {
        cx.run_until_parked();
        voxly.read_with(cx, |voxly, _| {
            let roster = voxly.workspace.roster();
            let mut roles = roster.into_iter().flat_map(|roster| roster.roles());
            roles.any(|role| role.name.as_deref() == Some("Guides"))
        })
    });
    change(cx, "give-role", &says("Guides — 1"));
    assert!(shows(cx, "Selin, Do Not Disturb"));
    change(cx, "go-offline", &says("Selin, Offline"));
    assert!(!shows(cx, "Guides — "));

    // The card is this Server's, and its Servers are those both are in.
    press(cx, "Selin, Offline");
    until(cx, "their profile", says("Account nickname: Şule"));
    assert!(shows(cx, "Mutual servers (1)") && shows(cx, "Guides"));
    key(cx, "escape");

    // A locked computer is Idle at once, and still is after a new connection.
    assert_eq!(lab("native-status"), "online");
    let does = |cx: &mut VisualTestContext, what| {
        voxly.read_with(cx, |voxly, _| voxly.send(ClientCommand::Activity(what)));
    };
    does(cx, Activity::Locked);
    until(cx, "Idle", says("Native, Idle"));
    until(cx, "others are told", |_| lab("native-status") == "idle");
    lab("cut");
    until(cx, "a new connection", |_| lab("connections") == "1");
    until(cx, "others are told again", |_| {
        lab("native-status") == "idle"
    });
    does(cx, Activity::Input);
    until(cx, "Online", says("Native, Online"));
    until(cx, "others are told", |_| lab("native-status") == "online");

    // Invisible is their own to see.
    press(cx, "Native account menu");
    press(cx, "Online");
    for _ in 0..3 {
        key(cx, "down");
    }
    key(cx, "right");
    choose(cx, "Forever");
    until(cx, "Invisible", says("Native, Invisible"));
    assert_eq!(lab("native-status"), "offline");
    println!("✓ people, a profile, Idle and Invisible");

    // Losing a channel, and what is held for it.
    change(cx, "create-diary", &row("diary, Private channel"));
    let diary = lab("diary-id");
    press(cx, "diary, Private channel");
    assert_eq!(title(cx), "diary");
    voxly.read_with(cx, |voxly, _| {
        assert!(voxly.workspace.any_room(&diary).is_some())
    });
    change(cx, "hide-diary", &gone("diary"));
    assert_eq!(title(cx), "general");
    voxly.read_with(cx, |voxly, _| {
        assert!(voxly.workspace.any_room(&diary).is_none());
        assert!(voxly.workspace.people(&diary).is_empty());
        for id in ids.split(' ') {
            assert!(voxly.workspace.any_room(id).is_none());
            assert!(voxly.workspace.people(id).is_empty());
            assert!(voxly.workspace.call_start(id).is_none());
        }
    });

    // Losing a Server.
    press(cx, "Club");
    lab("list-club-room");
    let refused = "backstage, Private channel, You don't have access to join this channel.";
    until(cx, "a Listed channel", row(refused));
    let club = lab("club-id");
    change(cx, "kick-from-club", &gone("Club"));
    assert_eq!(title(cx), "general");
    let all = everything(cx);
    assert!(!all.contains("backstage") && !all.contains(&club), "{all}");

    // An answer that comes after the member left the Server, and after they lost it.
    lab("return-to-club");
    until(cx, "the Club again", row("Club"));
    until(cx, "its list", |cx| {
        voxly.read_with(cx, |voxly, _| voxly.workspace.is_loaded())
    });
    std::thread::sleep(Duration::from_secs(11));
    lab("hold");
    press(cx, "Club");
    lab("held");
    press(cx, "Friends");
    change(cx, "kick-from-club", &gone("Club"));
    let before = everything(cx);
    lab("release");
    assert_eq!(everything(cx), before, "a late answer changed something");
    println!("✓ a late answer changes nothing");

    // The server goes away, and comes back with something changed.
    assert_eq!(lab("connections"), "1");
    lab("down");
    until(cx, "reconnecting", |cx| shows(cx, "Reconnecting"));
    let dialog = |cx: &mut VisualTestContext| nodes(cx).iter().any(|it| it["role"] == "Dialog");
    assert!(!dialog(cx), "covered at once");
    let covered = until(cx, "the overlay", dialog);
    println!(
        "✓ reconnecting, and covered {} ms later",
        covered.as_millis()
    );
    lab("up-changed");
    until(cx, "the list again", row("while-away"));
    until(cx, "the end of it", |cx| !shows(cx, "Reconnecting"));
    assert_eq!(title(cx), "while-away");
    // Were there a second one, it would have come by now.
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(lab("connections"), "1");
    nothing_hidden(cx);
    println!("✓ back with a fresh list, over one connection");

    let log = String::from_utf8(written.0.lock().clone()).unwrap();
    assert!(log.lines().count() > 20, "nothing was logged");
    let names = [
        "diary",
        "backstage",
        "Friends",
        "Club",
        "general",
        "Şule",
        "Selin",
        "Guides",
        &diary,
    ];
    for name in hidden.iter().chain(&names) {
        let line = log.lines().find(|line| line.contains(name));
        assert!(line.is_none(), "“{name}” is in the log: {line:?}");
    }
    println!("✓ no name in {} lines of the log", log.lines().count());
}
