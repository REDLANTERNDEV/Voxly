//! What a member does to a field, and what they then see.

use std::cell::Cell;

use gpui::{
    ClipboardItem, Entity, Keystroke, MouseDownEvent, MouseUpEvent, OperatingSystem, PlatformInfo,
    PlatformInput, PlatformTarget, TestAppContext, VisualTestContext, size,
};

use super::*;
use crate::{listen_to_keys, settings, web::words};

struct Page(Entity<Field>);

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p(px(20.))
            .text_size(px(14.))
            .child(div().w(px(300.)).child(self.0.clone()))
            .child(div().id("next").tab_index(0).size(px(20.)))
    }
}

/// A focused field in a window.
fn open<'a>(
    kind: Kind,
    text: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Field>, &'a mut VisualTestContext) {
    cx.set_platform_info(PlatformInfo {
        os: OperatingSystem::Windows,
        target: PlatformTarget::Native,
    });
    cx.update(|cx| {
        settings::start(None, Some("en"), cx);
        listen_to_keys(cx);
    });
    let (page, cx) = cx.add_window_view(|window, cx| {
        Page(cx.new(|cx| Field::new(kind, words::CHANNEL_NAME, window, cx)))
    });
    let field = page.read_with(cx, |page, _| page.0.clone());
    cx.simulate_resize(size(px(600.), px(500.)));
    field.update_in(cx, |field, window, cx| {
        window.activate_window();
        field.set(text, cx);
        field.focus(window, cx);
    });
    cx.run_until_parked();
    (field, cx)
}

/// The text as Windows is told of it: `|` is the caret, `[ ]` the selection and `{ }`
/// what an input method is still composing.
fn seen(field: &Entity<Field>, cx: &mut VisualTestContext) -> String {
    field.update_in(cx, |field, window, cx| {
        let text: Vec<u16> = field.text().encode_utf16().collect();
        let selected = field.selected_text_range(true, window, cx).unwrap();
        let marked = field.marked_text_range(window, cx);
        let caret = if selected.reversed {
            selected.range.start
        } else {
            selected.range.end
        };
        let mut seen = String::new();
        let mut from = 0;
        for at in 0..=text.len() {
            let mut signs = String::new();
            if !selected.range.is_empty() && at == selected.range.end && caret != at {
                signs.push(']');
            }
            if let Some(marked) = &marked
                && at == marked.start
            {
                signs.push('{');
            }
            if !selected.range.is_empty() && at == selected.range.start {
                signs.push('[');
            }
            if at == caret {
                signs.push('|');
            }
            if !selected.range.is_empty() && at == selected.range.end && caret == at {
                signs.push(']');
            }
            if let Some(marked) = &marked
                && at == marked.end
            {
                signs.push('}');
            }
            if !signs.is_empty() {
                seen += &String::from_utf16(&text[from..at]).expect("a character was cut");
                seen += &signs;
                from = at;
            }
        }
        seen + &String::from_utf16(&text[from..]).unwrap()
    })
}

/// Types the keys and says what is seen after each.
#[track_caller]
fn keys<const N: usize>(
    field: &Entity<Field>,
    cx: &mut VisualTestContext,
    steps: [(&str, &str); N],
) {
    for (key, expected) in steps {
        cx.simulate_keystrokes(key);
        assert_eq!(seen(field, cx), expected, "after {key}");
    }
}

#[gpui::test]
fn a_member_types_and_deletes_whole_characters(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "", cx);
    cx.simulate_input("ab");
    assert_eq!(seen(&field, cx), "ab|");
    keys(
        &field,
        cx,
        [("backspace", "a|"), ("backspace", "|"), ("backspace", "|")],
    );

    // A family joined of three people, a flag of two letters, a waving hand with a skin
    // colour, and an `e` with two marks on it.
    let whole = ["👩‍👩‍👧", "🇹🇷", "👋🏽", "e\u{302}\u{301}"];
    field.update(cx, |field, cx| field.set(&whole.concat(), cx));
    let [family, flag, hand, letter] = whole;
    keys(
        &field,
        cx,
        [
            ("home", &format!("|{family}{flag}{hand}{letter}")),
            ("right", &format!("{family}|{flag}{hand}{letter}")),
            ("right", &format!("{family}{flag}|{hand}{letter}")),
            ("delete", &format!("{family}{flag}|{letter}")),
            ("right", &format!("{family}{flag}{letter}|")),
            ("right", &format!("{family}{flag}{letter}|")),
            ("left", &format!("{family}{flag}|{letter}")),
            ("backspace", &format!("{family}|{letter}")),
            ("backspace", &format!("|{letter}")),
            ("delete", "|"),
            ("delete", "|"),
        ],
    );
}

