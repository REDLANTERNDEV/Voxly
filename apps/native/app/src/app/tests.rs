//! The rails, the page and the overlay in a real window, against the mock server.

#[path = "around/tests.rs"]
mod around;
#[path = "people/tests.rs"]
mod people;
#[path = "real/tests.rs"]
mod real;
#[path = "shortcuts/tests.rs"]
mod shortcuts;
#[path = "sound/tests.rs"]
mod sound;
#[path = "updates/tests.rs"]
mod updates;

use std::time::Duration;

use gpui::{
    Entity, MouseButton, NavigationDirection, TestAppContext, VisualTestContext, point, px,
};
use serde_json::{Value, json};
use voxly_client::{ClientEvent, OwnVoice};
use voxly_media::devices::Unheard;

use super::Voxly;
use crate::entry::tests::{
    Computer, SIGNED_IN, ask_to_sign_out, choose, focused, go_to, key, nodes, press, shows,
    sign_in_with_code,
    support::{Instead, channels, http, in_voice, room, with},
    wait_for,
};
use crate::settings;

/// Two Servers, in the first of which there is something of everything.
fn computer() -> Computer {
    let computer = Computer::new();
    let games = json!({ "id": "games", "serverId": "a", "name": "Games", "position": 1 });
    let private = json!({ "isPrivate": true });
    let listed = json!({ "isPrivate": true, "listed": true, "canEnter": false });
    let rooms = [
        room("a", "general", "text", 0),
        room("a", "lobby", "voice", 1),
        with(room("a", "closed", "voice", 2), listed),
        with(room("a", "diary", "text", 3), private),
        with(
            room("a", "chess", "text", 4),
            json!({ "categoryId": "games" }),
        ),
    ];
    let server = &computer.server;
    server.set_channels("a", "Friends", channels(&rooms, &[games]));
    server.set_voice("closed", &[in_voice("ada")], None);
    server.set_channels("b", "Club", channels(&[room("b", "news", "text", 0)], &[]));
    computer.sign_in();
    let mut saved = computer.saved();
    saved.remember(&server.at(), "One").unwrap();
    saved.signed_in(&server.at()).unwrap();
    computer
}

fn open<'a>(
    computer: &Computer,
    cx: &'a mut TestAppContext,
) -> (Entity<Voxly>, &'a mut VisualTestContext) {
    let (voxly, cx) = computer.open(None, cx);
    wait_for(cx, "GENERAL");
    wait_for(cx, "ADA");
    (voxly, cx)
}

/// The channel that is open, as its title says.
fn title(cx: &mut VisualTestContext) -> String {
    let titles = nodes(cx).into_iter();
    let mut titles = titles.filter(|aria| aria["role"] == "Heading" && aria["level"] == 1);
    let title = titles.next().unwrap_or_default();
    title["label"].as_str().unwrap_or_default().to_owned()
}

fn named(cx: &mut VisualTestContext, label: &str) -> Value {
    let mut nodes = nodes(cx).into_iter();
    nodes
        .find(|aria| aria["label"] == label)
        .unwrap_or_else(|| panic!("no “{label}”"))
}

/// Everything a screen reader could find, with the IDs.
fn everything(cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    cx.update(|window, _| window.debug_a11y_tree_json().unwrap())
}

