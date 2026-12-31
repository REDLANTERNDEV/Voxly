//! How things sound: the dialog, what is kept of it, and how loud each member is.

use voxly_client::cues::Cue;
use voxly_media::devices::Noted;

use super::{super::sound::cue_file, *};
use crate::entry::tests::{
    support::{me, person},
    wait_until,
};

pub(super) fn open_sound(cx: &mut VisualTestContext) {
    press(cx, "Deniz account menu");
    press(cx, "Voice & audio");
    wait_for(cx, "Input level");
}

pub(super) fn close_sound(cx: &mut VisualTestContext) {
    press(cx, "Close");
    assert!(!shows(cx, "Input level"));
}

/// What a control says of itself.
pub(super) fn value(cx: &mut VisualTestContext, name: &str) -> String {
    let nodes = nodes(cx).into_iter();
    let mut controls = nodes.filter(|aria| aria["label"] == name && aria["role"] != "Heading");
    let control = controls.next().unwrap_or_else(|| panic!("no “{name}”"));
    let said = [&control["description"], &control["value"]];
    let mut said = said.into_iter().filter_map(Value::as_str);
    said.next().unwrap_or_default().to_owned()
}

fn is_on(cx: &mut VisualTestContext, name: &str) -> bool {
    let nodes = nodes(cx).into_iter();
    let mut switches = nodes.filter(|aria| aria["role"] == "Switch" && aria["label"] == name);
    let switch = switches.next().unwrap_or_else(|| panic!("no “{name}”"));
    switch["toggled"] == "True"
}

pub(super) fn saved(computer: &Computer) -> String {
    std::fs::read_to_string(computer.folder.file("sound.json")).unwrap_or_default()
}

pub(super) fn settle(voxly: &Entity<Voxly>, cx: &mut VisualTestContext) {
    voxly.read_with(cx, |voxly, _| voxly.sound.settings.settle());
}

fn noted(computer: &Computer, wanted: Noted) -> usize {
    let noted = computer.sound.noted();
    noted.into_iter().filter(|noted| *noted == wanted).count()
}

/// Of the button with just that name.
fn middle_of(cx: &mut VisualTestContext, name: &str) -> gpui::Point<gpui::Pixels> {
    go_to(cx, name);
    let mark = cx.debug_bounds("focus").expect("nothing has the focus");
    mark.center()
}

