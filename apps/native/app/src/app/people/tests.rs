//! Who is in a Server, what there is to know of them, and the member's own card.

use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext, prelude::*};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use voxly_client::ClientCommand;
use voxly_platform::activity::Activity;

use super::{super::Voxly, everything, named, wait_until_gone};
use crate::entry::tests::{
    Computer, choose, focused, go_to, key, nodes, press, shows,
    support::{Instead, channels, http, in_voice, me, person, role, room, with},
    wait_for,
};
use crate::parts::{layers, people::Whose};
use crate::settings::look;

const PROFILE_OF_ADA: &str = "GET /api/servers/a/members/ada/profile";

/// Two Servers. In the first Ada is online, Bo offline, and there is a Music bot.
fn computer() -> Computer {
    let computer = Computer::new();
    let server = &computer.server;
    let rooms = [
        room("a", "general", "text", 0),
        room("a", "lobby", "voice", 1),
    ];
    server.set_channels("a", "Friends", channels(&rooms, &[]));
    server.set_channels("b", "Club", channels(&[room("b", "news", "text", 0)], &[]));
    let bot = with(person("music"), json!({ "isBot": true }));
    let ada = with(
        person("ada"),
        json!({ "role": "owner", "mentionCode": "0042", "roleIds": ["guides"] }),
    );
    let deniz = with(me(), json!({ "mentionCode": "4821" }));
    let everybody = [ada.clone(), person("bo"), deniz.clone(), bot.clone()];
    server.set_people("a", &everybody, &[ada, deniz, bot]);
    server.set_roles("a", &[role("a", "guides", 1)]);
    server.set_people("b", &[me(), person("cy")], &[me()]);
    server.set_profile("a", "ada", &[("a", "Friends"), ("b", "Club")]);
    computer.sign_in();
    let mut saved = computer.saved();
    saved.remember(&server.at(), "One").unwrap();
    saved.signed_in(&server.at()).unwrap();
    computer
}

fn open<'a>(computer: &Computer, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    let (_, cx) = computer.open(None, cx);
    wait_for(cx, "BO, Offline");
    cx
}

/// For so long that the window says so.
fn lose_the_connection(computer: &Computer, cx: &mut VisualTestContext) {
    let refusal = http(503, "", &json!({}));
    for _ in 0..20 {
        let socket = "GET /socket.io/?EIO=4&transport=websocket";
        let refusal = Instead::Say(refusal.clone());
        computer.server.instead(socket, refusal);
    }
    computer.server.close_sockets();
    wait_for(cx, "Restoring your connection…");
}

fn news(user: Value) -> Value {
    json!({ "serverId": "a", "user": user })
}

