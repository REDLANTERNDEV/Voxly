//! What a press does, without a hook: the keys go straight to what decides.

use std::sync::{Arc, Mutex, atomic::AtomicBool};

use super::{Action, Binding, Draft, Heard, Wanted, pretend::Desk};

/// Somebody at a computer, and what the program hears of them.
#[derive(Default)]
struct Person {
    desk: Desk,
    said: Arc<Mutex<Vec<String>>>,
}

fn binding(written: &str) -> Binding {
    Binding::read(written).unwrap()
}

/// Everything in it, for a test alone.
fn text(heard: &Heard) -> String {
    match heard {
        Heard::Ready { is_muting } => format!("ready {is_muting}"),
        Heard::Failed => "failed".into(),
        Heard::Pressed(action) => format!("{action:?} down"),
        Heard::Released(action) => format!("{action:?} up"),
        Heard::Lost(action) => format!("{action:?} lost"),
        Heard::Still => "still".into(),
        Heard::Watching => "watching".into(),
        Heard::Recorded(None) => "nothing".into(),
        Heard::Recorded(Some(Draft::Unusable)) => "unusable".into(),
        Heard::Recorded(Some(Draft::Chord { binding, is_held })) => {
            let more = if *is_held { "…" } else { "" };
            format!("{}{more}", binding.written())
        }
        Heard::NotRecording => "not recording".into(),
    }
}

impl Person {
    fn with(shortcuts: &[(Action, &str)]) -> Self {
        let mut person = Self::default();
        person.listens(shortcuts);
        assert_eq!(person.hears(), ["ready false"]);
        person
    }

    fn listens(&mut self, shortcuts: &[(Action, &str)]) {
        let shortcuts = shortcuts.iter();
        let shortcuts = shortcuts.map(|(action, written)| (*action, binding(written)));
        self.wants(Wanted::Shortcuts(shortcuts.collect()));
    }

    fn records() -> Self {
        let mut person = Self::default();
        person.wants(Wanted::Recording);
        assert_eq!(person.hears(), ["ready false"]);
        person
    }

    fn wants(&mut self, wanted: Wanted) {
        let said = self.said.clone();
        let tell = Arc::new(move |heard: Heard| said.lock().unwrap().push(text(&heard)));
        let ended = Arc::new(AtomicBool::new(false));
        self.desk.listen(wanted, ended, tell);
    }

    fn hears(&mut self) -> Vec<String> {
        let mut said = std::mem::take(&mut *self.said.lock().unwrap());
        said.retain(|said| said != "watching");
        said
    }

    fn press(&mut self, names: &str) -> Vec<String> {
        self.desk.press(names);
        self.hears()
    }

    fn release(&mut self, names: &str) -> Vec<String> {
        self.desk.release(names);
        self.hears()
    }

    /// Two looks: what goes up between the hook and Windows is not missed yet.
    fn look(&mut self) -> Vec<String> {
        self.desk.look();
        self.desk.look();
        self.hears()
    }

    fn blind(&mut self, is_blind: bool) {
        self.desk.held.is_blind = is_blind;
    }
}

const NONE: [&str; 0] = [];

#[test]
fn a_shortcut_begins_once_and_ends_with_the_first_key_let_go() {
    let mut person = Person::with(&[
        (Action::Mute, "Control+Shift+KeyM"),
        (Action::PushToTalk, "ShiftRight+Mouse4"),
    ]);
    assert_eq!(person.press("ControlRight+ShiftLeft"), NONE);
    assert_eq!(person.press("KeyM"), ["Mute down"]);
    // Windows says a held key again and again.
    assert_eq!(person.press("KeyM"), NONE);
    assert_eq!(person.press("KeyM"), NONE);
    assert_eq!(person.release("ShiftLeft"), ["Mute up"]);
    // Holding on to the rest begins nothing.
    assert_eq!(person.press("ShiftLeft"), NONE);
    assert_eq!(person.press("KeyM"), NONE);
    assert_eq!(person.release("KeyM"), NONE);
    assert_eq!(person.press("KeyM"), ["Mute down"]);
    assert_eq!(person.release("ControlRight+ShiftLeft+KeyM"), ["Mute up"]);

    assert_eq!(person.press("ShiftLeft+Mouse4"), NONE);
    person.release("ShiftLeft+Mouse4");
    assert_eq!(person.press("ShiftRight+Mouse4"), ["PushToTalk down"]);
    assert_eq!(person.release("Mouse4"), ["PushToTalk up"]);
}

