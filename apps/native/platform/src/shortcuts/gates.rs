//! Which shortcut is held. It knows the modifiers and the keys of the shortcuts, and nothing
//! of any other key.
//!
//! Windows does not always say that a key went up: not while the lock screen or an
//! administrator's window has the keyboard. So the keys that count as held are looked at
//! again and again. What was missed ends a push to talk at once. It ends a push to mute only
//! when the keyboard can be seen again, because nobody may be heard by mistake. For the same
//! reason a push to mute is looked for even if the hook says nothing.
//!
//! Another program's hook can keep a key for itself, and then Windows never counts it as down.
//! A push to talk ends there as well, since nobody can tell that apart.

use super::{
    Action, Heard, Input, Sees,
    binding::{Binding, Code, MODIFIERS, has, is_mouse, modifier},
};

/// How many looks a key that Windows never counted as down is taken for held after it was last
/// heard. Whoever holds one is heard again within a second.
const REPEATS_WITHIN: u8 = 30;

/// A key or button that some shortcut has.
struct Key {
    code: Code,
    /// What Windows calls it, once that is known.
    name: Option<u16>,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    /// It was not seen to go up, so it may have been held all along.
    Unknown,
    Up,
    Down {
        /// Since before the last look.
        is_settled: bool,
        /// Windows counted it as down at some look.
        is_known: bool,
        /// At the last look it was up, although nothing had said so.
        is_missing: bool,
        /// How many looks ago it was last heard.
        quiet: u8,
    },
}

const DOWN: At = At::Down {
    is_settled: false,
    is_known: false,
    is_missing: false,
    quiet: 0,
};

impl Key {
    fn is_down(&self) -> bool {
        matches!(self.at, At::Down { .. })
    }

    fn is_really_down(&self) -> bool {
        matches!(
            self.at,
            At::Down {
                is_missing: false,
                ..
            }
        )
    }

    fn is_seen(&self, sees: &dyn Sees) -> bool {
        self.name.is_some_and(|name| sees.is_down(name))
    }

    fn look(&mut self, sees: &dyn Sees) {
        let is_seen = self.is_seen(sees);
        if let At::Down {
            is_settled,
            is_known,
            is_missing,
            quiet,
        } = &mut self.at
        {
            // Windows knows of a press only once the hook has let it go on.
            *is_missing = *is_settled && !is_seen;
            *is_settled = true;
            *is_known |= is_seen;
            *quiet = quiet.saturating_add(1);
        }
    }

    /// Whether the hook alone says that it is down.
    fn is_hearsay(&self) -> bool {
        matches!(
            self.at,
            At::Down {
                is_known: false,
                ..
            }
        )
    }

    /// Whether it went up and nobody said so. One that repeats was only never counted.
    fn is_gone(&self) -> bool {
        matches!(
            self.at,
            At::Down { is_missing: true, is_known, quiet, .. } if is_known || quiet >= REPEATS_WITHIN
        )
    }
}

struct Gate {
    action: Action,
    binding: Binding,
    is_held: bool,
    /// How often its keys were up while others could be seen.
    doubts: u8,
    /// Whether its keys were down at the last look, although nothing had said so.
    is_noticed: bool,
}

impl Gate {
    fn uses(&self, code: Code) -> bool {
        match modifier(code) {
            Some((kind, _)) => self.binding.modifiers[kind] != 0,
            None => self.binding.key == Some(code),
        }
    }
}

/// Where they are in `Gates::keys`.
const CONTROL_LEFT: usize = 0;
const ALT_RIGHT: usize = 3;

pub(super) struct Gates {
    /// Left and right of each kind first, and then the keys of the shortcuts.
    keys: Vec<Key>,
    gates: Vec<Gate>,
    /// Whether the keyboard was heard since the last look, and the mouse.
    heard: [bool; 2],
}