#[gpui::test]
fn shift_selects_and_typing_replaces_it(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "günaydın", cx);
    keys(
        &field,
        cx,
        [
            ("end", "günaydın|"),
            ("shift-left", "günaydı[|n]"),
            ("shift-left", "günayd[|ın]"),
            ("shift-right", "günaydı[|n]"),
            // Without Shift the caret goes to that end of the selection, and no further.
            ("left", "günaydı|n"),
            ("shift-home", "[|günaydı]n"),
            ("right", "günaydı|n"),
            ("shift-end", "günaydı[n|]"),
            ("ctrl-a", "[günaydın|]"),
            ("shift-left", "[günaydı|]n"),
            ("x", "x|n"),
            ("ctrl-a", "[xn|]"),
            ("backspace", "|"),
        ],
    );
}

#[gpui::test]
fn control_moves_selects_and_deletes_by_words(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "Ankara'da  kal, 3.5 🎉👩‍👩‍👧 son", cx);
    let stops = [
        "|Ankara'da  kal, 3.5 🎉👩‍👩‍👧 son",
        "Ankara'da  |kal, 3.5 🎉👩‍👩‍👧 son",
        "Ankara'da  kal|, 3.5 🎉👩‍👩‍👧 son",
        "Ankara'da  kal, |3.5 🎉👩‍👩‍👧 son",
        "Ankara'da  kal, 3.5 |🎉👩‍👩‍👧 son",
        "Ankara'da  kal, 3.5 🎉|👩‍👩‍👧 son",
        "Ankara'da  kal, 3.5 🎉👩‍👩‍👧 |son",
        "Ankara'da  kal, 3.5 🎉👩‍👩‍👧 son|",
    ];
    cx.simulate_keystrokes("home");
    assert_eq!(seen(&field, cx), stops[0]);
    for stop in &stops[1..] {
        keys(&field, cx, [("ctrl-right", stop)]);
    }
    for stop in stops[..7].iter().rev() {
        keys(&field, cx, [("ctrl-left", stop)]);
    }
    keys(
        &field,
        cx,
        [
            ("ctrl-shift-right", "[Ankara'da  |]kal, 3.5 🎉👩‍👩‍👧 son"),
            ("ctrl-end", "Ankara'da  kal, 3.5 🎉👩‍👩‍👧 son|"),
            ("ctrl-backspace", "Ankara'da  kal, 3.5 🎉👩‍👩‍👧 |"),
            ("ctrl-backspace", "Ankara'da  kal, 3.5 🎉|"),
            ("ctrl-backspace", "Ankara'da  kal, 3.5 |"),
            ("ctrl-home", "|Ankara'da  kal, 3.5 "),
            ("ctrl-delete", "|kal, 3.5 "),
            ("ctrl-delete", "|, 3.5 "),
            ("ctrl-delete", "|3.5 "),
        ],
    );
    // A letter and its marks are never parted, and dots in a row are one stop.
    field.update(cx, |field, cx| field.set("ne\u{301}... s\u{327}u", cx));
    keys(
        &field,
        cx,
        [
            ("end", "ne\u{301}... s\u{327}u|"),
            ("ctrl-backspace", "ne\u{301}... |"),
            ("ctrl-backspace", "ne\u{301}|"),
            ("ctrl-backspace", "|"),
        ],
    );
}

#[gpui::test]
fn undo_goes_back_word_by_word(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "", cx);
    cx.simulate_input("bir iki");
    keys(
        &field,
        cx,
        [
            ("ctrl-z", "bir |"),
            ("ctrl-z", "|"),
            ("ctrl-z", "|"),
            ("ctrl-y", "bir |"),
            ("ctrl-shift-z", "bir iki|"),
            ("ctrl-y", "bir iki|"),
            // Deleting is another step than typing, and a move ends a step.
            ("backspace", "bir ik|"),
            ("backspace", "bir i|"),
            ("home", "|bir i"),
            ("x", "x|bir i"),
            ("y", "xy|bir i"),
            ("ctrl-z", "|bir i"),
            ("ctrl-z", "bir iki|"),
            // What was selected is selected again.
            ("ctrl-shift-left", "bir [|iki]"),
            ("z", "bir z|"),
            ("ctrl-z", "bir [|iki]"),
            ("backspace", "bir |"),
            ("ctrl-z", "bir [|iki]"),
            // Something new: there is nothing to do again.
            ("q", "bir q|"),
            ("ctrl-y", "bir q|"),
        ],
    );
}

