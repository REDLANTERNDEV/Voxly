//! What holds for every control, tried on the gallery, which has them all.

use std::time::Duration;

use gpui::{
    Entity, KeyUpEvent, Keystroke, Modifiers, Pixels, Point, TestAppContext, VisualTestContext,
    point, px, size,
};
use serde_json::Value;

use super::notices::{Notice, Notices, Tone};
use crate::{gallery::Gallery, listen_to_keys, settings, web::words};

const CONTROLS: [&str; 7] = [
    "Button",
    "Switch",
    "CheckBox",
    "Slider",
    "TextInput",
    "MultilineTextInput",
    "PasswordInput",
];

fn gallery(cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(|cx| {
        settings::start(None, Some("en"), cx);
        cx.set_reduce_motion(true);
        listen_to_keys(cx);
    });
    let (_, cx) = cx.add_window_view(Gallery::new);
    cx.simulate_resize(size(px(1180.), px(2400.)));
    cx.update(|window, _| window.activate_window());
    cx.simulate_accessibility_activation();
    cx
}

fn tree(cx: &mut VisualTestContext) -> Value {
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    serde_json::from_str(&tree.unwrap()).unwrap()
}

fn pass(cx: &mut VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

/// The controls of the last frame: role, name and what can be done with it.
fn controls(cx: &mut VisualTestContext) -> Vec<Value> {
    let tree = tree(cx);
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes
        .map(|node| node["aria"].clone())
        .filter(|aria| CONTROLS.contains(&aria["role"].as_str().unwrap_or_default()))
        .collect()
}

#[gpui::test]
fn every_control_has_a_name_and_a_focus_mark(cx: &mut TestAppContext) {
    let cx = gallery(cx);
    let controls = controls(cx);
    for role in CONTROLS {
        assert!(controls.iter().any(|it| it["role"] == role), "{role}");
    }
    for control in &controls {
        let name = control["label"].as_str().unwrap_or_default();
        assert!(!name.is_empty(), "{control}");
    }
    // A disabled control is read out, but cannot be reached.
    let usable = controls
        .iter()
        .filter(|it| it["on_action"].is_array())
        .count();
    assert!(usable < controls.len());

    let mut marks = Vec::new();
    for _ in 0..usable {
        cx.simulate_keystrokes("tab");
        let mark = cx.debug_bounds("focus").expect("no focus mark");
        assert!(!marks.contains(&mark), "{mark:?} twice");
        marks.push(mark);
    }
    cx.simulate_keystrokes("tab");
    assert_eq!(cx.debug_bounds("focus"), Some(marks[0]), "not all, or more");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(cx.debug_bounds("focus"), marks.last().copied());
}

#[gpui::test]
fn a_pointer_leaves_no_focus_mark(cx: &mut TestAppContext) {
    let cx = gallery(cx);
    cx.simulate_keystrokes("tab");
    let first = cx.debug_bounds("focus").unwrap();
    cx.simulate_click(first.center(), Modifiers::default());
    assert_eq!(cx.debug_bounds("focus"), None);
}

#[gpui::test]
fn keys_turn_a_switch_and_move_a_slider(cx: &mut TestAppContext) {
    let cx = gallery(cx);
    let of = |cx: &mut VisualTestContext, role: &str| {
        let controls = controls(cx);
        controls.into_iter().find(|it| it["role"] == role).unwrap()
    };
    let focused_role = |cx: &mut VisualTestContext| {
        let tree = tree(cx);
        let focus = tree["gpui_focus"].as_str().unwrap_or_default();
        let role = tree["nodes"][focus]["aria"]["role"].clone();
        role.as_str().unwrap_or_default().to_string()
    };
    for (role, key) in [("Switch", "space"), ("Slider", "right")] {
        let before = of(cx, role);
        for _ in 0..100 {
            if focused_role(cx) == role {
                break;
            }
            cx.simulate_keystrokes("tab");
        }
        assert_eq!(focused_role(cx), role, "{}", tree(cx)["gpui_focus"]);
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        assert_ne!(of(cx, role), before, "{role}");
    }
}

#[gpui::test]
fn everything_that_opens_works_with_the_keyboard_alone(cx: &mut TestAppContext) {
    let cx = gallery(cx);
    let press = |cx: &mut VisualTestContext, key: &'static str| {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
        cx.run_until_parked();
    };
    let focused = |cx: &mut VisualTestContext| {
        let tree = tree(cx);
        let row = tree["active_descendant_focus"].as_str();
        let id = row.or(tree["gpui_focus"].as_str()).unwrap_or_default();
        let aria = &tree["nodes"][id]["aria"];
        let text = |key: &str| aria[key].as_str().unwrap_or_default().to_string();
        (text("role"), text("label"))
    };
    let open = |cx: &mut VisualTestContext| {
        let tree = tree(cx);
        let nodes = tree["nodes"].as_object().unwrap().values();
        let layers = nodes.filter(|node| {
            ["Dialog", "Menu"]
                .iter()
                .any(|it| node["aria"]["role"] == *it)
        });
        let names = layers.map(|node| node["aria"]["label"].as_str().unwrap().to_string());
        names.collect::<Vec<_>>()
    };
    for (opener, name, first) in [
        ("Actions for Şule", "Actions for Şule", "Profile"),
        ("Profile", "Profile", "Nickname"),
        ("Change nickname", "Change nickname", "Nickname"),
        ("Rename channel", "Rename channel", "Channel name"),
        ("Kick from server", "Kick Şule?", "Cancel"),
        (
            "Delete server",
            "Delete Voxly?",
            "Type the exact name to confirm",
        ),
        ("Music", "Music", "Close"),
    ] {
        for _ in 0..100 {
            if focused(cx) == ("Button".into(), opener.into()) {
                break;
            }
            press(cx, "tab");
        }
        press(cx, "enter");
        assert_eq!(open(cx), [name], "from {opener}");
        assert_eq!(focused(cx).1, first);
        press(cx, "escape");
        assert!(open(cx).is_empty(), "{name} stays");
        assert_eq!(focused(cx).1, opener);
    }
}