#[track_caller]
fn wait_until_gone(cx: &mut VisualTestContext, text: &str) {
    for _ in 0..500 {
        if !shows(cx, text) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("“{text}” stayed");
}

/// The program, its own runtime and the seconds go on until then.
#[track_caller]
fn until(cx: &mut VisualTestContext, done: impl Fn(&mut VisualTestContext) -> bool) {
    for _ in 0..500 {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        cx.executor().advance_clock(Duration::from_millis(100));
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("it never happened");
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

#[gpui::test]
fn the_rails_can_be_used_by_the_keyboard_alone(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    assert_eq!(title(cx), "GENERAL");
    assert_eq!(named(cx, "Friends, people in voice")["role"], "Button");
    for heading in ["Text channels", "Voice channels"] {
        assert_eq!(named(cx, heading)["role"], "Heading");
    }

    press(cx, "DIARY, Private channel");
    assert_eq!(title(cx), "DIARY");
    press(cx, "CHESS");
    press(cx, "Collapse Games");
    let rows = nodes(cx)
        .into_iter()
        .filter(|aria| aria["label"] == "CHESS");
    assert!(rows.into_iter().all(|aria| aria["role"] != "Button"));
    assert_eq!(focused(cx), "Expand Games");
    key(cx, "enter");

    press(cx, "Club");
    assert_eq!(title(cx), "NEWS");
    assert!(!shows(cx, "Games"));
    press(cx, "Friends, people in voice");
    assert_eq!(title(cx), "CHESS");
}

#[gpui::test]
fn a_listed_channel_shows_who_is_there_and_does_not_open(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    let name = "CLOSED, Private channel, You don't have access to join this channel.";
    assert_eq!(named(cx, name)["role"], "Button");
    assert!(shows(cx, "ADA"));
    for _ in 0..40 {
        cx.simulate_keystrokes("tab");
        assert_ne!(focused(cx), name);
    }
    assert_eq!(computer.server.times_heard("voice:join"), 0);
}

#[gpui::test]
fn what_the_member_may_no_longer_see_is_nowhere(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    press(cx, "DIARY, Private channel");
    assert!(everything(cx).contains("diary"));

    let rooms = [room("a", "general", "text", 0)];
    let server = &computer.server;
    server.set_channels("a", "Friends", channels(&rooms, &[]));
    server.send("server:roomsChanged", json!({ "serverId": "a" }));
    wait_until_gone(cx, "DIARY");
    assert_eq!(title(cx), "GENERAL");
    let all = everything(cx).to_lowercase();
    for gone in [
        "diary",
        "closed",
        "chess",
        "games",
        "ada",
        "people in voice",
    ] {
        assert!(!all.contains(gone), "{gone} is still there: {all}");
    }

    // And with a Server goes all of it.
    server.remove_server("a");
    server.send(
        "server:accessRevoked",
        json!({ "serverId": "a", "reason": "kicked" }),
    );
    wait_until_gone(cx, "Friends");
    assert_eq!(title(cx), "NEWS");
    assert!(!everything(cx).to_lowercase().contains("general"));
    server.remove_server("b");
    server.send("server:deleted", json!({ "serverId": "b" }));
    wait_for(cx, "You're not in any server yet.");
}

#[gpui::test]
fn the_side_buttons_of_the_mouse_go_back_and_forward(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    press(cx, "CHESS");
    press(cx, "Club");
    let turn = |cx: &mut VisualTestContext, way| {
        let button = MouseButton::Navigate(way);
        let at = point(px(600.), px(400.));
        cx.simulate_mouse_down(at, button, Default::default());
        cx.simulate_mouse_up(at, button, Default::default());
    };
    turn(cx, NavigationDirection::Back);
    assert_eq!(title(cx), "CHESS");
    turn(cx, NavigationDirection::Back);
    assert_eq!(title(cx), "GENERAL");
    turn(cx, NavigationDirection::Back);
    assert_eq!(title(cx), "GENERAL");
    turn(cx, NavigationDirection::Forward);
    assert_eq!(title(cx), "CHESS");
    // Not behind a question.
    ask_to_sign_out(cx);
    turn(cx, NavigationDirection::Forward);
    key(cx, "escape");
    assert_eq!(title(cx), "CHESS");
}

#[gpui::test]
fn a_server_out_of_reach_covers_the_window_until_it_answers(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    go_to(cx, "CHESS");
    let refusal = http(503, "", &json!({}));
    let socket = "GET /socket.io/?EIO=4&transport=websocket";
    // Half a second, one, two and four pass between these.
    for _ in 0..3 {
        computer
            .server
            .instead(socket, Instead::Say(refusal.clone()));
    }
    computer.server.close_sockets();
    wait_for(cx, "Reconnecting");
    assert!(
        !nodes(cx).iter().any(|aria| aria["role"] == "Dialog"),
        "too early"
    );
    wait_for(cx, "Restoring your connection…");
    let dialog = nodes(cx).into_iter().find(|aria| aria["role"] == "Dialog");
    assert_eq!(dialog.unwrap()["label"], "Reconnecting");
    assert_eq!(focused(cx), "Home");

    // Nothing gets behind it, except on the way Home.
    key(cx, "escape");
    key(cx, "tab");
    assert_eq!(focused(cx), "Home");
    key(cx, "enter");
    assert!(shows(cx, "Installation address") && !shows(cx, "Restoring"));
    press(cx, "Back to One");
    assert!(shows(cx, "Restoring your connection…"));

    wait_until_gone(cx, "Reconnecting");
    assert_eq!(title(cx), "GENERAL");
    assert_eq!(computer.server.sockets(), 1);
}

#[gpui::test]
fn the_next_start_opens_the_last_channel(cx: &mut TestAppContext) {
    let computer = computer();
    {
        let (voxly, cx) = open(&computer, cx);
        press(cx, "CHESS");
        voxly.read_with(cx, |voxly, _| voxly.workspace.settle());
    }
    let (_, cx) = open(&computer, cx);
    assert_eq!(title(cx), "CHESS");
}

#[gpui::test]
fn another_call_is_not_left_unasked(cx: &mut TestAppContext) {
    let computer = computer();
    let games = json!({ "id": "games", "serverId": "a", "name": "Games", "position": 1 });
    let rooms = |more: &[Value]| {
        let mut rooms = vec![
            room("a", "general", "text", 0),
            room("a", "lobby", "voice", 1),
        ];
        rooms.extend_from_slice(more);
        channels(&rooms, std::slice::from_ref(&games))
    };
    let den = room("a", "den", "voice", 2);
    computer.server.set_channels("a", "Friends", rooms(&[den]));
    let (voxly, cx) = computer.open(None, cx);
    wait_for(cx, "DEN");
    voxly.update(cx, |voxly, cx| {
        let joined = ClientEvent::Joined {
            room: "lobby".into(),
            voice: OwnVoice::default(),
        };
        voxly.workspace.hear(&joined);
        cx.notify();
    });
    press(cx, "DEN");
    assert!(shows(cx, "Switch voice rooms?"));
    assert!(shows(cx, "You are in LOBBY. Join DEN instead?"));
    assert_eq!(focused(cx), "Cancel");

    // Nothing may name a channel the member can no longer see.
    computer.server.set_channels("a", "Friends", rooms(&[]));
    let changed = json!({ "serverId": "a" });
    computer.server.send("server:roomsChanged", changed);
    wait_until_gone(cx, "DEN");
    assert!(!shows(cx, "Switch voice rooms?"));
    assert_eq!(computer.server.times_heard("voice:join"), 0);
}

/// In the voice channel “Lobby”, with whoever else is there.
fn join(computer: &Computer, others: &[Value], cx: &mut VisualTestContext) {
    press(cx, "LOBBY");
    wait_for(cx, "Leave");
    let mut there = vec![in_voice("u")];
    there.extend_from_slice(others);
    let mut snapshot = computer.server.set_voice("lobby", &there, None);
    snapshot["viewerInVoiceRoom"] = true.into();
    computer.server.send("voice:snapshot", snapshot);
}

#[gpui::test]
fn each_way_out_of_a_call_has_words_of_its_own(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    let forced = [
        ("joined_another_device", "Voice moved to your other device."),
        ("joined_another_room", "You joined another voice channel."),
        ("owner_disconnect", "You were disconnected from voice."),
        ("server_access_revoked", "Your access to this server ended."),
        (
            "room_access_revoked",
            "You no longer have access to that voice channel.",
        ),
        ("room_deleted", "That voice channel is gone."),
        ("server_deleted", "That voice channel is gone."),
        ("a_newer_reason", "That voice channel is gone."),
    ];
    for (reason, words) in forced {
        join(&computer, &[], cx);
        let left = json!({ "roomId": "lobby", "reason": reason });
        computer.server.send("voice:forceLeave", left);
        wait_for(cx, words);
        let said = nodes(cx).into_iter().find(|aria| {
            let label = aria["label"].as_str().unwrap_or_default();
            label.contains(words)
        });
        assert_eq!(said.unwrap()["label"], words);
        assert!(!shows(cx, "Leave"));
    }

    // Not let back in after a reconnect, in the member's language.
    join(&computer, &[], cx);
    cx.update(|_, cx| settings::choose_by_code("tr", cx));
    // What may pass is tried again, as on the web, and what will not ends the call.
    computer.server.refuse_to_let_in("visual_limit_reached");
    computer.server.close_sockets();
    wait_for(cx, "Ses bağlantısı geri yüklenemedi.");
    assert!(!shows(cx, "visual_limit") && !shows(cx, "voice:join"));
    assert!(shows(cx, "Ayrıl"));
    // The connection is there, and the call is not.
    let row = "Ses bağlantısı kurtarılıyor, LOBBY";
    wait_for(cx, row);
    computer.server.refuse_to_let_in("room_not_found");
    wait_for(cx, "Ses odasına katılınamadı.");
    assert!(!shows(cx, "Ayrıl") && !shows(cx, "room_not_found"));
}

#[gpui::test]
fn a_version_check_that_failed_is_tried_again_without_a_word(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    let busy = http(502, "", &json!({}));
    let server = &computer.server;
    server.instead("GET /api/config", Instead::Say(busy));
    let rooms = [room("a", "fresh", "text", 0)];
    server.set_channels("a", "Friends", channels(&rooms, &[]));
    server.close_sockets();
    for _ in 0..500 {
        assert!(!shows(cx, "502"), "{:#?}", nodes(cx));
        if shows(cx, "FRESH") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(shows(cx, "FRESH") && !shows(cx, "502"));
}

/// What `places.json` says, if there is one.
fn places(computer: &Computer) -> String {
    std::fs::read_to_string(computer.folder.file("places.json")).unwrap_or_default()
}

fn settle(voxly: &Entity<Voxly>, cx: &mut VisualTestContext) {
    voxly.read_with(cx, |voxly, _| voxly.workspace.settle());
}

#[gpui::test]
fn places_are_kept_for_remembered_addresses_only(cx: &mut TestAppContext) {
    let computer = computer();
    let host = computer.server.at().origin();
    computer.saved().forget(&computer.server.at()).unwrap();
    let (voxly, cx) = computer.open(None, cx);
    press(cx, "Remember installation");
    computer.connect(cx);
    wait_for(cx, "GENERAL");
    press(cx, "CHESS");
    settle(&voxly, cx);
    assert!(!places(&computer).contains(&host), "{}", places(&computer));

    // Remembered after all, it has what is known by now.
    press(cx, "Home");
    press(cx, "Remember installation");
    computer.connect(cx);
    wait_for(cx, SIGNED_IN);
    settle(&voxly, cx);
    assert!(places(&computer).contains("chess"));

    // Forgotten while it is open, nothing is written any more.
    press(cx, "Home");
    let more = format!("More for {}", computer.server.at().short());
    press(cx, &more);
    choose(cx, "Forget address");
    press(cx, "Forget address");
    assert!(!places(&computer).contains(&host), "{}", places(&computer));
    press(cx, &format!("Back to {}", computer.server.at().short()));
    press(cx, "GENERAL");
    settle(&voxly, cx);
    assert!(!places(&computer).contains(&host), "{}", places(&computer));
}

#[gpui::test]
fn places_go_with_the_session_and_not_with_the_connection(cx: &mut TestAppContext) {
    let computer = computer();
    let host = computer.server.at().origin();
    let route = "GET /api/servers";
    let (voxly, cx) = open(&computer, cx);
    press(cx, "CHESS");
    settle(&voxly, cx);
    let asked = computer.server.times_asked(route);
    computer.server.close_sockets();
    while computer.server.times_asked(route) == asked {
        std::thread::sleep(Duration::from_millis(10));
    }
    wait_for(cx, "GENERAL");
    assert!(places(&computer).contains("chess"));

    ask_to_sign_out(cx);
    press(cx, "Log Out");
    wait_for(cx, "Link code");
    assert!(!places(&computer).contains(&host), "{}", places(&computer));

    // Ended while the program was closed, which it learns as it starts.
    sign_in_with_code(cx);
    wait_for(cx, "GENERAL");
    press(cx, "CHESS");
    settle(&voxly, cx);
    assert!(places(&computer).contains("chess"));
    computer.server.revoke();
    let (_, cx) = computer.open(None, cx);
    wait_for(cx, "Link code");
    assert!(!places(&computer).contains(&host), "{}", places(&computer));
}

#[gpui::test]
fn no_question_follows_the_member_home(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    let refusal = http(503, "", &json!({}));
    let socket = "GET /socket.io/?EIO=4&transport=websocket";
    for _ in 0..20 {
        let refusal = Instead::Say(refusal.clone());
        computer.server.instead(socket, refusal);
    }
    ask_to_sign_out(cx);
    computer.server.close_sockets();
    wait_for(cx, "Restoring your connection…");
    press(cx, "Home");
    assert!(shows(cx, "Installation address"));
    assert!(!nodes(cx).iter().any(|aria| aria["role"] == "Dialog"));
    assert_eq!(focused(cx), "Back to One");
}

#[gpui::test]
fn only_leaving_is_possible_without_a_connection(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    let buttons = ["Mute mic", "Deafen", "Share screen"];
    for button in buttons {
        go_to(cx, button);
    }
    // The socket stays open, so nothing covers the window.
    computer.server.fall_silent(true);
    wait_for(cx, "Reconnecting");
    let mut reached = Vec::new();
    for _ in 0..40 {
        cx.simulate_keystrokes("tab");
        reached.push(focused(cx));
    }
    for button in buttons {
        assert!(!reached.contains(&button.to_owned()), "{button}");
    }
    press(cx, "Leave");
    wait_until_gone(cx, "Leave");
    assert_eq!(computer.server.times_heard("voice:leave"), 1);
}

#[gpui::test]
fn a_member_is_shown_alike_in_the_rail_and_in_the_call(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    let mut bo = in_voice("bo");
    bo["media"]["deafened"] = true.into();
    bo["moderation"]["muted"] = true.into();
    join(&computer, &[bo], cx);
    wait_for(cx, "BO, Muted by a moderator, Deafened");
    let states = nodes(cx)
        .into_iter()
        .filter(|aria| aria["role"] == "Image")
        .map(|aria| aria["label"].as_str().unwrap_or_default().to_owned());
    let states: Vec<_> = states.collect();
    assert_eq!(states, ["Muted by a moderator", "Deafened"]);
}

/// Whether the button is there, and there only to be read.
fn is_locked(cx: &mut VisualTestContext, name: &str) -> bool {
    let button = nodes(cx).into_iter().find(|aria| aria["label"] == name);
    let button = button.unwrap_or_else(|| panic!("no {name}"));
    button["on_action"].is_null()
}

#[gpui::test]
fn the_dock_shows_the_members_own_call(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    wait_for(cx, "Voice connected, LOBBY");
    // Their places are there, and nothing is behind them yet.
    assert!(is_locked(cx, "Start camera") && is_locked(cx, "Music"));

    press(cx, "Mute mic");
    wait_for(cx, "Unmute mic");
    press(cx, "Deafen");
    wait_for(cx, "Enable sound");
    press(cx, "Enable sound");
    wait_for(cx, "Deafen");
    // Muted before, muted after.
    assert!(shows(cx, "Unmute mic"));
    press(cx, "Unmute mic");
    wait_for(cx, "Mute mic");

    // The call is there whatever is open, and its row leads back to it.
    press(cx, "GENERAL");
    assert_eq!(title(cx), "GENERAL");
    press(cx, "Voice connected, LOBBY");
    assert_eq!(title(cx), "LOBBY");
}

#[gpui::test]
fn what_an_owner_did_is_locked_and_the_members_own_is_not(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    computer.server.moderate(true, true);
    computer.server.show_voice(&[]);
    wait_for(cx, "Muted by a moderator");
    assert!(is_locked(cx, "Muted by a moderator"));
    assert!(is_locked(cx, "Deafened by a moderator"));
    assert!(!shows(cx, "Mute mic") && !shows(cx, "Unmute mic"));

    computer.server.moderate(false, false);
    computer.server.show_voice(&[]);
    wait_for(cx, "Mute mic");
    assert!(!is_locked(cx, "Mute mic") && !is_locked(cx, "Deafen"));
}

#[gpui::test]
fn the_afk_channel_locks_the_microphone(cx: &mut TestAppContext) {
    let computer = computer();
    let away = with(room("a", "away", "voice", 0), json!({ "isAfk": true }));
    let rooms = channels(&[away], &[]);
    computer.server.set_channels("a", "Friends", rooms);
    let (_, cx) = computer.open(None, cx);
    wait_for(cx, "AWAY");
    press(cx, "AWAY");
    wait_for(cx, "Muted in the AFK channel");
    assert!(is_locked(cx, "Muted in the AFK channel"));
    assert!(!is_locked(cx, "Deafen"));
}

#[gpui::test]
fn a_microphone_that_goes_is_said_and_so_is_nothing_once_it_is_back(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    wait_for(cx, "Mute mic");
    computer.sound.set_microphones(&[]);
    computer.sound.set_speakers(&[]);
    wait_for(cx, "Your microphone was disconnected.");
    wait_for(cx, "No speaker was found");
    assert!(shows(cx, "Unmute mic") && shows(cx, "Leave"));
    computer.sound.set_microphones(&["microphone"]);
    computer.sound.set_speakers(&["speakers"]);
    wait_until_gone(cx, "Your microphone was disconnected.");
    wait_until_gone(cx, "No speaker was found");
    assert!(shows(cx, "Mute mic"));

    // Windows says no: the member is in, and reads where to allow it.
    press(cx, "Leave");
    wait_until_gone(cx, "Leave");
    computer.sound.refuse(Some(Unheard::Refused));
    join(&computer, &[], cx);
    wait_for(cx, "Privacy & security → Microphone");
    assert!(shows(cx, "Unmute mic"));
}