#[gpui::test]
fn the_clipboard_takes_and_gives_text(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "bir 👋🏽 iki", cx);
    let clipboard = |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|it| it.text());
    let copy = |cx: &mut VisualTestContext, text: &str| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
    };
    keys(
        &field,
        cx,
        [("end", "bir 👋🏽 iki|"), ("ctrl-c", "bir 👋🏽 iki|")],
    );
    assert_eq!(clipboard(cx), None, "nothing was selected");
    keys(
        &field,
        cx,
        [
            ("ctrl-shift-left", "bir 👋🏽 [|iki]"),
            ("ctrl-c", "bir 👋🏽 [|iki]"),
        ],
    );
    assert_eq!(clipboard(cx).as_deref(), Some("iki"));
    keys(
        &field,
        cx,
        [("home", "|bir 👋🏽 iki"), ("ctrl-v", "iki|bir 👋🏽 iki")],
    );
    keys(
        &field,
        cx,
        [("shift-end", "iki[bir 👋🏽 iki|]"), ("ctrl-x", "iki|")],
    );
    assert_eq!(clipboard(cx).as_deref(), Some("bir 👋🏽 iki"));
    keys(
        &field,
        cx,
        [
            ("ctrl-z", "iki[bir 👋🏽 iki|]"),
            ("ctrl-a", "[ikibir 👋🏽 iki|]"),
        ],
    );
    // One line stays one line.
    copy(cx, "\r\n bir\r\niki\tüç\u{7}\n");
    keys(
        &field,
        cx,
        [("ctrl-v", " bir iki üç|"), ("ctrl-z", "[ikibir 👋🏽 iki|]")],
    );

    let (field, cx) = open(Kind::Lines, "", cx);
    copy(cx, "bir\r\niki\rüç\t4\u{7}\n");
    keys(&field, cx, [("ctrl-v", "bir\niki\nüç\t4\n|")]);
    // The older keys of Windows.
    keys(
        &field,
        cx,
        [("ctrl-a", "[bir\niki\nüç\t4\n|]"), ("shift-delete", "|")],
    );
    keys(&field, cx, [("shift-insert", "bir\niki\nüç\t4\n|")]);
}

/// A key as Windows reports it: first the key, and then, unless something took it, the
/// character it types.
fn press(
    field: &Entity<Field>,
    cx: &mut VisualTestContext,
    key: &str,
    types: &str,
    held: Modifiers,
) {
    let event = KeyDownEvent {
        keystroke: Keystroke {
            modifiers: held,
            key: key.into(),
            key_char: (!types.is_empty()).then(|| types.into()),
        },
        is_held: false,
        prefer_character_input: held.control && held.alt,
    };
    let result = cx.update(|window, cx| window.dispatch_event(PlatformInput::KeyDown(event), cx));
    if result.propagate && !types.is_empty() {
        field.update_in(cx, |field, window, cx| {
            field.replace_text_in_range(None, types, window, cx);
        });
    }
    cx.run_until_parked();
}

#[gpui::test]
fn a_turkish_q_keyboard_types_every_letter(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "", cx);
    let none = Modifiers::default();
    let small = "qwertyuıopğüasdfghjklşizxcvbnmöç";
    let large = "QWERTYUIOPĞÜASDFGHJKLŞİZXCVBNMÖÇ";
    for (small, large) in small.chars().zip(large.chars()) {
        let key = small.to_string();
        press(&field, cx, &key, &key, none);
        press(&field, cx, &key, &large.to_string(), Modifiers::shift());
    }
    assert_eq!(
        field.read_with(cx, |field, _| field.text().to_string()),
        "qQwWeErRtTyYuUıIoOpPğĞüÜaAsSdDfFgGhHjJkKlLşŞiİzZxXcCvVbBnNmMöÖçÇ"
    );

    // AltGr is Control with Alt. With A it types a letter, and does not select everything.
    field.update(cx, |field, cx| field.set("", cx));
    let alt_gr = Modifiers {
        control: true,
        alt: true,
        ..none
    };
    for (key, types) in [
        ("q", "@"),
        ("e", "€"),
        ("t", "₺"),
        ("a", "æ"),
        ("s", "ß"),
        ("7", "{"),
    ] {
        press(&field, cx, key, types, alt_gr);
    }
    assert_eq!(seen(&field, cx), "@€₺æß{|");

    // A dead key types nothing until the letter it goes on.
    press(&field, cx, "^", "", Modifiers::shift());
    assert_eq!(seen(&field, cx), "@€₺æß{|");
    press(&field, cx, "a", "â", none);
    assert_eq!(seen(&field, cx), "@€₺æß{â|");
}

