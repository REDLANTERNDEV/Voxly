//! What the member presses while they choose a shortcut. Only here are other keys than those
//! of the shortcuts read, only while Voxly is in front, and only until the recording ends.

use super::{
    Draft, Heard, Input, Sees,
    binding::{Binding, Code, ESCAPE, TAB},
};

struct Key {
    code: Code,
    name: u16,
    /// Since before the last look.
    is_settled: bool,
}

#[derive(Default)]
pub(super) struct Recorder {
    held: Vec<Key>,
    /// Everything that was pressed since the last time nothing was held.
    chord: Vec<Code>,
    /// Tab goes on to the next control, and is no part of a shortcut.
    has_tab: bool,
    /// What the member chose before this chord.
    before: Option<Draft>,
    now: Option<Draft>,
    is_over: bool,
}

impl Recorder {
    pub fn hear(&mut self, input: &Input, sees: &dyn Sees, tell: &dyn Fn(Heard)) {
        // Another program's keys choose nothing.
        if self.is_over || input.is_injected {
            return;
        }
        let at = self.held.iter().position(|key| key.code == input.code);
        if !input.is_down {
            if let Some(at) = at {
                self.held.remove(at);
                self.is_let_go(tell);
            }
            return;
        }
        if at.is_some() {
            return;
        }
        if !sees.is_in_front() || input.code == ESCAPE {
            return self.end(tell);
        }
        if sees.is_down(input.name) {
            // Such as the Enter that began the recording.
            return;
        }
        if self.held.is_empty() {
            self.chord.clear();
            self.has_tab = false;
            self.before = self.now.take();
        }
        self.held.push(Key {
            code: input.code,
            name: input.name,
            is_settled: false,
        });
        if input.code == TAB {
            self.has_tab = true;
            self.now = self.before.take();
            return tell(Heard::Recorded(self.now.clone()));
        }
        if self.has_tab {
            return;
        }
        if !self.chord.contains(&input.code) {
            self.chord.push(input.code);
        }
        self.say(true, tell);
    }

    fn say(&mut self, is_held: bool, tell: &dyn Fn(Heard)) {
        self.now = Some(match Binding::held(&self.chord) {
            Some(binding) => Draft::Chord { binding, is_held },
            None => Draft::Unusable,
        });
        tell(Heard::Recorded(self.now.clone()));
    }

    fn is_let_go(&mut self, tell: &dyn Fn(Heard)) {
        if self.held.is_empty() && !self.has_tab && !self.chord.is_empty() {
            self.say(false, tell);
        }
    }

    pub fn look(&mut self, sees: &dyn Sees, tell: &dyn Fn(Heard)) {
        if self.is_over {
            return;
        }
        if !sees.is_in_front() {
            return self.end(tell);
        }
        let before = self.held.len();
        self.held.retain_mut(|key| {
            !std::mem::replace(&mut key.is_settled, true) || sees.is_down(key.name)
        });
        if self.held.len() < before {
            self.is_let_go(tell);
        }
    }

    /// Forgets all of it.
    fn end(&mut self, tell: &dyn Fn(Heard)) {
        *self = Self {
            is_over: true,
            ..Self::default()
        };
        tell(Heard::NotRecording);
    }
}
