//! The member's shortcuts, whatever program is in front.
//!
//! Windows shows every key and button to a hook before the program in front gets it. The hook
//! here always passes it on. It compares it with the few keys that shortcuts are made of and
//! forgets every other at once. Only while the member records a shortcut, with Voxly in front,
//! are the others read too. Nothing of it is written to the log, and what holds a key has no
//! `Debug`.
//!
//! `gates.rs` and `recorder.rs` decide, and know nothing of Windows.

mod binding;
mod gates;
#[cfg(windows)]
mod hook;
#[cfg(any(test, feature = "pretend"))]
mod pretend;
mod recorder;
#[cfg(test)]
mod tests;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub use self::binding::Binding;
#[cfg(any(test, feature = "pretend"))]
pub use self::pretend::Pretend;
use self::{
    binding::{Code, is_mouse},
    gates::Gates,
    recorder::Recorder,
};

/// How long between two looks at what is held. A key whose release was missed shows within
/// two of them.
pub const LOOK_EVERY: Duration = Duration::from_millis(50);

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Mute,
    Deafen,
    PushToTalk,
    PushToMute,
}

impl Action {
    pub const ALL: [Self; 4] = [Self::Mute, Self::Deafen, Self::PushToTalk, Self::PushToMute];
}

/// What to listen for.
pub enum Wanted {
    Shortcuts(Vec<(Action, Binding)>),
    /// Everything that is pressed while Voxly is in front, to choose a shortcut from.
    Recording,
}

impl Wanted {
    /// Whether the mouse is needed for it.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    fn has_mouse(&self) -> bool {
        match self {
            Self::Shortcuts(all) => all.iter().any(|(_, it)| it.key.is_some_and(is_mouse)),
            Self::Recording => true,
        }
    }
}

/// What the member pressed so far to choose a shortcut.
#[derive(Clone, PartialEq, Eq)]
pub enum Draft {
    Chord {
        binding: Binding,
        /// There may be more to come.
        is_held: bool,
    },
    /// Something that no shortcut can have.
    Unusable,
}

pub enum Heard {
    /// Somebody listens from now on, and whether a push to mute is held already.
    Ready {
        is_muting: bool,
    },
    /// Nobody will.
    Failed,
    Pressed(Action),
    Released(Action),
    /// It is not held any more, and nobody saw when it was let go.
    Lost(Action),
    /// Push to talk is held. Said at every look, so that silence is an answer too.
    Still,
    /// Somebody goes on watching. Said at every look for a push to mute, which nobody may
    /// hold unseen, and during a recording.
    Watching,
    /// `None` when nothing is chosen.
    Recorded(Option<Draft>),
    /// Escape was pressed, or another program came to the front.
    NotRecording,
}

/// Whose keys are heard.
#[derive(Clone, Default)]
pub enum Keys {
    /// Nobody's.
    #[default]
    Nowhere,
    /// This computer's, where that is possible.
    Computer,
    #[cfg(any(test, feature = "pretend"))]
    Pretend(Pretend),
}

impl Keys {
    /// Whether anybody can listen here at all.
    pub fn are_heard(&self) -> bool {
        match self {
            Self::Nowhere => false,
            Self::Computer => cfg!(windows),
            #[cfg(any(test, feature = "pretend"))]
            Self::Pretend(_) => true,
        }
    }

    /// Listens until what it returns is dropped. `tell` hears first whether that works. It is
    /// called on a thread that every key waits for, so it must be quick.
    pub fn listen(
        &self,
        wanted: Wanted,
        tell: impl Fn(Heard) + Send + Sync + 'static,
    ) -> Listening {
        let ended = Arc::new(AtomicBool::new(false));
        let listening = Listening(ended.clone());
        let tell: Tell = Arc::new(tell);
        match self {
            Self::Nowhere => tell(Heard::Failed),
            #[cfg(windows)]
            Self::Computer => hook::start(wanted, ended, tell),
            #[cfg(not(windows))]
            Self::Computer => tell(Heard::Failed),
            #[cfg(any(test, feature = "pretend"))]
            Self::Pretend(pretend) => pretend.start(wanted, ended, tell),
        }
        #[cfg(not(any(windows, test, feature = "pretend")))]
        let _ = wanted;
        listening
    }
}

type Tell = Arc<dyn Fn(Heard) + Send + Sync>;

/// Dropping it ends the listening. What was heard until then may still arrive.
pub struct Listening(Arc<AtomicBool>);

impl Drop for Listening {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// A key or button that went down or up.
#[cfg_attr(not(any(windows, test, feature = "pretend")), allow(dead_code))]
struct Input {
    code: Code,
    /// What Windows calls it, to ask later whether it is still down.
    name: u16,
    is_down: bool,
    /// Another program made it.
    is_injected: bool,
}

/// What can be asked of the computer at any time.
trait Sees {
    /// While a key is on its way through the hook, this still says how it was before.
    fn is_down(&self, name: u16) -> bool;
    fn is_in_front(&self) -> bool;
    fn name_of(&self, code: Code) -> Option<u16>;
}

enum Reads {
    Shortcuts(Gates),
    Recording(Recorder),
}

/// Hears every key, and keeps what `Wanted` needs of it.
#[cfg_attr(not(any(windows, test, feature = "pretend")), allow(dead_code))]
struct Reader {
    reads: Reads,
    ended: Arc<AtomicBool>,
    tell: Tell,
}

#[cfg_attr(not(any(windows, test, feature = "pretend")), allow(dead_code))]
impl Reader {
    fn new(wanted: Wanted, ended: Arc<AtomicBool>, sees: &dyn Sees, tell: Tell) -> Self {
        let reads = match wanted {
            Wanted::Shortcuts(bindings) => Reads::Shortcuts(Gates::new(bindings, sees)),
            Wanted::Recording => Reads::Recording(Recorder::default()),
        };
        let is_muting = matches!(&reads, Reads::Shortcuts(it) if it.holds(Action::PushToMute));
        tell(Heard::Ready { is_muting });
        Self { reads, ended, tell }
    }

    /// Nobody listens any more, and so nothing is read.
    fn is_over(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    fn hear(&mut self, input: &Input, sees: &dyn Sees) {
        if self.is_over() {
            return;
        }
        match &mut self.reads {
            Reads::Shortcuts(gates) => gates.hear(input, sees, &*self.tell),
            Reads::Recording(recorder) => recorder.hear(input, sees, &*self.tell),
        }
    }

    fn mouse_is_there(&mut self) {
        if let Reads::Shortcuts(gates) = &mut self.reads {
            gates.mouse_is_there();
        }
    }

    fn look(&mut self, sees: &dyn Sees) {
        if self.is_over() {
            return;
        }
        match &mut self.reads {
            Reads::Shortcuts(gates) => {
                gates.look(sees, &*self.tell);
                if !gates.has(Action::PushToMute) {
                    return;
                }
            }
            Reads::Recording(recorder) => recorder.look(sees, &*self.tell),
        }
        (self.tell)(Heard::Watching);
    }
}