#[gpui::test]
fn the_caret_is_after_what_was_typed_also_when_it_joins(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "🇷!", cx);
    cx.simulate_keystrokes("home");
    field.update_in(cx, |field, window, cx| {
        field.replace_text_in_range(None, "🇹", window, cx);
    });
    assert_eq!(seen(&field, cx), "🇹🇷|!");
}

fn compose(field: &Entity<Field>, cx: &mut VisualTestContext, text: &str, caret: usize) {
    field.update_in(cx, |field, window, cx| {
        field.replace_and_mark_text_in_range(None, text, Some(caret..caret), window, cx);
    });
    cx.run_until_parked();
}

fn choose(field: &Entity<Field>, cx: &mut VisualTestContext, text: &str) {
    field.update_in(cx, |field, window, cx| {
        field.replace_text_in_range(None, text, window, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn nothing_cuts_a_composition_short(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "ab", cx);
    cx.simulate_keystrokes("home right");
    compose(&field, cx, "に", 1);
    assert_eq!(seen(&field, cx), "a{に|}b");
    compose(&field, cx, "にほん", 2);
    let composing = "a{にほ|ん}b";
    assert_eq!(seen(&field, cx), composing);

    // The input method uses these keys itself, and some reach the window all the same.
    for key in [
        "backspace",
        "delete",
        "left",
        "home",
        "enter",
        "escape",
        "tab",
        "ctrl-a",
        "ctrl-z",
        "ctrl-v",
    ] {
        cx.write_to_clipboard(ClipboardItem::new_string("x".into()));
        keys(&field, cx, [(key, composing)]);
    }
    // Someone else changes the name, and the window is drawn again.
    field.update(cx, |field, cx| field.set_saved("from elsewhere", cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(seen(&field, cx), composing);

    choose(&field, cx, "日本");
    assert_eq!(seen(&field, cx), "a日本|b");
    keys(&field, cx, [("ctrl-z", "a|b"), ("ctrl-y", "a日本|b")]);
}

#[gpui::test]
fn a_composition_can_replace_a_selection_or_come_to_nothing(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "ab", cx);
    // A Japanese input method says this with nothing composed.
    keys(&field, cx, [("ctrl-a", "[ab|]")]);
    choose(&field, cx, "");
    assert_eq!(seen(&field, cx), "[ab|]");

    compose(&field, cx, "か", 1);
    assert_eq!(seen(&field, cx), "{か|}");
    choose(&field, cx, "");
    assert_eq!(seen(&field, cx), "|");
    keys(&field, cx, [("ctrl-z", "[ab|]"), ("end", "ab|")]);

    // Nothing came of it, so there is nothing to undo.
    compose(&field, cx, "か", 1);
    compose(&field, cx, "", 0);
    assert_eq!(seen(&field, cx), "ab|");
    keys(&field, cx, [("ctrl-z", "ab|")]);

    // Leaving the field keeps what is there.
    compose(&field, cx, "か", 1);
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert_eq!(seen(&field, cx), "abか|");
}

#[gpui::test]
fn an_update_from_elsewhere_never_moves_the_caret(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "günaydın", cx);
    let update = |field: &Entity<Field>, cx: &mut VisualTestContext, text: &str| {
        field.update(cx, |field, cx| field.set_saved(text, cx));
        cx.run_until_parked();
        seen(field, cx)
    };
    cx.simulate_keystrokes("home right right right");
    // Nobody has touched it, so it shows what is there now.
    assert_eq!(update(&field, cx, "günlük"), "gün|lük");
    assert_eq!(update(&field, cx, "g👋🏽"), "g|👋🏽");
    assert_eq!(update(&field, cx, "a"), "a|");
    assert_eq!(update(&field, cx, "günlük"), "g|ünlük");

    // Once it is edited, what the member has written stays.
    keys(
        &field,
        cx,
        [("x", "gx|ünlük"), ("shift-right", "gx[ü|]nlük")],
    );
    assert_eq!(update(&field, cx, "gece"), "gx[ü|]nlük");
    assert!(field.read_with(cx, |field, _| field.edited()));
    keys(&field, cx, [("ctrl-z", "g|ünlük")]);

    // Reset shows what is saved by now.
    field.update(cx, |field, cx| field.reset(cx));
    assert_eq!(seen(&field, cx), "g|ece");
    assert!(!field.read_with(cx, |field, _| field.edited()));
}

#[gpui::test]
fn the_input_method_is_told_where_the_text_is(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "", cx);
    compose(&field, cx, "にほ", 2);
    let (first, second, box_) = field.update_in(cx, |field, window, cx| {
        let all = field.scroll.bounds();
        let mut of = |range| field.bounds_for_range(range, all, window, cx).unwrap();
        (of(0..1), of(1..2), all)
    });
    assert_eq!(first.right(), second.left());
    assert!(first.size.width > px(0.) && first.left() >= box_.left());
    assert!(box_.top() <= first.top() && first.bottom() <= box_.bottom());
    let at = |cx: &mut VisualTestContext, place| {
        field.update_in(cx, |field, window, cx| {
            field.character_index_for_point(place, window, cx)
        })
    };
    assert_eq!(at(cx, first.origin), Some(0));
    assert_eq!(at(cx, second.origin), Some(1));
}

/// Just before a character, counted as Windows does.
fn before(field: &Entity<Field>, cx: &mut VisualTestContext, at: usize) -> Point<Pixels> {
    field.update_in(cx, |field, window, cx| {
        let bounds = field.bounds_for_range(at..at, Bounds::default(), window, cx);
        bounds.unwrap().center()
    })
}

fn click(cx: &mut VisualTestContext, position: Point<Pixels>, times: usize, modifiers: Modifiers) {
    for click_count in 1..=times {
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        });
        if click_count < times {
            release(cx, position);
        }
    }
}