#[test]
fn a_modifier_more_makes_it_another_shortcut_and_changes_nothing_while_held() {
    let mut person = Person::with(&[
        (Action::PushToTalk, "KeyV"),
        (Action::Deafen, "ControlLeft+KeyV"),
    ]);
    assert_eq!(person.press("ControlLeft+KeyV"), ["Deafen down"]);
    assert_eq!(person.release("ControlLeft+KeyV"), ["Deafen up"]);
    assert_eq!(person.press("KeyV"), ["PushToTalk down"]);
    // Whoever talks runs and crouches meanwhile.
    assert_eq!(person.press("ShiftLeft+ControlLeft+KeyW"), NONE);
    assert_eq!(person.release("ShiftLeft+ControlLeft+KeyW"), NONE);
    assert_eq!(person.release("KeyV"), ["PushToTalk up"]);
}

#[test]
fn modifiers_alone_know_their_side_and_go_with_other_keys() {
    let mut person = Person::with(&[
        (Action::PushToTalk, "ControlRight"),
        (Action::Deafen, "AltLeft+AltRight"),
    ]);
    assert_eq!(person.press("ControlLeft+KeyC"), NONE);
    assert_eq!(person.press("ControlRight"), ["PushToTalk down"]);
    assert_eq!(person.release("ControlLeft+KeyC"), NONE);
    assert_eq!(person.press("AltLeft"), NONE);
    assert_eq!(person.press("AltRight"), ["Deafen down"]);
    assert_eq!(person.release("ControlRight"), ["PushToTalk up"]);
    assert_eq!(person.release("AltLeft"), ["Deafen up"]);
}

#[test]
fn what_was_held_before_needs_a_new_press_unless_it_silences() {
    let mut person = Person::default();
    person.desk.press("KeyV+KeyB");
    person.listens(&[(Action::PushToTalk, "KeyV"), (Action::PushToMute, "KeyB")]);
    assert_eq!(person.hears(), ["ready true"]);
    assert_eq!(person.press("KeyV"), NONE, "it only repeats itself");
    assert_eq!(person.release("KeyV"), NONE);
    assert_eq!(person.press("KeyV"), ["PushToTalk down"]);
    assert_eq!(person.release("KeyB"), ["PushToMute up"]);
}

#[test]
fn push_to_talk_ends_by_itself_when_its_release_was_missed() {
    let shortcuts = [(Action::PushToTalk, "ControlLeft+KeyV")];
    let mut person = Person::with(&shortcuts);
    person.press("ControlLeft+KeyV");
    assert_eq!(person.look(), ["still", "still"]);
    // An administrator's window took the release.
    person.desk.slip("KeyV");
    assert_eq!(person.look(), ["PushToTalk lost"]);
    assert_eq!(person.press("KeyV"), ["PushToTalk down"]);
    person.look();
    person.desk.slip("ControlLeft");
    assert_eq!(person.look(), ["PushToTalk lost"]);
    person.release("KeyV");

    // The lock screen came, and the member still holds it.
    person.press("ControlLeft+KeyV");
    person.look();
    person.blind(true);
    assert_eq!(person.look(), ["PushToTalk lost"]);
    person.blind(false);
    assert_eq!(
        person.press("ControlLeft+KeyV"),
        NONE,
        "nor does it begin again"
    );
    person.release("ControlLeft+KeyV");
    assert_eq!(person.press("ControlLeft+KeyV"), ["PushToTalk down"]);
}

/// Windows says so a moment after the hook.
#[test]
fn a_key_that_has_only_just_gone_down_is_not_missed() {
    let mut person = Person::with(&[(Action::PushToTalk, "KeyV")]);
    person.press("KeyV");
    person.desk.slip("KeyV");
    person.desk.look();
    assert_eq!(person.hears(), ["still"]);
    person.desk.press("KeyV");
    assert_eq!(person.look(), ["still", "still"]);
}

#[test]
fn push_to_mute_ends_only_once_the_keyboard_is_seen_again() {
    let mut person = Person::with(&[(Action::PushToMute, "KeyB")]);
    assert_eq!(person.press("KeyB"), ["PushToMute down"]);
    assert_eq!(person.look(), NONE);
    // As with Windows+L, whose keys are the last ones seen.
    person.press("MetaLeft+KeyL");
    person.blind(true);
    for _ in 0..50 {
        assert_eq!(person.look(), NONE);
    }
    person.desk.slip("KeyB+MetaLeft+KeyL");
    person.blind(false);
    for _ in 0..50 {
        assert_eq!(person.look(), NONE);
    }
    assert_eq!(person.press("KeyA"), NONE);
    assert_eq!(person.look(), ["PushToMute up"]);

    // One that is held all the time stays.
    person.press("KeyB");
    person.look();
    person.blind(true);
    person.look();
    person.blind(false);
    for _ in 0..5 {
        person.press("KeyA");
        person.release("KeyA");
        assert_eq!(person.look(), NONE);
    }
    assert_eq!(person.release("KeyB"), ["PushToMute up"]);
}