#[gpui::test]
fn how_it_sounds_is_there_again_at_the_next_start(cx: &mut TestAppContext) {
    let computer = computer();
    computer.sound.set_microphones(&["microphone", "headset"]);
    let (voxly, cx) = open(&computer, cx);
    open_sound(cx);
    assert_eq!(value(cx, "Microphone"), "System default");
    press(cx, "Microphone");
    // The computer says what there is once it is asked.
    wait_for(cx, "The headset");
    choose(cx, "The headset");
    assert_eq!(value(cx, "Microphone"), "The headset");
    go_to(cx, "Input level");
    key(cx, "end");
    go_to(cx, "General output level");
    key(cx, "home");
    press(cx, "Noise suppression");
    go_to(cx, "Notification level");
    key(cx, "left");
    press(cx, "Message cues");
    close_sound(cx);
    assert_eq!(focused(cx), "Deniz account menu");
    settle(&voxly, cx);

    // Meanwhile the headset has gone. It stays picked, and nothing is used in its place.
    computer.sound.set_microphones(&["microphone"]);
    let (_, cx) = open(&computer, cx);
    open_sound(cx);
    let gone = "The headset, Selected microphone temporarily unavailable";
    for _ in 0..500 {
        if value(cx, "Microphone") == gone {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(value(cx, "Microphone"), gone);
    assert_eq!(value(cx, "Input level"), "200%");
    assert_eq!(value(cx, "General output level"), "0%");
    assert_eq!(value(cx, "Notification level"), "69%");
    assert!(is_on(cx, "Noise suppression") && is_on(cx, "Voice room cues"));
    assert!(!is_on(cx, "Message cues"));
    assert!(saved(&computer).contains("headset"));

    // Without cues there is nothing to choose among them.
    press(cx, "Notification sounds");
    assert!(!shows(cx, "Voice room cues") && !shows(cx, "Notification level"));

    // It comes back by itself, and so does the word for it.
    computer.sound.set_microphones(&["microphone", "headset"]);
    wait_until_gone(cx, "temporarily unavailable");
    assert_eq!(value(cx, "Microphone"), "The headset");
    press(cx, "Microphone");
    choose(cx, "System default");
    assert_eq!(value(cx, "Microphone"), "System default");
}

#[gpui::test]
fn the_settings_outlast_a_sign_out_and_go_with_the_address(cx: &mut TestAppContext) {
    let computer = computer();
    let host = computer.server.at().origin();
    let (voxly, cx) = open(&computer, cx);
    open_sound(cx);
    press(cx, "Noise suppression");
    close_sound(cx);
    ask_to_sign_out(cx);
    press(cx, "Log Out");
    wait_for(cx, "Link code");
    sign_in_with_code(cx);
    wait_for(cx, "GENERAL");
    open_sound(cx);
    assert!(is_on(cx, "Noise suppression"));
    close_sound(cx);
    assert!(saved(&computer).contains(&host));

    press(cx, "Home");
    press(cx, "More for One");
    choose(cx, "Forget address");
    press(cx, "Forget address");
    assert!(!saved(&computer).contains(&host), "{}", saved(&computer));
    // Still as it was here, and written down no more.
    press(cx, &format!("Back to {}", computer.server.at().short()));
    open_sound(cx);
    assert!(is_on(cx, "Noise suppression"));
    go_to(cx, "Input level");
    key(cx, "left");
    settle(&voxly, cx);
    assert!(!saved(&computer).contains(&host), "{}", saved(&computer));
}

#[gpui::test]
fn a_test_of_the_microphone_ends_with_the_dialog(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    wait_for(cx, "Mute mic");
    open_sound(cx);
    press(cx, "Listen to microphone");
    wait_for(cx, "Stop listening");
    wait_for(cx, "Enable sound");
    let listens = || noted(&computer, Noted::Listening(true)) == 1;
    wait_until(listens);
    // It deafened them, so neither of the two is theirs to press.
    assert!(is_locked(cx, "Unmute mic") && is_locked(cx, "Enable sound"));

    key(cx, "escape");
    let stopped = || noted(&computer, Noted::Listening(false)) == 1;
    wait_until(stopped);
    wait_for(cx, "Mute mic");
    assert!(!is_locked(cx, "Mute mic") && !is_locked(cx, "Deafen"));

    // One that cannot begin says why.
    press(cx, "Leave");
    wait_until_gone(cx, "Leave");
    computer.sound.set_microphones(&[]);
    open_sound(cx);
    press(cx, "Listen to microphone");
    wait_for(
        cx,
        "Microphone monitoring failed. The microphone was not found.",
    );
    assert!(shows(cx, "Listen to microphone"));
}

#[gpui::test]
fn quitting_during_a_test_asks_first(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    open_sound(cx);
    press(cx, "Listen to microphone");
    wait_for(cx, "Stop listening");
    computer.arrives(crate::desk::Arrival::Quit, cx);
    assert!(shows(cx, "You are listening to your own microphone."));
    assert!(!shows(cx, "ends your call"), "there is none");
    assert_eq!(computer.around.quit.get(), 0);
    press(cx, "Quit");
    assert_eq!(computer.around.quit.get(), 1);
}

/// In a window nobody sees they would stay deafened and unheard, and not know why.
#[gpui::test]
fn a_test_does_not_go_on_in_a_hidden_window(cx: &mut TestAppContext) {
    let computer = computer();
    computer.around.icon.set(true);
    computer.sound.set_microphones(&["microphone", "headset"]);
    let (voxly, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    wait_for(cx, "Mute mic");
    open_sound(cx);
    press(cx, "Listen to microphone");
    wait_until(|| noted(&computer, Noted::Listening(true)) == 1);
    // Something is on top of it.
    press(cx, "Microphone");
    assert!(!cx.simulate_close());
    assert!(computer.around.hidden.get());
    // A hidden window draws no frame, so nothing here may ask for one.
    wait_until(|| noted(&computer, Noted::Listening(false)) == 1);

    computer.arrives(crate::desk::Arrival::Show, cx);
    assert!(!shows(cx, "Input level"));
    wait_for(cx, "Mute mic");
    assert!(!is_locked(cx, "Mute mic") && !is_locked(cx, "Deafen"));
    assert!(voxly.read_with(cx, |voxly, _| !voxly.sound.is_testing()));
    // What there is to pick from is asked for anew.
    open_sound(cx);
    press(cx, "Microphone");
    wait_for(cx, "The headset");
}

#[gpui::test]
fn how_loud_a_member_is_is_the_same_wherever_it_is_changed(cx: &mut TestAppContext) {
    let computer = computer();
    let server = &computer.server;
    let ada = person("ada");
    let deniz = me();
    server.set_people("a", &[ada.clone(), deniz.clone()], &[ada, deniz]);
    let (voxly, cx) = open(&computer, cx);
    wait_for(cx, "ADA, Online");
    // From the list of members, by the keyboard alone.
    go_to(cx, "ADA, Online");
    key(cx, "shift-f10");
    assert!(shows(cx, "Actions for ADA"));
    key(cx, "down");
    assert_eq!(focused(cx), "ADA volume");
    assert_eq!(value(cx, "ADA volume"), "100%");
    key(cx, "pageup");
    key(cx, "right");
    assert_eq!(value(cx, "ADA volume"), "121%");
    key(cx, "escape");

    // And from the channel they are in, by the mouse.
    join(&computer, &[in_voice("ada")], cx);
    wait_for(cx, "ADA");
    let at = middle_of(cx, "ADA");
    cx.simulate_mouse_down(at, MouseButton::Right, Default::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Default::default());
    assert_eq!(value(cx, "ADA volume"), "121%");
    let row = cx.debug_bounds("row-volume").expect("no volume");
    let (left, right) = (row.left() + px(20.), row.right() - px(9.));
    let along = |x| point(x, row.bottom() - px(14.));
    cx.simulate_mouse_down(along(left), MouseButton::Left, Default::default());
    // The pointer may leave the menu on the way.
    let far = point(right + px(80.), row.top() - px(60.));
    cx.simulate_mouse_move(far, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(far, MouseButton::Left, Default::default());
    assert_eq!(value(cx, "ADA volume"), "200%");
    settle(&voxly, cx);
    assert!(
        saved(&computer).contains(r#""ada":200"#),
        "{}",
        saved(&computer)
    );
    key(cx, "escape");

    // Nobody hears themselves.
    press(cx, "GENERAL");
    go_to(cx, "Deniz, Online");
    key(cx, "shift-f10");
    assert!(shows(cx, "Actions for") && !shows(cx, "volume"));
}

#[test]
fn every_cue_is_one_that_can_be_played() {
    for cue in Cue::ALL {
        let read = voxly_media::audio::Cue::read(cue.name(), cue_file(cue));
        assert!(read.is_ok(), "{}", cue.name());
    }
    let mut files: Vec<_> = Cue::ALL.map(cue_file).to_vec();
    files.sort();
    files.dedup();
    assert_eq!(files.len(), Cue::ALL.len());
}

/// Narrator goes from one heading to the next by their levels.
#[gpui::test]
fn every_heading_of_a_card_or_dialog_has_its_level(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    let levels = |cx: &mut VisualTestContext| {
        let headings = nodes(cx).into_iter();
        let headings = headings.filter(|aria| aria["role"] == "Heading");
        let level = |aria: Value| (aria["label"].clone(), aria["level"].clone());
        headings.map(level).collect::<Vec<_>>()
    };
    press(cx, "Deniz account menu");
    assert!(levels(cx).contains(&("Deniz".into(), 2.into())));
    press(cx, "Voice & audio");
    let all = levels(cx);
    let at = all.iter().position(|(label, _)| label == "Voice & audio");
    let of = |(label, level): (&str, i32)| (label.into(), level.into());
    let there = [
        ("Voice & audio", 2),
        ("Microphone", 3),
        ("Audio output", 3),
        ("Notification sounds", 3),
    ];
    assert_eq!(all[at.unwrap()..], there.map(of));
}