fn release(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.simulate_event(MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
}

#[gpui::test]
fn the_mouse_places_the_caret_and_selects(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "bir 👩‍👩‍👧 iki üç", cx);
    let none = Modifiers::default();
    // `iki` begins at 13: the family is eight long for Windows.
    let iki = before(&field, cx, 13);
    let nudge = |by: f32| iki + point(px(by), px(0.));
    // To the nearer side of a character.
    for (by, expected) in [
        (0., "bir 👩‍👩‍👧 |iki üç"),
        (3., "bir 👩‍👩‍👧 |iki üç"),
        (6., "bir 👩‍👩‍👧 i|ki üç"),
    ] {
        click(cx, nudge(by), 1, none);
        release(cx, nudge(by));
        assert_eq!(seen(&field, cx), expected);
    }
    // The pointer moves on without the button: nothing is selected.
    cx.simulate_mouse_move(nudge(100.), None, none);
    assert_eq!(seen(&field, cx), "bir 👩‍👩‍👧 i|ki üç");

    let end = before(&field, cx, 16);
    click(cx, end, 1, Modifiers::shift());
    release(cx, end);
    assert_eq!(seen(&field, cx), "bir 👩‍👩‍👧 i[ki|] üç");

    // Twice is a word, and dragging on adds whole words. Three times is all of the line.
    click(cx, nudge(6.), 2, none);
    assert_eq!(seen(&field, cx), "bir 👩‍👩‍👧 [iki|] üç");
    let last = before(&field, cx, 18);
    cx.simulate_mouse_move(last, MouseButton::Left, none);
    assert_eq!(seen(&field, cx), "bir 👩‍👩‍👧 [iki üç|]");
    let first = before(&field, cx, 1);
    cx.simulate_mouse_move(first, MouseButton::Left, none);
    assert_eq!(seen(&field, cx), "[|bir 👩‍👩‍👧 iki] üç");
    release(cx, first);
    click(cx, nudge(6.), 3, none);
    release(cx, nudge(6.));
    assert_eq!(seen(&field, cx), "[bir 👩‍👩‍👧 iki üç|]");

    // Dragging goes on outside the field.
    click(cx, iki, 1, none);
    cx.simulate_mouse_move(point(px(0.), px(0.)), MouseButton::Left, none);
    assert_eq!(seen(&field, cx), "[|bir 👩‍👩‍👧 ]iki üç");
    cx.simulate_mouse_move(point(px(590.), px(490.)), MouseButton::Left, none);
    assert_eq!(seen(&field, cx), "bir 👩‍👩‍👧 [iki üç|]");
    // It was let go outside the window, which nobody told us of.
    cx.simulate_mouse_move(first, None, none);
    cx.simulate_mouse_move(iki, MouseButton::Left, none);
    assert_eq!(seen(&field, cx), "bir 👩‍👩‍👧 [iki üç|]");
}