fn dialogs(cx: &mut VisualTestContext) -> Vec<String> {
    let nodes = nodes(cx).into_iter();
    let open = nodes.filter(|aria| aria["role"] == "Dialog");
    open.map(|aria| aria["label"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// Types over whatever the field holds.
fn write(cx: &mut VisualTestContext, field: &str, text: &str) {
    go_to(cx, field);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    cx.simulate_input(text);
}

#[gpui::test]
fn the_list_follows_what_changes_elsewhere(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    let server = &computer.server;
    assert!(shows(cx, "ADA, Online, Server owner"));
    assert!(shows(cx, "MUSIC, Online, Bot"));
    // The Bot is among them and counts for nobody.
    assert!(shows(cx, "2 online"));
    assert_eq!(named(cx, "Online, 2")["role"], "Heading");
    assert_eq!(named(cx, "Offline, 1")["role"], "Heading");

    let busy = json!({ "serverId": "a", "userId": "ada", "status": "dnd" });
    server.send("presence:serverStatus", busy);
    wait_for(cx, "ADA, Do Not Disturb");
    // A nickname says nothing of anybody's presence.
    let bob = with(person("bo"), json!({ "nickname": "Bob" }));
    server.send("server:memberUpdated", news(bob.clone()));
    wait_for(cx, "Bob, Offline");
    server.set_roles(
        "a",
        &[with(role("a", "guides", 1), json!({ "separate": true }))],
    );
    server.send("server:rolesChanged", json!({ "serverId": "a" }));
    wait_for(cx, "GUIDES — 1");
    server.send("presence:serverOnline", news(bob));
    wait_for(cx, "Bob, Online");
    assert!(shows(cx, "3 online") && !shows(cx, "Offline"));
}

#[gpui::test]
fn the_search_finds_members_and_says_when_there_are_none(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    go_to(cx, "Search members");
    cx.simulate_input("bo");
    assert!(shows(cx, "BO, Offline") && !shows(cx, "ADA, Online"));
    cx.simulate_input("x");
    assert!(shows(cx, "No members match your search."));
}

#[gpui::test]
fn a_status_is_picked_in_the_members_own_card(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "Deniz account menu");
    press(cx, "Online");
    assert_eq!(focused(cx), "Online");
    choose_more(cx, "Do Not Disturb", "For 1 hour");
    wait_for(cx, "Deniz, Do Not Disturb");
    let sent = json!({ "status": "dnd", "duration": { "mode": "timed", "durationMinutes": 60 } });
    assert_eq!(computer.server.heard("presence:setChoice"), [sent]);
    // It went with its card, and the chip has the focus.
    assert!(dialogs(cx).is_empty());
    assert_eq!(focused(cx), "Deniz account menu");
    let chip = named(cx, "Deniz account menu");
    assert_eq!(chip["description"], "Do Not Disturb");
}

/// A row of a menu that opens more, and one of those.
fn choose_more(cx: &mut VisualTestContext, row: &str, then: &str) {
    for _ in 0..10 {
        if focused(cx) == row {
            break;
        }
        key(cx, "down");
    }
    assert_eq!(focused(cx), row);
    key(cx, "right");
    choose(cx, then);
}

#[gpui::test]
fn invisible_shows_only_on_the_members_own_row_and_avatar(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    let picked = json!({ "status": "invisible", "until": null });
    computer.server.send("presence:choice", picked);
    wait_for(cx, "Deniz, Invisible");
    let gone = json!({ "serverId": "a", "userId": "u" });
    computer.server.send("presence:serverOffline", gone);
    wait_for(cx, "1 online");
    let invisible = nodes(cx).into_iter().filter(|aria| {
        let of = |what: &str| aria[what].as_str().unwrap_or_default().to_owned();
        of("label").contains("Invisible") || of("description").contains("Invisible")
    });
    let invisible: Vec<_> = invisible
        .map(|aria| aria["label"].as_str().unwrap_or_default().to_owned())
        .collect();
    let mut invisible = invisible;
    invisible.sort();
    assert_eq!(invisible, ["Deniz account menu", "Deniz, Invisible"]);
}

#[gpui::test]
fn a_profile_shows_who_somebody_is_and_the_servers_both_are_in(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "ADA, Online, Server owner");
    assert_eq!(dialogs(cx), ["ADA"]);
    // What the window knows is there without an answer.
    assert!(shows(cx, "#0042") && shows(cx, "GUIDES"));
    wait_for(cx, "Mutual servers (2)");
    assert!(shows(cx, "Account nickname: account ada"));
    assert!(shows(cx, "March 5, 2026"));
    let chip = |cx: &mut VisualTestContext, name: &str, role: &str| {
        let nodes = nodes(cx).into_iter();
        let mut found = nodes.filter(|aria| aria["label"] == name && aria["role"] == role);
        found.next().is_some()
    };
    // The one that is open leads nowhere.
    assert!(chip(cx, "Friends", "Label"));

    // A new name shows while it is open.
    let zoe = json!({ "nickname": "Zoe", "role": "owner", "mentionCode": "0042" });
    let zoe = with(person("ada"), zoe);
    computer.server.send("server:memberUpdated", news(zoe));
    wait_for(cx, "Zoe, Online");
    assert_eq!(dialogs(cx), ["Zoe"]);

    press(cx, "Club");
    assert!(dialogs(cx).is_empty());
    wait_for(cx, "CY, Offline");
    assert_eq!(super::title(cx), "NEWS");
    assert_eq!(computer.server.times_asked(PROFILE_OF_ADA), 1);
}

#[gpui::test]
fn a_profile_that_did_not_load_can_be_asked_for_again(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    let refusal = || Instead::Say(http(503, "", &json!({})));
    computer.server.instead(PROFILE_OF_ADA, refusal());
    press(cx, "ADA, Online, Server owner");
    wait_for(cx, "Could not load. Try again");
    // Nothing else is known, and what is known stays.
    assert!(!shows(cx, "Mutual servers") && shows(cx, "#0042"));
    computer.server.instead(PROFILE_OF_ADA, refusal());
    press(cx, "Could not load. Try again");
    wait_for(cx, "Could not load. Try again");
    press(cx, "Could not load. Try again");
    assert!(!dialogs(cx).is_empty());
    wait_for(cx, "Mutual servers (2)");
    assert_eq!(dialogs(cx), ["ADA"]);
    key(cx, "escape");
    assert!(dialogs(cx).is_empty());
    assert_eq!(focused(cx), "ADA, Online, Server owner");
}

#[gpui::test]
fn somebody_who_left_meanwhile_is_a_former_member(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    // The mock server has no profile of Bo, as if they had just left.
    press(cx, "BO, Offline");
    wait_for(cx, "Former member");
    assert_eq!(dialogs(cx), ["BO"]);
    assert!(!shows(cx, "Member since") && !shows(cx, "Could not load"));
}

#[gpui::test]
fn a_profile_goes_with_its_server_and_on_the_way_home(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "ADA, Online, Server owner");
    wait_for(cx, "Mutual servers (2)");
    computer.server.remove_server("a");
    let kicked = json!({ "serverId": "a", "reason": "kicked" });
    computer.server.send("server:accessRevoked", kicked);
    wait_for(cx, "CY, Offline");
    assert!(dialogs(cx).is_empty());
    let all = everything(cx).to_lowercase();
    assert!(!all.contains("ada") && !all.contains("0042"), "{all}");
}