impl Gates {
    pub fn new(bindings: Vec<(Action, Binding)>, sees: &dyn Sees) -> Self {
        let mut codes: Vec<Code> = MODIFIERS.into_iter().flatten().collect();
        for code in bindings.iter().filter_map(|(_, binding)| binding.key) {
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
        let keys = codes.into_iter().map(|code| Key {
            code,
            name: sees.name_of(code),
            at: At::Unknown,
        });
        let gates = bindings.into_iter().map(|(action, binding)| Gate {
            action,
            binding,
            is_held: false,
            doubts: 0,
            is_noticed: false,
        });
        let mut all = Self {
            keys: keys.collect(),
            gates: gates.collect(),
            heard: [false; 2],
        };
        let seen = all.seen(sees);
        for (key, is_seen) in all.keys.iter_mut().zip(seen) {
            if is_seen {
                key.at = DOWN;
            }
        }
        // Whoever held it before goes on being silent. Everything else needs a new press.
        for at in 0..all.gates.len() {
            all.gates[at].is_held =
                all.gates[at].action == Action::PushToMute && all.is_pressed(&all.gates[at], None);
        }
        all
    }

    pub fn has(&self, action: Action) -> bool {
        self.gates.iter().any(|gate| gate.action == action)
    }

    pub fn holds(&self, action: Action) -> bool {
        let mut gates = self.gates.iter();
        gates.any(|gate| gate.action == action && gate.is_held)
    }

    /// Which keys Windows counts as down. With AltGr it counts a left Control too, and nobody
    /// holds that.
    fn seen(&self, sees: &dyn Sees) -> Vec<bool> {
        let is_alt_gr = self.keys[ALT_RIGHT].is_seen(sees);
        let keys = self.keys.iter().enumerate();
        keys.map(|(at, key)| {
            key.is_seen(sees) && !(at == CONTROL_LEFT && is_alt_gr && !key.is_down())
        })
        .collect()
    }

    fn sides(&self, is_down: impl Fn(&Key) -> bool) -> [u8; 4] {
        [0, 2, 4, 6].map(|at| {
            u8::from(is_down(&self.keys[at])) | u8::from(is_down(&self.keys[at + 1])) << 1
        })
    }

    fn is_key(&self, code: Option<Code>, is_down: impl Fn(&Key) -> bool) -> bool {
        code.is_none_or(|code| self.keys.iter().any(|key| key.code == code && is_down(key)))
    }

    /// Whether everything is down that begins it. Beside a key no other modifier may be, so
    /// that a shortcut with one more is not this one too.
    fn is_pressed(&self, gate: &Gate, pressed: Option<Code>) -> bool {
        if pressed.is_some_and(|code| match gate.binding.key {
            Some(key) => key != code,
            None => !gate.uses(code),
        }) {
            return false;
        }
        if !self.is_kept(gate, Key::is_down) {
            return false;
        }
        let held = self.sides(Key::is_really_down);
        let mut kinds = gate.binding.modifiers.iter().zip(held);
        gate.binding.key.is_none() || kinds.all(|(asked, held)| *asked != 0 || held == 0)
    }

    /// Whether what it needs is still down.
    fn is_kept(&self, gate: &Gate, is_down: impl Fn(&Key) -> bool) -> bool {
        let held = self.sides(&is_down);
        let mut kinds = gate.binding.modifiers.iter().zip(held);
        self.is_key(gate.binding.key, &is_down) && kinds.all(|(asked, held)| has(*asked, held))
    }

    pub fn hear(&mut self, input: &Input, sees: &dyn Sees, tell: &dyn Fn(Heard)) {
        self.heard[usize::from(is_mouse(input.code))] = true;
        let Some(at) = self.keys.iter().position(|key| key.code == input.code) else {
            return;
        };
        let key = &mut self.keys[at];
        if !input.is_down {
            key.at = At::Up;
            for at in 0..self.gates.len() {
                let gate = &self.gates[at];
                if gate.is_held && gate.uses(input.code) && !self.is_kept(gate, Key::is_down) {
                    self.let_go(at, Heard::Released(gate.action), tell);
                }
            }
            return;
        }
        // Held down, a key says so again and again.
        let is_repeated = key.is_down();
        // Also one that was held before anybody listened.
        let is_old = is_repeated || key.at == At::Unknown && sees.is_down(input.name);
        key.name = Some(input.name);
        match &mut key.at {
            At::Down { quiet, .. } => *quiet = 0,
            at => *at = DOWN,
        }
        for at in 0..self.gates.len() {
            let gate = &self.gates[at];
            let may_begin = !is_old || !is_repeated && gate.action == Action::PushToMute;
            if may_begin && !gate.is_held && self.is_pressed(gate, Some(input.code)) {
                self.begin(at, tell);
            }
        }
    }

    /// The mouse moved, or turned its wheel.
    pub fn mouse_is_there(&mut self) {
        self.heard[1] = true;
    }

    /// Every now and then, for what the hook was not told.
    pub fn look(&mut self, sees: &dyn Sees, tell: &dyn Fn(Heard)) {
        self.keys.iter_mut().for_each(|key| key.look(sees));
        let heard = std::mem::take(&mut self.heard);
        let seen = self.seen(sees);
        for at in 0..self.gates.len() {
            let gate = &self.gates[at];
            let action = gate.action;
            if !gate.is_held {
                let is_missed = action == Action::PushToMute && self.is_missed(gate, &seen);
                // Twice, since the hook hears of a release before Windows says so.
                if std::mem::replace(&mut self.gates[at].is_noticed, is_missed) && is_missed {
                    for (key, is_seen) in self.keys.iter_mut().zip(&seen) {
                        if *is_seen && !key.is_down() && self.gates[at].uses(key.code) {
                            key.at = DOWN;
                        }
                    }
                    self.begin(at, tell);
                }
                continue;
            }
            if self.is_kept(gate, Key::is_really_down) {
                self.gates[at].doubts = 0;
                if action == Action::PushToTalk {
                    tell(Heard::Still);
                }
            } else if action != Action::PushToMute {
                self.let_go(at, Heard::Lost(action), tell);
            } else if !self.is_kept(gate, |key| key.is_down() && !key.is_hearsay()) {
                // Only the hook knew of it, and says when it ends.
            } else {
                let key = gate.binding.key;
                let is_key_missing = !self.is_key(key, Key::is_really_down);
                let is_by_mouse = is_key_missing && key.is_some_and(is_mouse);
                // Twice, since the first may have been just before the lock screen.
                self.gates[at].doubts += u8::from(heard[usize::from(is_by_mouse)]);
                if self.gates[at].doubts >= 2 {
                    self.let_go(at, Heard::Released(action), tell);
                }
            }
        }
        // Whatever is missing is up by now, unless a push to mute still waits for it.
        for at in 0..self.keys.len() {
            let code = self.keys[at].code;
            let waits = |gate: &Gate| gate.is_held && gate.uses(code);
            if self.keys[at].is_gone() && !self.gates.iter().any(waits) {
                self.keys[at].at = At::Unknown;
            }
        }
    }

    /// Whether all of it is down and some of it went down unheard, as when Windows has dropped
    /// the hook.
    fn is_missed(&self, gate: &Gate, seen: &[bool]) -> bool {
        let at = |key: &Key| self.keys.iter().position(|it| it.code == key.code);
        let is_seen = |key: &Key| at(key).is_some_and(|at| seen[at]);
        let mut used = self.keys.iter().filter(|key| gate.uses(key.code));
        self.is_kept(gate, is_seen) && used.any(|key| !key.is_down() && is_seen(key))
    }

    fn begin(&mut self, at: usize, tell: &dyn Fn(Heard)) {
        let gate = &mut self.gates[at];
        (gate.is_held, gate.doubts, gate.is_noticed) = (true, 0, false);
        tell(Heard::Pressed(self.gates[at].action));
    }

    fn let_go(&mut self, at: usize, said: Heard, tell: &dyn Fn(Heard)) {
        self.gates[at].is_held = false;
        self.gates[at].doubts = 0;
        tell(said);
    }
}