#[gpui::test]
fn the_other_button_keeps_a_selection_it_is_pressed_in(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "bir iki üç", cx);
    keys(
        &field,
        cx,
        [
            ("home", "|bir iki üç"),
            ("ctrl-shift-right", "[bir |]iki üç"),
        ],
    );
    let press = |cx: &mut VisualTestContext, at: Point<Pixels>| {
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    };
    let inside = before(&field, cx, 2);
    press(cx, inside);
    assert_eq!(seen(&field, cx), "[bir |]iki üç");
    let outside = before(&field, cx, 6);
    press(cx, outside);
    assert_eq!(seen(&field, cx), "bir ik|i üç");
}

#[gpui::test]
fn a_click_does_not_cut_a_composition_short(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "ab", cx);
    cx.simulate_keystrokes("end");
    compose(&field, cx, "にほん", 3);
    let start = before(&field, cx, 0);
    click(cx, start, 2, Modifiers::default());
    release(cx, start);
    assert_eq!(seen(&field, cx), "ab{にほん|}");
}

#[gpui::test]
fn up_and_down_keep_to_the_column(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Lines, "", cx);
    cx.simulate_input("uzun satır");
    keys(
        &field,
        cx,
        [
            ("enter", "uzun satır\n|"),
            ("k", "uzun satır\nk|"),
            ("enter", "uzun satır\nk\n|"),
        ],
    );
    cx.simulate_input("en uzun satır");
    keys(
        &field,
        cx,
        [
            ("ctrl-left", "uzun satır\nk\nen uzun |satır"),
            // Past the short line, and back to where it was.
            ("up", "uzun satır\nk|\nen uzun satır"),
            ("up", "uzun sat|ır\nk\nen uzun satır"),
            ("up", "|uzun satır\nk\nen uzun satır"),
            ("down", "uzun satır\nk|\nen uzun satır"),
            ("shift-down", "uzun satır\nk[\nen uzun |]satır"),
            ("shift-down", "uzun satır\nk[\nen uzun satır|]"),
            ("right", "uzun satır\nk\nen uzun satır|"),
            ("home", "uzun satır\nk\n|en uzun satır"),
            ("left", "uzun satır\nk|\nen uzun satır"),
            ("ctrl-right", "uzun satır\nk\n|en uzun satır"),
            ("backspace", "uzun satır\nk|en uzun satır"),
            ("ctrl-z", "uzun satır\nk\n|en uzun satır"),
        ],
    );
}

/// Where it was drawn.
fn caret(field: &Entity<Field>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    field.update_in(cx, |field, window, _| {
        field.rows(window).caret(field.spot()) + field.origin
    })
}

#[gpui::test]
fn a_long_line_wraps_and_its_rows_have_ends(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Lines, "", cx);
    let words = "aaaaaaaaa ".repeat(5);
    field.update(cx, |field, cx| field.set(&words, cx));
    cx.simulate_keystrokes("ctrl-home end");
    // Three words of ten fit in a row. The caret is at the end of the first row, which is
    // also the start of the second.
    let (first, second) = words.split_at(30);
    assert_eq!(seen(&field, cx), format!("{first}|{second}"));
    let top = |cx: &mut VisualTestContext| {
        caret(&field, cx).top() - field.read_with(cx, |it, _| it.origin.y)
    };
    let rows = |cx: &mut VisualTestContext| {
        field.update_in(cx, |field, window, _| field.rows(window).row_height)
    };
    let row = rows(cx);
    assert_eq!(top(cx), px(0.));
    cx.simulate_keystrokes("end");
    assert_eq!(top(cx), px(0.));
    cx.simulate_keystrokes("right left");
    assert_eq!(seen(&field, cx), format!("{first}|{second}"));
    assert_eq!(top(cx), row);
    cx.simulate_keystrokes("home");
    assert_eq!(seen(&field, cx), format!("{first}|{second}"));
    cx.simulate_keystrokes("up");
    assert_eq!(seen(&field, cx), format!("|{words}"));
}

