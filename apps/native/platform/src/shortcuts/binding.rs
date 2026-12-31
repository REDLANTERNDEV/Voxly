//! What a shortcut is made of: a key by its place on the keyboard, or a button of the mouse,
//! with the modifiers held beside it. Its written form is the one today's app uses.

/// A key by its place, whatever the keyboard's language makes of it. As Windows numbers them,
/// with 0x100 for the second of two alike. Function keys and mouse buttons have numbers of
/// their own above those.
pub(super) type Code = u16;

pub(super) const ESCAPE: Code = 0x01;
pub(super) const TAB: Code = 0x0f;
pub(super) const MIDDLE_BUTTON: Code = 0x203;
/// The number of a function key is this and what Windows calls the key.
const FUNCTION: Code = 0x300;
const F1: Code = FUNCTION + 0x70;
const F4: Code = F1 + 3;
const F24: Code = F1 + 23;
const DELETE: Code = 0x153;
/// Longer than any that can be made.
const LONGEST: usize = 160;

pub(super) const LEFT: u8 = 1;
pub(super) const RIGHT: u8 = 2;
/// Whichever side. Both are held only where a shortcut names both.
pub(super) const EITHER: u8 = 4;

/// Left and right, for each kind in the order they are written.
pub(super) const MODIFIERS: [[Code; 2]; 4] =
    [[0x1d, 0x11d], [0x38, 0x138], [0x2a, 0x36], [0x15b, 0x15c]];
const CONTROL: usize = 0;
const ALT: usize = 1;
const WINDOWS: usize = 3;

/// Written, and shown.
type Names = (&'static str, &'static str);

/// Whichever side, left, right.
const MODIFIER_NAMES: [[Names; 3]; 4] = [
    [
        ("Control", "Ctrl"),
        ("ControlLeft", "LCtrl"),
        ("ControlRight", "RCtrl"),
    ],
    [("Alt", "Alt"), ("AltLeft", "LAlt"), ("AltRight", "RAlt")],
    [
        ("Shift", "Shift"),
        ("ShiftLeft", "LShift"),
        ("ShiftRight", "RShift"),
    ],
    [
        ("Super", "Win"),
        ("MetaLeft", "LWin"),
        ("MetaRight", "RWin"),
    ],
];

const KEYS: [(Code, Names); 41] = [
    (0x39, ("Space", "Space")),
    (0x1c, ("Enter", "Enter")),
    (0x0e, ("Backspace", "Backspace")),
    (DELETE, ("Delete", "Delete")),
    (0x152, ("Insert", "Insert")),
    (0x147, ("Home", "Home")),
    (0x14f, ("End", "End")),
    (0x149, ("PageUp", "PageUp")),
    (0x151, ("PageDown", "PageDown")),
    (0x148, ("ArrowUp", "ArrowUp")),
    (0x150, ("ArrowDown", "ArrowDown")),
    (0x14b, ("ArrowLeft", "ArrowLeft")),
    (0x14d, ("ArrowRight", "ArrowRight")),
    (0x29, ("Backquote", "`")),
    (0x0c, ("Minus", "-")),
    (0x0d, ("Equal", "=")),
    (0x1a, ("BracketLeft", "[")),
    (0x1b, ("BracketRight", "]")),
    (0x2b, ("Backslash", "\\")),
    (0x56, ("IntlBackslash", "Intl \\")),
    (0x27, ("Semicolon", ";")),
    (0x28, ("Quote", "'")),
    (0x33, ("Comma", ",")),
    (0x34, ("Period", ".")),
    (0x35, ("Slash", "/")),
    (0x52, ("Numpad0", "Numpad 0")),
    (0x4f, ("Numpad1", "Numpad 1")),
    (0x50, ("Numpad2", "Numpad 2")),
    (0x51, ("Numpad3", "Numpad 3")),
    (0x4b, ("Numpad4", "Numpad 4")),
    (0x4c, ("Numpad5", "Numpad 5")),
    (0x4d, ("Numpad6", "Numpad 6")),
    (0x47, ("Numpad7", "Numpad 7")),
    (0x48, ("Numpad8", "Numpad 8")),
    (0x49, ("Numpad9", "Numpad 9")),
    (0x53, ("NumpadDecimal", "Numpad Decimal")),
    (0x4e, ("NumpadAdd", "Numpad Add")),
    (0x4a, ("NumpadSubtract", "Numpad Subtract")),
    (0x37, ("NumpadMultiply", "Numpad Multiply")),
    (0x135, ("NumpadDivide", "Numpad Divide")),
    (0x11c, ("NumpadEnter", "Numpad Enter")),
];