const AWAY: Point<Pixels> = point(px(800.), px(700.));

fn notice(id: &'static str, lasts: Option<u64>) -> Notice {
    Notice {
        id,
        tone: Tone::Danger,
        title: words::NOTIFICATION_VOICE_ERROR_TITLE,
        message: words::VOICE_NOTICE_ROOM_GONE,
        lasts: lasts.map(Duration::from_secs),
        action: None,
    }
}

/// What the screen reader is told about the cards, from the top.
fn cards(cx: &mut VisualTestContext) -> Vec<String> {
    let tree = tree(cx);
    let nodes = tree["nodes"].as_object().unwrap();
    let mut cards: Vec<_> = nodes
        .values()
        .filter(|node| node["aria"]["role"] == "Alert")
        .map(|node| node["element_id"].as_str().unwrap().to_string())
        .collect();
    cards.sort();
    cards
}

fn notices(cx: &mut TestAppContext) -> (Entity<Notices>, &mut VisualTestContext) {
    cx.update(|cx| settings::start(None, Some("en"), cx));
    let (notices, cx) = cx.add_window_view(|_, _| Notices::default());
    cx.simulate_accessibility_activation();
    // It starts in the corner, where the first card will be.
    cx.simulate_mouse_move(AWAY, None, Modifiers::default());
    (notices, cx)
}

#[gpui::test]
fn a_notice_goes_when_its_time_is_up(cx: &mut TestAppContext) {
    let (notices, cx) = notices(cx);
    notices.update(cx, |notices, cx| {
        notices.push(notice("stays", None), cx);
        notices.push(notice("goes", Some(5)), cx);
    });
    assert_eq!(cards(cx).len(), 2);
    pass(cx, Duration::from_millis(4900));
    assert_eq!(cards(cx).len(), 2);
    pass(cx, Duration::from_millis(200));
    pass(cx, Duration::from_millis(200));
    assert_eq!(cards(cx), [r#"Name("stays")"#]);
}

#[gpui::test]
fn a_notice_that_happens_again_is_counted_and_starts_over(cx: &mut TestAppContext) {
    let (notices, cx) = notices(cx);
    let push = |cx: &mut VisualTestContext| {
        notices.update(cx, |notices, cx| notices.push(notice("again", Some(5)), cx));
        cx.run_until_parked();
    };
    push(cx);
    pass(cx, Duration::from_secs(4));
    push(cx);
    pass(cx, Duration::from_secs(4));
    assert_eq!(cards(cx).len(), 1);
    assert!(tree(cx).to_string().contains("2 times"), "{}", tree(cx));
    // Again while it leaves: it stays after all.
    pass(cx, Duration::from_millis(1050));
    push(cx);
    pass(cx, Duration::from_secs(1));
    assert_eq!(cards(cx).len(), 1);
    pass(cx, Duration::from_millis(4100));
    pass(cx, Duration::from_millis(200));
    assert!(cards(cx).is_empty());
}

#[gpui::test]
fn a_notice_waits_while_someone_reads_it(cx: &mut TestAppContext) {
    let (notices, cx) = notices(cx);
    notices.update(cx, |notices, cx| notices.push(notice("read", Some(5)), cx));
    cx.run_until_parked();
    let over = point(px(100.), px(20.));
    cx.simulate_mouse_move(over, None, Modifiers::default());
    cx.run_until_parked();
    pass(cx, Duration::from_secs(60));
    assert_eq!(cards(cx).len(), 1);
    cx.simulate_mouse_move(AWAY, None, Modifiers::default());
    cx.run_until_parked();
    pass(cx, Duration::from_millis(5100));
    pass(cx, Duration::from_millis(200));
    assert!(cards(cx).is_empty());
}

#[gpui::test]
fn nothing_moves_with_less_motion(cx: &mut TestAppContext) {
    let cx = gallery(cx);
    let frames = |cx: &mut VisualTestContext| {
        let before = tree(cx)["frame"]["frame_number"].clone();
        for _ in 0..10 {
            pass(cx, Duration::from_millis(100));
        }
        (before, tree(cx)["frame"]["frame_number"].clone())
    };
    let (before, after) = frames(cx);
    assert_eq!(before, after);
    cx.update(|window, cx| {
        cx.set_reduce_motion(false);
        window.refresh();
    });
    let (before, after) = frames(cx);
    assert_ne!(before, after, "the test cannot see motion");
}