#[gpui::test]
fn the_caret_is_always_in_sight(cx: &mut TestAppContext) {
    fn in_sight(field: &Entity<Field>, cx: &mut VisualTestContext) {
        let caret = caret(field, cx);
        let box_ = field.read_with(cx, |field, _| field.scroll.bounds());
        assert!(
            box_.left() <= caret.left()
                && caret.right() <= box_.right()
                && box_.top() <= caret.top()
                && caret.bottom() <= box_.bottom(),
            "{caret:?} is outside {box_:?}"
        );
    }
    let (line, cx) = open(Kind::Line, "", cx);
    cx.simulate_input(&"uzun bir ad ".repeat(8));
    for key in ["home", "end", "ctrl-left", "ctrl-a", "backspace"] {
        in_sight(&line, cx);
        cx.simulate_keystrokes(key);
    }
    in_sight(&line, cx);

    let (lines, cx) = open(Kind::Lines, "", cx);
    let height = |cx: &mut VisualTestContext| {
        lines.read_with(cx, |field, _| field.scroll.bounds().size.height)
    };
    let empty = height(cx);
    cx.simulate_keystrokes("a enter b");
    assert!(height(cx) > empty, "it grows with the text");
    for _ in 0..30 {
        cx.simulate_keystrokes("enter");
        in_sight(&lines, cx);
    }
    assert!(height(cx) <= px(140.), "but not for ever");
    for key in [
        "ctrl-home",
        "pagedown",
        "pagedown",
        "pageup",
        "ctrl-end",
        "up",
    ] {
        cx.simulate_keystrokes(key);
        in_sight(&lines, cx);
    }

    // Someone reads further up: an update leaves them there.
    cx.simulate_keystrokes("ctrl-end");
    lines.update(cx, |field, _| field.scroll.set_offset(Point::default()));
    lines.update(cx, |field, cx| field.set_saved("from elsewhere", cx));
    cx.run_until_parked();
    assert_eq!(
        lines.read_with(cx, |field, _| field.scroll.offset().y),
        px(0.)
    );
}

fn node(cx: &mut VisualTestContext, role: &str) -> serde_json::Value {
    cx.run_until_parked();
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let node = nodes.values().find(|node| node["aria"]["role"] == role);
    node.unwrap_or_else(|| panic!("no {role} in {tree:#}"))["aria"].clone()
}

#[gpui::test]
fn a_secret_is_covered_until_it_is_revealed(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Secret, "gizli 👋🏽", cx);
    cx.simulate_accessibility_activation();
    let secret = node(cx, "PasswordInput");
    assert_eq!(secret["value"], "•••••••");
    assert_eq!(secret["label"], "Channel name");

    // It gives nothing away: not to the clipboard, not to the input method, and not where
    // its words are.
    keys(
        &field,
        cx,
        [
            ("ctrl-a", "[gizli 👋🏽|]"),
            ("ctrl-c", "[gizli 👋🏽|]"),
            ("ctrl-x", "[gizli 👋🏽|]"),
            ("ctrl-left", "|gizli 👋🏽"),
            ("ctrl-right", "gizli 👋🏽|"),
        ],
    );
    assert!(cx.read_from_clipboard().is_none());
    let told = field.update_in(cx, |field, window, cx| {
        field.text_for_range(0..5, &mut None, window, cx)
    });
    assert_eq!(told, None);
    let middle = before(&field, cx, 3);
    click(cx, middle, 2, Modifiers::default());
    release(cx, middle);
    assert_eq!(seen(&field, cx), "[gizli 👋🏽|]");

    // By keyboard to the button beside it, and back.
    cx.simulate_keystrokes("end tab space");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    assert_eq!(node(cx, "TextInput")["value"], "gizli 👋🏽");
    cx.simulate_keystrokes("shift-tab ctrl-left ctrl-c ctrl-shift-right ctrl-c");
    assert_eq!(seen(&field, cx), "gizli [👋🏽|]");
    let copied = cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(copied.as_deref(), Some("👋🏽"));
}

#[gpui::test]
fn a_screen_reader_hears_the_text_and_can_change_it(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Lines, "bir\niki", cx);
    cx.simulate_accessibility_activation();
    let lines = node(cx, "MultilineTextInput");
    assert_eq!(lines["value"], "bir\niki");
    assert_eq!(lines["label"], "Channel name");
    // The rows, with which it follows the caret.
    assert_eq!(node(cx, "TextRun")["value"], "bir\n");
    field.update(cx, |field, cx| field.set("", cx));
    assert_eq!(node(cx, "MultilineTextInput")["value"], "");
}

