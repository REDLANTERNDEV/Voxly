//! How shortcuts are chosen, with a keyboard that only pretends.

use voxly_client::{shortcuts::MicrophoneMode, sound::SoundSettings};
use voxly_platform::shortcuts::{Action, Binding, Draft};

use super::{
    sound::{close_sound, open_sound, saved, settle, value},
    *,
};
use crate::entry::tests::wait_until;

const PUSH: &str = "Push to talk";

fn open_shortcuts(cx: &mut VisualTestContext) {
    press(cx, "Deniz account menu");
    press(cx, "Shortcuts");
    wait_for(cx, "Edit keybind: Push to talk");
}

/// Begins, and waits until the keys are heard.
fn edit(computer: &Computer, name: &str, cx: &mut VisualTestContext) {
    press(cx, &format!("Edit keybind: {name}"));
    let button = format!("Stop recording: {name}");
    wait_for(cx, &button);
    assert_eq!(focused(cx), name);
    wait_until(|| computer.keyboard.is_heard());
}

/// Until the field shows it.
fn wait_for_value(cx: &mut VisualTestContext, name: &str, wanted: &str) {
    for _ in 0..500 {
        if value(cx, name) == wanted {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("{name} is {} and not {wanted}", value(cx, name));
}

fn record(computer: &Computer, name: &str, keys: &str, cx: &mut VisualTestContext) {
    edit(computer, name, cx);
    computer.keyboard.press(keys);
    computer.keyboard.release(keys);
}

fn stop(name: &str, cx: &mut VisualTestContext) {
    press(cx, &format!("Stop recording: {name}"));
}

/// With the key V.
fn choose_push_to_talk(voxly: &Entity<Voxly>, cx: &mut VisualTestContext) {
    voxly.update(cx, |voxly, cx| {
        let choose = |sound: &mut SoundSettings| {
            let push = Binding::read("KeyV");
            sound.shortcuts.set(Action::PushToTalk, push).unwrap();
            let mode = MicrophoneMode::PushToTalk;
            sound.shortcuts.set_mode(mode).unwrap();
        };
        voxly.change_sound(choose, cx);
    });
}

fn ends(computer: &Computer) {
    wait_until(|| !computer.keyboard.is_heard());
}

#[gpui::test]
fn a_shortcut_is_chosen_saved_and_there_again(cx: &mut TestAppContext) {
    let computer = computer();
    let (voxly, cx) = open(&computer, cx);
    open_shortcuts(cx);
    assert!(!computer.keyboard.is_heard());
    assert_eq!(value(cx, "Mute / unmute microphone"), "Ctrl + Shift + M");
    assert_eq!(value(cx, "Deafen / undeafen"), "Ctrl + Shift + D");
    assert_eq!(
        (value(cx, PUSH), value(cx, "Push to mute")),
        ("None".into(), "None".into())
    );

    edit(&computer, PUSH, cx);
    assert_eq!(value(cx, PUSH), "Press a shortcut…");
    assert!(shows(
        cx,
        "Press a shortcut, then stop to save. Esc cancels."
    ));
    computer.keyboard.press("ControlRight+Mouse4");
    wait_for_value(cx, PUSH, "RCtrl + Mouse 4");
    computer.keyboard.release("ControlRight+Mouse4");
    stop(PUSH, cx);
    assert_eq!(value(cx, PUSH), "RCtrl + Mouse 4");
    assert_eq!(focused(cx), "Edit keybind: Push to talk");
    ends(&computer);
    settle(&voxly, cx);
    assert!(saved(&computer).contains("ControlRight+Mouse4"));

    let (_, cx) = open(&computer, cx);
    open_shortcuts(cx);
    assert_eq!(value(cx, PUSH), "RCtrl + Mouse 4");
    press(cx, "Clear shortcut: Push to talk");
    assert_eq!(value(cx, PUSH), "None");
    press(cx, "Clear shortcut: Deafen / undeafen");
    press(cx, "Reset shortcut: Deafen / undeafen");
    assert_eq!(value(cx, "Deafen / undeafen"), "Ctrl + Shift + D");
}

#[gpui::test]
fn escape_another_window_and_the_close_button_choose_nothing(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    open_shortcuts(cx);
    record(&computer, PUSH, "KeyV", cx);
    wait_for_value(cx, PUSH, "V");
    // The hook hears of it first, or the window does.
    computer.keyboard.press("Escape");
    computer.keyboard.release("Escape");
    ends(&computer);
    wait_for_value(cx, PUSH, "None");
    key(cx, "escape");
    assert!(shows(cx, "Edit keybind: Push to talk"), "the dialog stays");
    assert_eq!(focused(cx), "Edit keybind: Push to talk");

    record(&computer, PUSH, "KeyV", cx);
    wait_for_value(cx, PUSH, "V");
    key(cx, "escape");
    ends(&computer);
    assert_eq!(value(cx, PUSH), "None");
    assert_eq!(focused(cx), "Edit keybind: Push to talk");

    record(&computer, PUSH, "KeyV", cx);
    wait_for_value(cx, PUSH, "V");
    cx.deactivate_window();
    cx.run_until_parked();
    ends(&computer);
    cx.update(|window, _| window.activate_window());
    assert_eq!(value(cx, PUSH), "None");

    // Whoever goes on to something else chooses nothing, and no key is read there.
    record(&computer, PUSH, "KeyV", cx);
    wait_for_value(cx, PUSH, "V");
    key(cx, "tab");
    assert_eq!(focused(cx), "Stop recording: Push to talk");
    assert!(computer.keyboard.is_heard());
    key(cx, "tab");
    ends(&computer);
    wait_for_value(cx, PUSH, "None");

    record(&computer, PUSH, "KeyV", cx);
    press(cx, "Close");
    ends(&computer);
    open_shortcuts(cx);
    assert_eq!(value(cx, PUSH), "None");
    // Nothing goes on, so Escape is about the dialog again.
    key(cx, "escape");
    assert!(!shows(cx, "Edit keybind"));
}

#[gpui::test]
fn what_cannot_be_used_says_why_and_changes_nothing(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    open_shortcuts(cx);
    let taken = "LCtrl + LShift + M is already used by “Mute / unmute microphone”";
    edit(&computer, PUSH, cx);
    computer.keyboard.press("ControlLeft+ShiftLeft+KeyM");
    wait_for_value(cx, PUSH, "LCtrl + LShift + M");
    // It may still become another one.
    assert!(!shows(cx, taken));
    computer.keyboard.release("ControlLeft+ShiftLeft+KeyM");
    wait_for(cx, taken);
    stop(PUSH, cx);
    assert!(shows(cx, taken));
    assert_eq!(value(cx, PUSH), "None");

    record(&computer, PUSH, "KeyA+KeyB", cx);
    wait_for(cx, "Use a supported key or combination.");
    assert!(!shows(cx, taken));
    stop(PUSH, cx);
    assert_eq!(value(cx, PUSH), "None");
    ends(&computer);

    // Both once more, by the mouse and the keyboard, for another row.
    record(&computer, "Push to mute", "Mouse5", cx);
    wait_for_value(cx, "Push to mute", "Mouse 5");
    stop("Push to mute", cx);
    record(&computer, PUSH, "Mouse5", cx);
    wait_for(cx, "Mouse 5 is already used by “Push to mute”");

    computer.keyboard.refuse(true);
    press(cx, "Edit keybind: Deafen / undeafen");
    wait_for(cx, "Your shortcuts do not work now.");
    assert_eq!(value(cx, "Deafen / undeafen"), "Ctrl + Shift + D");
}

/// Enter on the button that saves is no shortcut.
#[gpui::test]
fn only_what_is_pressed_in_the_field_counts(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    open_shortcuts(cx);
    record(&computer, PUSH, "F9", cx);
    wait_for_value(cx, PUSH, "F9");
    // The window has moved on before the hook says so.
    key(cx, "tab");
    assert_ne!(focused(cx), PUSH);
    computer.keyboard.press("Tab");
    computer.keyboard.release("Tab");
    computer.keyboard.press("Enter");
    computer.keyboard.release("Enter");
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(value(cx, PUSH), "F9");
    // What is typed there writes nothing and presses nothing.
    stop(PUSH, cx);
    assert_eq!(value(cx, PUSH), "F9");
    edit(&computer, PUSH, cx);
    for name in ["a", "enter", "space"] {
        key(cx, name);
    }
    assert_eq!(value(cx, PUSH), "Press a shortcut…");
    assert_eq!(focused(cx), PUSH);
}

#[gpui::test]
fn the_microphone_mode_asks_for_its_shortcut_and_keeps_it(cx: &mut TestAppContext) {
    let computer = computer();
    let (voxly, cx) = open(&computer, cx);
    open_sound(cx);
    assert_eq!(value(cx, "Microphone mode"), "Open mic");
    assert!(!shows(cx, "Edit shortcuts") && !shows(cx, "Release delay"));
    press(cx, "Microphone mode");
    choose(cx, "Push to talk");
    assert_eq!(value(cx, "Microphone mode"), "Open mic");
    assert!(shows(cx, "First choose a shortcut for “Push to talk”."));

    press(cx, "Edit shortcuts");
    wait_for(cx, "Edit keybind: Push to talk");
    record(&computer, PUSH, "KeyV", cx);
    wait_for_value(cx, PUSH, "V");
    stop(PUSH, cx);
    press(cx, "Open audio settings: Push to talk");
    wait_for(cx, "Input level");
    press(cx, "Microphone mode");
    choose(cx, "Push to talk");
    assert_eq!(value(cx, "Microphone mode"), "Push to talk");
    assert!(!shows(cx, "First choose"));

    assert_eq!(value(cx, "Release delay"), "200 ms");
    go_to(cx, "Release delay");
    key(cx, "right");
    assert_eq!(value(cx, "Release delay"), "210 ms");
    key(cx, "end");
    assert_eq!(value(cx, "Release delay"), "2000 ms");
    press(cx, "Enable push-to-talk release delay");
    assert_eq!(value(cx, "Release delay"), "0 ms");
    close_sound(cx);
    assert_eq!(focused(cx), "Deniz account menu");
    settle(&voxly, cx);
    let saved = saved(&computer);
    assert!(
        saved.contains(r#""microphoneMode":"pushToTalk""#),
        "{saved}"
    );

    open_shortcuts(cx);
    for button in ["Clear shortcut", "Reset shortcut"] {
        press(cx, &format!("{button}: Push to talk"));
        assert!(shows(cx, "This microphone mode needs a shortcut."));
        assert_eq!(value(cx, PUSH), "V");
    }
}

#[gpui::test]
fn the_dock_shows_mute_and_not_whether_the_key_is_held(cx: &mut TestAppContext) {
    let computer = computer();
    let (voxly, cx) = open(&computer, cx);
    choose_push_to_talk(&voxly, cx);
    join(&computer, &[], cx);
    wait_for(cx, "Mute mic");
    assert!(voxly.read_with(cx, |voxly, _| !voxly.voice.heard));
    // As the shortcut for it does.
    wait_until(|| computer.keyboard.is_heard());
    computer.keyboard.press("ControlLeft+ShiftLeft+KeyM");
    wait_for(cx, "Unmute mic");
    computer.keyboard.release("ControlLeft+ShiftLeft+KeyM");
    press(cx, "Unmute mic");
    wait_for(cx, "Mute mic");
}

#[gpui::test]
fn a_recording_does_not_follow_the_member_home(cx: &mut TestAppContext) {
    let computer = computer();
    let (voxly, cx) = open(&computer, cx);
    open_shortcuts(cx);
    edit(&computer, PUSH, cx);
    cx.update(|window, cx| {
        voxly.update(cx, |voxly, cx| voxly.go_home(window, cx));
    });
    ends(&computer);
    assert!(!shows(cx, "Edit keybind"));
}

/// Nobody is heard without their key only because their session ended meanwhile.
#[gpui::test]
fn a_session_that_ended_takes_no_accounts_shortcuts_with_it(cx: &mut TestAppContext) {
    let computer = computer();
    let of_another = r#""pushToTalkShortcut":"Mouse4""#;
    let origin = computer.server.at().origin();
    let another = format!(
        r#"{{"sound":{{"{origin}":{{"bo":{{"microphoneMode":"pushToTalk",{of_another}}}}}}}}}"#
    );
    std::fs::write(computer.folder.file("sound.json"), another).unwrap();
    let (voxly, cx) = open(&computer, cx);
    choose_push_to_talk(&voxly, cx);
    settle(&voxly, cx);
    computer.server.revoke();

    let (_, cx) = computer.open(None, cx);
    sign_in_with_code(cx);
    wait_for(cx, "GENERAL");
    open_sound(cx);
    assert_eq!(value(cx, "Microphone mode"), "Push to talk");
    close_sound(cx);
    open_shortcuts(cx);
    assert_eq!(value(cx, PUSH), "V");
    let saved = saved(&computer);
    assert!(saved.contains(of_another), "{saved}");
}

/// What is still on its way about one recording says nothing about the next.
#[gpui::test]
fn the_end_of_one_recording_does_not_end_the_next(cx: &mut TestAppContext) {
    let computer = computer();
    let (voxly, cx) = open(&computer, cx);
    open_shortcuts(cx);
    edit(&computer, PUSH, cx);
    stop(PUSH, cx);
    ends(&computer);
    edit(&computer, "Push to mute", cx);
    let late = |event: ClientEvent, cx: &mut VisualTestContext| {
        cx.update(|window, cx| voxly.update(cx, |voxly, cx| voxly.event(event, window, cx)));
        cx.run_until_parked();
    };
    let binding = Binding::read("KeyV").unwrap();
    let draft = Some(Draft::Chord {
        binding,
        is_held: false,
    });
    late(
        ClientEvent::Recorded {
            recording: 1,
            draft,
        },
        cx,
    );
    assert_eq!(value(cx, "Push to mute"), "Press a shortcut…");
    for failed in [true, false] {
        late(
            ClientEvent::NotRecording {
                recording: 1,
                failed,
            },
            cx,
        );
        assert!(shows(cx, "Stop recording: Push to mute"), "{failed}");
    }
    computer.keyboard.press("KeyB");
    computer.keyboard.release("KeyB");
    wait_for_value(cx, "Push to mute", "B");
    stop("Push to mute", cx);
    ends(&computer);
    assert_eq!(value(cx, "Push to mute"), "B");
}

#[gpui::test]
fn no_key_is_read_for_a_hidden_window(cx: &mut TestAppContext) {
    let computer = computer();
    computer.around.icon.set(true);
    let (_, cx) = open(&computer, cx);
    open_shortcuts(cx);
    edit(&computer, PUSH, cx);
    assert!(!cx.simulate_close());
    ends(&computer);
    computer.arrives(crate::desk::Arrival::Show, cx);
    assert!(!shows(cx, "Edit keybind"));
}