#[gpui::test]
fn a_name_in_a_voice_channel_opens_the_same_card(cx: &mut TestAppContext) {
    let computer = computer();
    computer.server.set_voice("lobby", &[in_voice("ada")], None);
    let (_, cx) = computer.open(None, cx);
    wait_for(cx, "BO, Offline");
    press(cx, "ADA");
    wait_for(cx, "Mutual servers (2)");
    assert_eq!(dialogs(cx), ["ADA"]);
}

#[gpui::test]
fn unsaved_nicknames_refuse_every_way_out(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Nickname on Club");
    assert_eq!(dialogs(cx), ["Profile"]);
    let blocked = "Save or reset your changes before closing.";
    write(cx, "Nickname on Friends", "Denizhan");
    assert!(shows(cx, "Profile preview, Denizhan, Online"));

    // By the keyboard, the button and a press beside it.
    key(cx, "escape");
    wait_for(cx, blocked);
    press(cx, "Close");
    assert_eq!(dialogs(cx), ["Profile"]);
    cx.simulate_click(gpui::point(gpui::px(8.), gpui::px(8.)), Default::default());
    assert_eq!(dialogs(cx), ["Profile"]);

    // Reset is a way out.
    press(cx, "Reset");
    assert!(!shows(cx, blocked) && shows(cx, "Profile preview, Deniz, Online"));

    // One Server takes it and one does not, which stays to be tried again.
    let route = "PATCH /api/servers/b/members/u/nickname";
    let broken = http(500, "", &json!({ "error": "internal_error" }));
    computer.server.instead(route, Instead::Say(broken));
    write(cx, "Nickname on Friends", "Denizhan");
    write(cx, "Nickname on Club", "Den");
    press(cx, "Save changes");
    wait_for(cx, "Nickname could not be updated.");
    key(cx, "escape");
    wait_for(cx, blocked);
    let asked = |route| computer.server.times_asked(route);
    press(cx, "Save changes");
    wait_until_gone(cx, "Reset");
    assert_eq!(asked("PATCH /api/servers/a/members/u/nickname"), 1);
    assert_eq!(asked(route), 2);
    key(cx, "escape");
    assert!(dialogs(cx).is_empty());
    wait_for(cx, "Denizhan account menu");
    assert_eq!(focused(cx), "Denizhan account menu");
}

