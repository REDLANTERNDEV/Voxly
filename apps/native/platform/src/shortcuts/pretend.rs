//! A keyboard and a mouse that a test presses. What decides is the same as on Windows.

use std::{
    collections::BTreeSet,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use super::{
    Heard, Input, LOOK_EVERY, Reader, Sees, Tell, Wanted,
    binding::{Code, code_of},
};

#[derive(Clone, Default)]
pub struct Pretend(Arc<Mutex<Desk>>);

#[derive(Default)]
pub(super) struct Desk {
    readers: Vec<Reader>,
    pub held: Held,
    pub is_refused: bool,
    is_stopped: bool,
}

/// What the computer says of the keys when it is asked.
#[derive(Default)]
pub(super) struct Held {
    down: BTreeSet<Code>,
    /// Something else has the keyboard, such as the lock screen.
    pub is_blind: bool,
    pub is_behind: bool,
    /// Another program's hook keeps every key for itself.
    #[cfg(test)]
    pub is_taken: bool,
}

impl Sees for Held {
    fn is_down(&self, name: u16) -> bool {
        #[cfg(test)]
        if self.is_taken {
            return false;
        }
        !self.is_blind && self.down.contains(&name)
    }

    fn is_in_front(&self) -> bool {
        !self.is_behind && !self.is_blind
    }

    fn name_of(&self, code: Code) -> Option<u16> {
        Some(code)
    }
}

/// The names of the keys, as a shortcut is written. `Escape` and `Tab` have theirs here too.
fn codes(names: &str) -> Vec<Code> {
    let code = |name| code_of(name).unwrap_or_else(|| panic!("there is no key {name}"));
    names.split('+').map(code).collect()
}

impl Pretend {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn start(&self, wanted: Wanted, ended: Arc<AtomicBool>, tell: Tell) {
        self.desk().listen(wanted, ended.clone(), tell);
        let this = self.clone();
        thread::spawn(move || {
            while !ended.load(Ordering::Acquire) {
                thread::sleep(LOOK_EVERY);
                this.desk().look();
            }
        });
    }

    /// Presses them one after the other and keeps them down.
    pub fn press(&self, names: &str) {
        self.desk().press(names);
    }

    /// Lets go of them, the last first.
    pub fn release(&self, names: &str) {
        self.desk().release(names);
    }

    /// They go up, and nobody is told.
    pub fn slip(&self, names: &str) {
        self.desk().slip(names);
    }

    pub fn move_mouse(&self) {
        self.desk().move_mouse();
    }

    /// Whether the lock screen or an administrator's window has the keyboard.
    pub fn set_blind(&self, is_blind: bool) {
        self.desk().held.is_blind = is_blind;
    }

    pub fn set_in_front(&self, is_in_front: bool) {
        self.desk().held.is_behind = !is_in_front;
    }

    /// From now on nobody can begin to listen.
    pub fn refuse(&self, is_refused: bool) {
        self.desk().is_refused = is_refused;
    }

    /// Whoever listens hears nothing more, and does not know it.
    pub fn stop(&self) {
        self.desk().is_stopped = true;
    }

    /// Whether anybody listens.
    pub fn is_heard(&self) -> bool {
        self.desk().is_heard()
    }
}

impl Desk {
    pub fn listen(&mut self, wanted: Wanted, ended: Arc<AtomicBool>, tell: Tell) {
        if self.is_refused {
            return tell(Heard::Failed);
        }
        self.readers
            .push(Reader::new(wanted, ended, &self.held, tell));
    }

    pub fn press(&mut self, names: &str) {
        for code in codes(names) {
            self.turn(code, true, false);
        }
    }

    pub fn release(&mut self, names: &str) {
        for code in codes(names).into_iter().rev() {
            self.turn(code, false, false);
        }
    }

    /// Another program presses them.
    #[cfg(test)]
    pub fn inject(&mut self, names: &str) {
        for code in codes(names) {
            self.turn(code, true, true);
            self.turn(code, false, true);
        }
    }

    pub fn move_mouse(&mut self) {
        if !self.held.is_blind && !self.is_stopped {
            for reader in &mut self.readers {
                reader.mouse_is_there();
            }
        }
    }

    /// They go down, and nobody is told.
    #[cfg(test)]
    pub fn sneak(&mut self, names: &str) {
        self.held.down.extend(codes(names));
    }

    pub fn slip(&mut self, names: &str) {
        for code in codes(names) {
            self.held.down.remove(&code);
        }
    }

    fn is_heard(&mut self) -> bool {
        self.readers.retain(|reader| !reader.is_over());
        !self.readers.is_empty()
    }

    fn turn(&mut self, code: Code, is_down: bool, is_injected: bool) {
        let input = Input {
            code,
            name: code,
            is_down,
            is_injected,
        };
        if self.is_heard() && !self.held.is_blind && !self.is_stopped {
            for reader in &mut self.readers {
                reader.hear(&input, &self.held);
            }
        }
        if is_down {
            self.held.down.insert(code);
        } else {
            self.held.down.remove(&code);
        }
    }

    pub fn look(&mut self) {
        if self.is_heard() && !self.is_stopped {
            for reader in &mut self.readers {
                reader.look(&self.held);
            }
        }
    }
}