/// From A to Z.
const LETTERS: [Code; 26] = [
    0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19,
    0x10, 0x13, 0x1f, 0x14, 0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c,
];
/// From 0 to 9.
const DIGITS: [Code; 10] = [0x0b, 2, 3, 4, 5, 6, 7, 8, 9, 0x0a];

/// How Windows' hook names a key, as one number. `None` for one that no hand pressed: AltGr
/// comes with a left Control that is not there.
#[cfg(any(windows, test))]
pub(super) fn observed(scan: u32, is_extended: bool, virtual_key: u32) -> Option<Code> {
    match virtual_key {
        _ if scan & 0x200 != 0 => None,
        0x70..=0x87 => Some(FUNCTION + virtual_key as Code),
        // The hook takes the right Shift for the second of two alike.
        0xa1 => Some(MODIFIERS[2][1]),
        _ => Some(scan as Code & 0xff | if is_extended { 0x100 } else { 0 }),
    }
}

/// Which side button it is, from what Windows says beside it.
#[cfg(any(windows, test))]
pub(super) fn side_button(about: u32) -> Option<Code> {
    match about >> 16 {
        1 => Some(MIDDLE_BUTTON + 1),
        2 => Some(MIDDLE_BUTTON + 2),
        _ => None,
    }
}

/// Of any key that has a name here, for whoever only pretends to press one.
#[cfg(any(test, feature = "pretend"))]
pub(super) fn code_of(name: &str) -> Option<Code> {
    match name {
        "Escape" => return Some(ESCAPE),
        "Tab" => return Some(TAB),
        _ => {}
    }
    let sides = MODIFIER_NAMES.iter().zip(MODIFIERS);
    let mut sides =
        sides.flat_map(|(names, codes)| [(names[1].0, codes[0]), (names[2].0, codes[1])]);
    let side = sides.find(|(side, _)| *side == name);
    side.map_or_else(|| code(name), |(_, code)| Some(code))
}

/// What Windows calls a modifier, a function key or a mouse button. The others depend on the
/// keyboard's language.
#[cfg(any(windows, test))]
pub(super) fn fixed_name(code: Code) -> Option<u16> {
    const NAMES: [[u16; 2]; 4] = [[0xa2, 0xa3], [0xa4, 0xa5], [0xa0, 0xa1], [0x5b, 0x5c]];
    if let Some((kind, side)) = modifier(code) {
        return Some(NAMES[kind][side]);
    }
    match code {
        MIDDLE_BUTTON..=0x205 => Some(code - MIDDLE_BUTTON + 4),
        F1..=F24 => Some(code - FUNCTION),
        _ => None,
    }
}

/// Which kind it is, and which side.
pub(super) fn modifier(code: Code) -> Option<(usize, usize)> {
    let mut kinds = MODIFIERS.iter().enumerate();
    kinds.find_map(|(kind, sides)| Some((kind, sides.iter().position(|it| *it == code)?)))
}

pub(super) fn is_mouse(code: Code) -> bool {
    (MIDDLE_BUTTON..=0x205).contains(&code)
}

/// Written, and shown. `mouse` is the member's word for one.
fn names(code: Code, mouse: &str) -> Option<(String, String)> {
    if let Some((_, (written, shown))) = KEYS.iter().find(|(key, _)| *key == code) {
        return Some(((*written).into(), (*shown).into()));
    }
    if let Some(at) = LETTERS.iter().position(|key| *key == code) {
        let letter = char::from(b'A' + at as u8);
        return Some((format!("Key{letter}"), letter.into()));
    }
    if let Some(digit) = DIGITS.iter().position(|key| *key == code) {
        return Some((format!("Digit{digit}"), digit.to_string()));
    }
    if is_mouse(code) {
        let button = code - 0x200;
        return Some((format!("Mouse{button}"), format!("{mouse} {button}")));
    }
    let function = (F1..=F24).contains(&code).then(|| code - F1 + 1)?;
    Some((format!("F{function}"), format!("F{function}")))
}

fn code(written: &str) -> Option<Code> {
    let keys = KEYS.iter().map(|(code, _)| *code);
    let all = keys.chain(LETTERS).chain(DIGITS);
    let mut all = all.chain(MIDDLE_BUTTON..=0x205).chain(F1..=F24);
    all.find(|code| names(*code, "").is_some_and(|(name, _)| name == written))
}

/// A shortcut that can be used. It says which keys somebody chose, so it has no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Binding {
    /// None for modifiers alone.
    pub(super) key: Option<Code>,
    /// For each kind none, `LEFT` and `RIGHT`, or `EITHER`.
    pub(super) modifiers: [u8; 4],
}