#[gpui::test]
fn nothing_gets_out_while_nicknames_are_being_saved(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Nickname on Friends");
    // Too short for a nickname.
    write(cx, "Nickname on Friends", "D");
    assert!(shows(cx, "Use between 2 and 32 characters."));
    key(cx, "enter");
    let route = "PATCH /api/servers/a/members/u/nickname";
    assert_eq!(computer.server.times_asked(route), 0);

    let (go, wait) = oneshot::channel();
    computer.server.instead(route, Instead::Wait(wait));
    write(cx, "Nickname on Friends", "Denizhan");
    key(cx, "enter");
    for _ in 0..500 {
        if computer.server.times_asked(route) == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    key(cx, "escape");
    assert_eq!(dialogs(cx), ["Profile"]);
    go.send(()).unwrap();
    wait_for(cx, "Denizhan, Online");
    wait_until_gone(cx, "Reset");
    key(cx, "escape");
    assert!(dialogs(cx).is_empty());
}

#[gpui::test]
fn servers_that_did_not_load_can_be_asked_for_again(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    let refusal = http(503, "", &json!({}));
    computer
        .server
        .instead("GET /api/servers", Instead::Say(refusal));
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Your servers could not be loaded.");
    press(cx, "Try again");
    wait_for(cx, "Nickname on Friends");
    // One that the member loses while it is open goes from it.
    computer.server.remove_server("b");
    let gone = json!({ "serverId": "b" });
    computer.server.send("server:deleted", gone);
    wait_until_gone(cx, "Nickname on Club");
    assert!(!everything(cx).contains("Club"));
}

/// Settings and the Owner panel are on the web until the desktop has its own.
#[gpui::test]
fn what_is_only_on_the_web_opens_there(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "Deniz account menu");
    assert!(!shows(cx, "Owner panel"));
    press(cx, "Settings");
    let address = format!("{}/app", computer.server.at().origin());
    assert_eq!(cx.opened_url(), Some(address));
    press(cx, "Deniz account menu");
    press(cx, "Copy mention code");
    assert!(shows(cx, "Copy mention code"));
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("#4821"));
}

#[gpui::test]
fn using_the_window_ends_idle(cx: &mut TestAppContext) {
    let computer = computer();
    let (voxly, cx) = computer.open(None, cx);
    wait_for(cx, "BO, Offline");
    // As if nobody had been here for long.
    voxly.read_with(cx, |voxly, _| {
        voxly.send(ClientCommand::Activity(Activity::Locked));
    });
    wait_for(cx, "Deniz, Idle");
    key(cx, "tab");
    wait_for(cx, "Deniz, Online");
    let told = computer.server.heard("presence:setStatus");
    assert_eq!(told, ["idle", "online"]);
}

/// Home is always open, from the overlay of a lost connection too.
#[gpui::test]
fn unsaved_nicknames_wait_for_the_way_back_from_home(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Nickname on Friends");
    write(cx, "Nickname on Friends", "Denizhan");
    lose_the_connection(&computer, cx);
    press(cx, "Home");
    assert!(shows(cx, "Installation address") && dialogs(cx).is_empty());
    press(cx, "Back to One");
    assert!(dialogs(cx).contains(&"Profile".to_owned()));
    assert!(shows(cx, "Profile preview, Denizhan, Online"));
}