/// Windows drops a hook that was too slow, and tells nobody.
#[test]
fn push_to_mute_is_seen_without_the_hook_and_push_to_talk_is_not() {
    let mut person = Person::with(&[
        (Action::PushToMute, "ControlLeft+KeyB"),
        (Action::PushToTalk, "KeyV"),
        (Action::Mute, "KeyM"),
    ]);
    person.desk.sneak("ControlLeft+KeyV+KeyM");
    assert_eq!(person.look(), NONE);
    person.desk.sneak("KeyB");
    assert_eq!(person.look(), ["PushToMute down"]);
    assert_eq!(person.look(), NONE);
    assert_eq!(person.release("KeyB"), ["PushToMute up"]);

    // What the hook did hear counts as it said.
    person.release("ControlLeft");
    let mut person = Person::with(&[(Action::PushToMute, "KeyB")]);
    assert_eq!(person.press("ShiftLeft+KeyB"), NONE);
    person.release("ShiftLeft");
    assert_eq!(person.look(), NONE);
}

/// Another program's hook can take a key for itself. Windows then never counts it as down,
/// although it is held and repeats.
#[test]
fn a_key_that_another_program_takes_is_pressed_once() {
    let mut person = Person::with(&[
        (Action::Mute, "KeyM"),
        (Action::PushToTalk, "Mouse4"),
        (Action::PushToMute, "KeyB"),
    ]);
    person.desk.held.is_taken = true;
    assert_eq!(person.press("KeyM"), ["Mute down"]);
    assert_eq!(person.look(), ["Mute lost"]);
    for _ in 0..100 {
        assert_eq!(person.press("KeyM"), NONE);
        assert_eq!(person.look(), NONE);
    }
    person.release("KeyM");
    assert_eq!(person.press("KeyM"), ["Mute down"]);
    person.release("KeyM");

    // Nobody can tell that it is still held, and so nobody is heard.
    assert_eq!(person.press("Mouse4"), ["PushToTalk down"]);
    assert_eq!(person.look(), ["still", "PushToTalk lost"]);
    assert_eq!(person.look(), NONE);
    person.release("Mouse4");

    // For the same reason this one goes on until the hook hears of its end.
    assert_eq!(person.press("KeyB"), ["PushToMute down"]);
    for _ in 0..100 {
        assert_eq!(person.press("KeyB"), NONE);
        assert_eq!(person.look(), NONE);
    }
    assert_eq!(person.release("KeyB"), ["PushToMute up"]);

    // One that is not heard of again was let go, such as the Windows key of Windows+L.
    person.press("MetaLeft");
    for _ in 0..100 {
        person.look();
    }
    assert_eq!(person.press("KeyM"), ["Mute down"]);
}

/// Windows counts a left Control as down for as long as AltGr is.
#[test]
fn alt_gr_is_no_control() {
    let mut person = Person::with(&[(Action::PushToMute, "ControlLeft")]);
    person.desk.sneak("ControlLeft");
    person.press("AltRight");
    for _ in 0..5 {
        assert_eq!(person.look(), NONE);
    }
    person.release("AltRight");
    person.desk.slip("ControlLeft");
    assert_eq!(person.press("ControlLeft"), ["PushToMute down"]);
    person.press("AltRight");
    assert_eq!(person.look(), NONE);
    assert_eq!(person.release("ControlLeft"), ["PushToMute up"]);
}

/// Nobody is to be heard for long after whoever watches is gone.
#[test]
fn a_push_to_mute_and_a_recording_hear_that_somebody_watches() {
    let listens = |shortcuts: &[(Action, &str)]| Person::with(shortcuts);
    for (mut person, is_said) in [
        (listens(&[(Action::PushToMute, "KeyB")]), true),
        (listens(&[(Action::Mute, "KeyM")]), false),
        (Person::records(), true),
    ] {
        person.desk.look();
        let said = std::mem::take(&mut *person.said.lock().unwrap());
        assert_eq!(said.contains(&"watching".into()), is_said);
    }
}

/// Every move of the mouse waits for its hook, so there is one only for whoever needs it.
#[test]
fn the_mouse_is_watched_only_for_a_button_of_it() {
    let has = |written| Wanted::Shortcuts(vec![(Action::Mute, binding(written))]).has_mouse();
    assert!(has("ControlLeft+Mouse4") && !has("ControlLeft+KeyM"));
    assert!(Wanted::Recording.has_mouse());
}