impl Binding {
    /// From its written form.
    pub fn read(written: &str) -> Option<Self> {
        if written.len() > LONGEST {
            return None;
        }
        let mut modifiers = [0; 4];
        let mut key = None;
        let mut least = 0;
        for part in written.split('+') {
            if key.is_some() {
                return None;
            }
            let side = MODIFIER_NAMES.iter().enumerate().find_map(|(kind, names)| {
                let at = names.iter().position(|(name, _)| *name == part)?;
                Some((kind, at))
            });
            let Some((kind, at)) = side else {
                key = Some(code(part)?);
                continue;
            };
            // In order, and whichever side goes with neither of them.
            let place = kind * 3 + at;
            let is_beside_either = at > 0 && modifiers[kind] == EITHER;
            if place < least || is_beside_either {
                return None;
            }
            least = place + 1;
            modifiers[kind] |= [EITHER, LEFT, RIGHT][at];
        }
        Self::new(key, modifiers)
    }

    /// From the keys that were held together. Each says its side.
    pub(super) fn held(codes: &[Code]) -> Option<Self> {
        let mut modifiers = [0; 4];
        let mut key = None;
        for code in codes {
            if let Some((kind, side)) = modifier(*code) {
                modifiers[kind] |= [LEFT, RIGHT][side];
            } else if key.replace(*code).is_some() {
                return None;
            }
        }
        if let Some(key) = key {
            names(key, "")?;
        }
        Self::new(key, modifiers)
    }

    /// Windows keeps some for itself.
    fn new(key: Option<Code>, modifiers: [u8; 4]) -> Option<Self> {
        let holds = |kind: usize| modifiers[kind] != 0;
        let is_reserved = match key {
            None => modifiers == [0; 4],
            Some(key) => {
                holds(WINDOWS) && !is_mouse(key)
                    || holds(CONTROL) && holds(ALT) && key == DELETE
                    || holds(ALT) && key == F4
            }
        };
        (!is_reserved).then_some(Self { key, modifiers })
    }

    /// Its parts, written and shown.
    fn parts(&self, mouse: &str) -> impl Iterator<Item = (String, String)> {
        let kinds = self.modifiers.iter().zip(MODIFIER_NAMES);
        let modifiers = kinds.flat_map(|(held, names)| {
            [EITHER, LEFT, RIGHT]
                .into_iter()
                .zip(names)
                .filter(move |(side, _)| held & side != 0)
                .map(|(_, (written, shown))| (written.into(), shown.into()))
        });
        modifiers.chain(self.key.and_then(|key| names(key, mouse)))
    }

    /// As it is saved.
    pub fn written(&self) -> String {
        let parts: Vec<_> = self.parts("").map(|(written, _)| written).collect();
        parts.join("+")
    }

    /// As the member reads it. `mouse` is their word for one.
    pub fn shown(&self, mouse: &str) -> String {
        let parts: Vec<_> = self.parts(mouse).map(|(_, shown)| shown).collect();
        parts.join(" + ")
    }

    /// Whether one press could mean both.
    pub fn overlaps(&self, other: &Self) -> bool {
        let shares = |(mine, its): (&u8, &u8)| {
            let either = *mine == EITHER || *its == EITHER;
            mine == its || *mine != 0 && *its != 0 && (either || mine & its != 0)
        };
        self.key == other.key && self.modifiers.iter().zip(&other.modifiers).all(shares)
    }
}