/// Going to another Installation and closing the window would lose them.
#[gpui::test]
fn unsaved_nicknames_are_not_lost_without_asking(cx: &mut TestAppContext) {
    let (computer, other) = (computer(), Computer::new());
    let cx = open(&computer, cx);
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Nickname on Friends");
    write(cx, "Nickname on Friends", "Denizhan");
    assert!(!cx.simulate_close());
    wait_for(cx, "Save or reset your changes before closing.");

    lose_the_connection(&computer, cx);
    press(cx, "Home");
    write(
        cx,
        "Installation address",
        other.server.at().origin().as_str(),
    );
    press(cx, "Connect");
    let question = "Careful, you have unsaved changes!";
    assert_eq!(dialogs(cx), [question]);
    press(cx, "Cancel");
    assert!(!cx.simulate_close());
    assert_eq!(dialogs(cx), [question]);
    press(cx, "Cancel");

    // They are still there, until the member lets go of them.
    press(cx, "Back to One");
    assert!(shows(cx, "Profile preview, Denizhan, Online"));
    press(cx, "Home");
    press(cx, "Connect");
    press(cx, "Discard changes");
    wait_for(cx, "Sign in to the Voxly desktop app");
    assert!(cx.simulate_close());
}

#[gpui::test]
fn nicknames_saved_meanwhile_leave_home_alone(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Nickname on Friends");
    let route = "PATCH /api/servers/a/members/u/nickname";
    let (go, wait) = oneshot::channel();
    computer.server.instead(route, Instead::Wait(wait));
    write(cx, "Nickname on Friends", "Denizhan");
    key(cx, "enter");
    lose_the_connection(&computer, cx);
    press(cx, "Home");
    write(cx, "Installation address", "chat");
    go.send(()).unwrap();
    for _ in 0..30 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(focused(cx), "Installation address");
    assert!(cx.simulate_close());
    press(cx, "Back to One");
    assert!(!dialogs(cx).contains(&"Profile".to_owned()));
}

#[gpui::test]
fn a_profile_names_no_server_the_member_has_lost(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "ADA, Online, Server owner");
    wait_for(cx, "Mutual servers (2)");
    computer.server.remove_server("b");
    let lost = json!({ "serverId": "b", "reason": "kicked" });
    computer.server.send("server:accessRevoked", lost);
    wait_for(cx, "Mutual servers (1)");
}

#[gpui::test]
fn the_card_of_an_account_goes_when_that_is_deleted(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    press(cx, "BO, Offline");
    assert_eq!(dialogs(cx), ["BO"]);
    let left = [person("ada"), me()];
    computer.server.set_people("a", &left, &left);
    let gone = json!({ "serverId": "a", "userId": "bo" });
    computer.server.send("server:memberDeleted", gone);
    wait_until_gone(cx, "BO");
    assert!(dialogs(cx).is_empty());
}

#[gpui::test]
fn a_status_that_did_not_get_through_is_told(cx: &mut TestAppContext) {
    let computer = computer();
    let cx = open(&computer, cx);
    computer.server.fall_silent(true);
    press(cx, "Deniz account menu");
    press(cx, "Online");
    choose_more(cx, "Do Not Disturb", "Forever");
    computer.server.close_sockets();
    wait_for(cx, "Your Status could not be changed. Try again.");
}

/// Nothing is left of a deleted Account, and nobody reads the name it had.
#[gpui::test]
fn a_deleted_account_opens_nothing(cx: &mut TestAppContext) {
    struct Mentioned(gpui::Entity<Voxly>);
    impl gpui::Render for Mentioned {
        fn render(
            &mut self,
            window: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let gone = self.0.update(cx, |voxly, cx| {
                let name = "Deleted account".into();
                let gone =
                    voxly.opens_profile(look(cx), "message", Whose::Deleted, name, window, cx);
                gone.child("Deleted account").into_any_element()
            });
            layers::root(gone, window, cx)
        }
    }
    let computer = computer();
    let (voxly, cx) = computer.open(None, cx);
    wait_for(cx, "BO, Offline");
    let window = cx.add_window(|_, _| Mentioned(voxly));
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_accessibility_activation();
    let gone = named(&mut cx, "Deleted account");
    assert_eq!(gone["role"], "Label");
    // Neither the keyboard nor the mouse gets anything of it.
    key(&mut cx, "tab");
    assert_eq!(focused(&mut cx), "");
    cx.simulate_click(gpui::point(gpui::px(20.), gpui::px(8.)), Default::default());
    assert!(dialogs(&mut cx).is_empty());
}