#[test]
fn each_push_to_mute_waits_for_its_own_device() {
    let mut person = Person::with(&[(Action::PushToMute, "Mouse4")]);
    person.press("Mouse4");
    person.look();
    person.desk.slip("Mouse4");
    for _ in 0..3 {
        person.press("KeyA");
        person.release("KeyA");
        assert_eq!(person.look(), NONE);
    }
    for said in [&NONE[..], &["PushToMute up"]] {
        person.desk.move_mouse();
        assert_eq!(person.look(), said);
    }
}

/// Windows+L leaves the Windows key behind.
#[test]
fn a_modifier_that_was_never_let_go_is_in_nobodys_way() {
    let mut person = Person::with(&[(Action::Mute, "KeyM")]);
    person.press("MetaLeft+KeyL");
    person.desk.slip("MetaLeft+KeyL");
    assert_eq!(person.look(), NONE);
    assert_eq!(person.press("KeyM"), ["Mute down"]);
    assert_eq!(person.look(), NONE);
    person.desk.slip("KeyM");
    assert_eq!(person.look(), ["Mute lost"]);
    assert_eq!(person.press("KeyM"), ["Mute down"]);

    // Lost before the first look, it could be a key that another program takes and that
    // repeats, so it counts again only after a while.
    person.desk.slip("KeyM");
    assert_eq!(person.look(), ["Mute lost"]);
    assert_eq!(person.press("KeyM"), NONE);
    person.desk.slip("KeyM");
    for _ in 0..20 {
        assert_eq!(person.look(), NONE);
    }
    assert_eq!(person.press("KeyM"), ["Mute down"]);
}

#[test]
fn a_recording_takes_the_last_chord_with_its_sides() {
    let mut person = Person::records();
    assert_eq!(person.press("ControlRight"), ["ControlRight…"]);
    assert_eq!(person.press("KeyK"), ["ControlRight+KeyK…"]);
    assert_eq!(person.press("KeyK"), NONE);
    assert_eq!(person.release("KeyK"), NONE);
    assert_eq!(person.release("ControlRight"), ["ControlRight+KeyK"]);
    assert_eq!(person.press("Mouse5"), ["Mouse5…"]);
    assert_eq!(person.release("Mouse5"), ["Mouse5"]);
    assert_eq!(person.press("KeyA+KeyB"), ["KeyA…", "unusable"]);
    assert_eq!(person.release("KeyA+KeyB"), ["unusable"]);
    assert_eq!(person.press("ShiftLeft"), ["ShiftLeft…"]);
}

#[test]
fn tab_goes_on_and_takes_nothing_with_it() {
    let mut person = Person::records();
    person.press("F9");
    person.release("F9");
    person.hears();
    assert_eq!(person.press("Tab"), ["F9"]);
    assert_eq!(person.release("Tab"), NONE);
    assert_eq!(person.press("ShiftLeft+Tab"), ["ShiftLeft…", "F9"]);
    assert_eq!(person.release("ShiftLeft+Tab"), NONE);
    assert_eq!(person.press("F8"), ["F8…"]);

    let mut person = Person::records();
    assert_eq!(person.press("Tab"), ["nothing"]);
}

#[test]
fn escape_and_another_window_end_a_recording_and_nothing_is_read_after() {
    let mut person = Person::records();
    person.press("KeyA");
    assert_eq!(person.press("Escape"), ["not recording"]);
    assert_eq!(person.press("KeyB"), NONE);
    assert_eq!(person.look(), NONE);

    let mut person = Person::records();
    person.desk.held.is_behind = true;
    assert_eq!(person.press("KeyA"), ["not recording"]);
    assert_eq!(person.press("KeyB"), NONE);

    let mut person = Person::records();
    person.desk.held.is_behind = true;
    assert_eq!(person.look(), ["not recording"]);
}

#[test]
fn a_recording_hears_no_other_program_and_nothing_held_before() {
    let mut person = Person::default();
    // The key that pressed the button which began it.
    person.desk.press("Enter");
    person.wants(Wanted::Recording);
    assert_eq!(person.hears(), ["ready false"]);
    assert_eq!(person.press("Enter"), NONE);
    assert_eq!(person.release("Enter"), NONE);
    person.desk.inject("KeyK");
    assert_eq!(person.hears(), NONE);
    assert_eq!(person.press("KeyK"), ["KeyK…"]);
    // Let go in a window that nobody may look into.
    person.desk.slip("KeyK");
    assert_eq!(person.look(), ["KeyK"]);
}

#[test]
fn nobody_hears_a_computer_that_refuses() {
    let mut person = Person::default();
    person.desk.is_refused = true;
    person.listens(&[(Action::Mute, "KeyM")]);
    assert_eq!(person.hears(), ["failed"]);
    assert_eq!(person.press("KeyM"), NONE);
}