/// Whether those held are what is asked for, whatever else is.
pub(super) fn has(asked: u8, held: u8) -> bool {
    match asked {
        EITHER => held != 0,
        _ => held & asked == asked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(written: &str) -> Binding {
        Binding::read(written).unwrap_or_else(|| panic!("{written} cannot be used"))
    }

    #[test]
    fn every_shortcut_of_todays_app_is_read_and_written_alike() {
        let mut all: Vec<String> = KEYS.iter().map(|(_, (name, _))| (*name).into()).collect();
        all.extend(('A'..='Z').map(|letter| format!("Key{letter}")));
        all.extend((0..=9).map(|digit| format!("Digit{digit}")));
        all.extend((1..=24).map(|number| format!("F{number}")));
        all.extend((3..=5).map(|button| format!("Mouse{button}")));
        all.extend(MODIFIER_NAMES.iter().flatten().map(|it| it.0.into()));
        let more = [
            "Control+Shift+KeyM",
            "ControlLeft+ControlRight+AltRight+Space",
            "ShiftLeft+Mouse4",
            "Super+Mouse5",
            "MetaLeft+MetaRight",
        ];
        all.extend(more.map(String::from));
        for written in all {
            assert!(read(&written).written() == written, "{written}");
        }
    }

    /// The same numbers as in today's app, which has its own copy of them.
    #[test]
    fn keys_have_the_places_that_windows_gives_them() {
        for (written, scan, is_extended, name) in [
            ("KeyA", 0x1e, false, 0x41),
            ("KeyM", 0x32, false, 0x4d),
            ("KeyZ", 0x2c, false, 0x5a),
            ("Digit0", 0x0b, false, 0x30),
            ("Digit1", 0x02, false, 0x31),
            ("Digit9", 0x0a, false, 0x39),
            ("Enter", 0x1c, false, 13),
            ("NumpadEnter", 0x1c, true, 13),
            ("Numpad1", 0x4f, false, 0x23),
            ("End", 0x4f, true, 0x23),
            ("F1", 0x3b, false, 0x70),
            ("F24", 0, true, 0x87),
            ("ControlLeft", 0x1d, false, 0xa2),
            ("ControlRight", 0x1d, true, 0xa3),
            ("AltRight", 0x38, true, 0xa5),
            ("ShiftLeft", 0x2a, false, 0xa0),
            ("ShiftRight", 0x36, false, 0xa1),
            // So the hook tells it.
            ("ShiftRight", 0x36, true, 0xa1),
            ("MetaLeft", 0x5b, true, 0x5b),
        ] {
            let code = observed(scan, is_extended, name).unwrap();
            assert!(
                Binding::held(&[code]) == Some(read(written)),
                "{written} is not {code:#x}"
            );
            assert!(fixed_name(code).is_none_or(|it| u32::from(it) == name));
        }
        assert_eq!(observed(0x21d, false, 0xa2), None, "the Control of AltGr");
        assert_eq!(
            [3, 4, 5].map(|it| fixed_name(0x200 + it)),
            [4, 5, 6].map(Some)
        );
    }

    #[test]
    fn a_side_button_has_its_number_in_the_upper_half() {
        assert_eq!(
            [1, 2].map(|it| side_button(it << 16)),
            [0x204, 0x205].map(Some)
        );
        // The wheel says there how far it was turned.
        assert_eq!([0, 0x78, 0xff88].map(|it| side_button(it << 16)), [None; 3]);
    }

    #[test]
    fn what_windows_or_the_recording_needs_and_nonsense_cannot_be_used() {
        for written in [
            "",
            "Escape",
            "Tab",
            "ShiftLeft+Tab",
            "KeyAA",
            "Keya",
            "Digit10",
            "F0",
            "F25",
            "F01",
            "Mouse1",
            "Mouse6",
            "KeyM+Control",
            "KeyM+KeyN",
            "Shift+Control+KeyM",
            "ControlRight+ControlLeft+KeyM",
            "Control+ControlLeft+KeyM",
            "ControlLeft+ControlLeft+KeyM",
            "Control+",
            "Super+KeyL",
            "MetaLeft+Space",
            "Control+Alt+Delete",
            "ControlLeft+AltRight+ShiftLeft+Delete",
            "Alt+F4",
            "Ünal",
        ] {
            assert!(Binding::read(written).is_none(), "{written}");
        }
        assert!(Binding::read(&"Control+".repeat(40)).is_none());
        for codes in [
            &[][..],
            &[ESCAPE],
            &[TAB],
            &[0x3a],
            &[0x1e, 0x30],
            &[0x15b, 0x26],
        ] {
            assert!(Binding::held(codes).is_none(), "{codes:x?}");
        }
    }

    #[test]
    fn it_is_shown_as_on_the_web() {
        for (written, shown) in [
            ("Control+Shift+KeyM", "Ctrl + Shift + M"),
            ("ControlLeft+AltRight+Digit4", "LCtrl + RAlt + 4"),
            ("ShiftRight+Mouse4", "RShift + Fare 4"),
            ("NumpadDivide", "Numpad Divide"),
            ("Numpad7", "Numpad 7"),
            ("IntlBackslash", "Intl \\"),
            ("MetaRight", "RWin"),
            ("PageUp", "PageUp"),
        ] {
            assert_eq!(read(written).shown("Fare"), shown);
        }
    }

    /// The cases that today's app and the web client share.
    #[test]
    fn it_overlaps_what_the_web_client_says() {
        let cases = include_str!("../../../../desktop/src-tauri/src/shortcut-overlaps.json");
        let cases: Vec<serde_json::Value> = serde_json::from_str(cases).unwrap();
        assert!(cases.len() >= 15);
        for case in cases {
            let [first, second] = ["first", "second"].map(|it| read(case[it].as_str().unwrap()));
            assert_eq!(first.overlaps(&second), case["overlaps"], "{case}");
            assert_eq!(second.overlaps(&first), case["overlaps"], "{case}");
        }
    }
}