#[gpui::test]
fn tab_into_a_line_selects_it(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "bir iki", cx);
    keys(
        &field,
        cx,
        [
            ("end", "bir iki|"),
            ("tab", "bir iki|"),
            ("shift-tab", "[bir iki|]"),
        ],
    );
    // Coming back to the window is not coming to the field.
    keys(&field, cx, [("home", "|bir iki")]);
    cx.deactivate_window();
    cx.run_until_parked();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert_eq!(seen(&field, cx), "|bir iki");
    // A click places the caret.
    keys(&field, cx, [("tab", "|bir iki")]);
    let place = before(&field, cx, 4);
    click(cx, place, 1, Modifiers::default());
    release(cx, place);
    cx.run_until_parked();
    assert_eq!(seen(&field, cx), "bir |iki");

    let (field, cx) = open(Kind::Lines, "bir iki", cx);
    keys(
        &field,
        cx,
        [
            ("end", "bir iki|"),
            ("tab", "bir iki|"),
            ("shift-tab", "bir iki|"),
        ],
    );
}

#[gpui::test]
fn only_a_field_that_is_written_in_blinks(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Secret, "ışık", cx);
    cx.update(|window, cx| {
        cx.set_reduce_motion(false);
        window.blur(cx);
    });
    cx.run_until_parked();
    let drawn = |cx: &mut VisualTestContext| {
        let count = Rc::new(Cell::new(0));
        let counted = count.clone();
        let watch =
            cx.update(|_, cx| cx.observe(&field, move |_, _| counted.set(counted.get() + 1)));
        for _ in 0..4 {
            cx.executor().advance_clock(Duration::from_millis(600));
            cx.run_until_parked();
        }
        drop(watch);
        count.get()
    };
    // As when its text is revealed, or a screen reader fills it in.
    field.update(cx, |field, cx| field.moved(cx));
    cx.run_until_parked();
    assert_eq!(drawn(cx), 0);
    field.update_in(cx, |field, window, cx| field.focus(window, cx));
    cx.run_until_parked();
    assert!(drawn(cx) >= 4);
}

#[gpui::test]
fn a_screen_reader_can_fill_in_a_field_that_is_composed_in(cx: &mut TestAppContext) {
    let (field, cx) = open(Kind::Line, "", cx);
    compose(&field, cx, "にほんご", 12);
    field.update(cx, |field, cx| field.fill_in("a", cx));
    cx.run_until_parked();
    assert_eq!(seen(&field, cx), "a|");
    // It is one step of its own.
    keys(&field, cx, [("ctrl-z", "[にほんご|]"), ("ctrl-z", "|")]);
}

struct Two([Entity<Field>; 2]);

impl Render for Two {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.0.clone())
    }
}

/// Windows ends a composition only when the next place takes no text, and then says once
/// more what was composed, to whatever has the focus by then.
#[gpui::test]
fn what_is_composed_stays_in_its_field_when_the_focus_moves(cx: &mut TestAppContext) {
    let (first, cx) = open(Kind::Line, "", cx);
    let cx = &mut **cx;
    let (two, cx) = cx.add_window_view(|window, cx| {
        let field = |window: &mut Window, cx: &mut Context<Two>| {
            cx.new(|cx| Field::new(Kind::Line, words::CHANNEL_NAME, window, cx))
        };
        Two([field(window, cx), field(window, cx)])
    });
    drop(first);
    cx.update(|window, _| window.activate_window());
    let [first, second] = two.read_with(cx, |two, _| two.0.clone());
    first.update_in(cx, |field, window, cx| field.focus(window, cx));
    cx.run_until_parked();
    compose(&first, cx, "にほん", 9);
    second.update_in(cx, |field, window, cx| field.focus(window, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let takes_text = |cx: &mut VisualTestContext| {
        second.update_in(cx, |field, window, cx| field.accepts_text_input(window, cx))
    };
    assert!(!takes_text(cx));
    choose(&second, cx, "にほん");
    assert_eq!(
        first.read_with(cx, |field, _| field.text().to_string()),
        "にほん"
    );
    assert_eq!(
        second.read_with(cx, |field, _| field.text().to_string()),
        ""
    );
    // And then it does, also the same again.
    for _ in 0..2 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
    assert!(takes_text(cx));
    choose(&second, cx, "にほん");
    assert_eq!(
        second.read_with(cx, |field, _| field.text().to_string()),
        "にほん"
    );
}
