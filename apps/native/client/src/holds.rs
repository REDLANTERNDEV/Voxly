//! What a held shortcut does to the microphone: push to talk opens it for as long as it is
//! held, and push to mute closes it.
//!
//! It never opens anything alone. `Voice::use_microphone` asks this beside `Controls`, so
//! every lock counts, whatever is held.

use std::time::{Duration, Instant};

use crate::shortcuts::MicrophoneMode;

/// Whoever watches the keys says so many times in this. Without a word for so long they are
/// gone or the computer slept, and nobody goes on being heard by a key.
const CONFIRMED_FOR: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Talk {
    #[default]
    Idle,
    /// Until then, unless it is confirmed again.
    Held(Instant),
    /// Let go, and heard until then.
    Ending(Instant),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mute {
    /// Nobody has looked yet.
    #[default]
    Unknown,
    Held,
    /// Until then, unless somebody goes on watching.
    Free(Instant),
    /// It was free, and nobody watches it now.
    Unwatched,
}

#[derive(Default)]
pub struct Holds {
    mode: MicrophoneMode,
    talk: Talk,
    mute: Mute,
}

impl Holds {
    /// What is held for the one before counts no more.
    pub fn set_mode(&mut self, mode: MicrophoneMode) {
        if self.mode != mode {
            *self = Self {
                mode,
                ..Self::default()
            };
        }
    }

    /// Whether the member may be heard, as far as the shortcuts go.
    pub fn let_through(&self) -> bool {
        match self.mode {
            MicrophoneMode::Open => true,
            MicrophoneMode::PushToTalk => self.talk != Talk::Idle,
            MicrophoneMode::PushToMute => matches!(self.mute, Mute::Free(_)),
        }
    }

    /// The same for a call that begins now, where nobody talks by a key yet.
    pub fn let_through_anew(&self) -> bool {
        self.mode != MicrophoneMode::PushToTalk && self.let_through()
    }

    pub fn talk(&mut self, now: Instant) {
        self.talk = Talk::Held(now + CONFIRMED_FOR);
    }

    pub fn is_still_held(&mut self, now: Instant) {
        if let Talk::Held(_) = self.talk {
            self.talk(now);
        }
    }

    /// The delay only makes longer what was there.
    pub fn stop_talking(&mut self, now: Instant, delay: Duration) {
        if let Talk::Held(_) = self.talk {
            self.talk = if delay.is_zero() {
                Talk::Idle
            } else {
                Talk::Ending(now + delay)
            };
        }
    }

    /// Something else ended it, and only a new press begins again.
    pub fn cut(&mut self) {
        self.talk = Talk::Idle;
    }

    pub fn mute(&mut self, now: Instant, is_held: bool) {
        self.mute = if is_held {
            Mute::Held
        } else {
            Mute::Free(now + CONFIRMED_FOR)
        };
    }

    /// Whoever watches is there, and would have said if the key had gone down. Gives whether
    /// that lets the member through again.
    pub fn is_watched(&mut self, now: Instant) -> bool {
        let before = self.mute;
        if let Mute::Free(_) | Mute::Unwatched = before {
            self.mute(now, false);
        }
        before == Mute::Unwatched
    }

    /// Nobody watches the keys any more.
    pub fn is_unwatched(&mut self) {
        self.talk = Talk::Idle;
        self.mute = Mute::Unknown;
    }

    /// When something ends by itself.
    pub fn ends(&self) -> Option<Instant> {
        match (self.talk, self.mute) {
            (Talk::Held(until) | Talk::Ending(until), _) => Some(until),
            (Talk::Idle, Mute::Free(until)) if self.mode == MicrophoneMode::PushToMute => {
                Some(until)
            }
            _ => None,
        }
    }

    pub fn end_what_is_due(&mut self, now: Instant) {
        if self.ends().is_some_and(|until| until <= now) {
            self.cut();
            if let Mute::Free(_) = self.mute {
                self.mute = Mute::Unwatched;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    fn with(mode: MicrophoneMode) -> Holds {
        let mut holds = Holds::default();
        holds.set_mode(mode);
        holds
    }

    #[test]
    fn push_to_talk_is_heard_while_held_and_a_moment_longer() {
        let start = Instant::now();
        let mut holds = with(MicrophoneMode::PushToTalk);
        assert!(!holds.let_through());
        holds.stop_talking(start, Duration::from_millis(200));
        assert!(!holds.let_through(), "there was nothing to make longer");
        holds.talk(start);
        assert!(holds.let_through());
        holds.stop_talking(start, Duration::from_millis(200));
        assert!(holds.let_through());
        holds.end_what_is_due(at(start, 199));
        assert!(holds.let_through());
        holds.end_what_is_due(at(start, 200));
        assert!(!holds.let_through());

        // Pressed again in time, it goes on.
        holds.talk(start);
        holds.stop_talking(start, Duration::from_millis(200));
        holds.talk(at(start, 100));
        holds.end_what_is_due(at(start, 300));
        assert!(holds.let_through());
        holds.stop_talking(start, Duration::ZERO);
        assert!(!holds.let_through());
    }

    #[test]
    fn push_to_talk_that_nobody_confirms_ends() {
        let start = Instant::now();
        let mut holds = with(MicrophoneMode::PushToTalk);
        holds.is_still_held(start);
        assert!(!holds.let_through(), "that is no press");
        holds.talk(start);
        holds.is_still_held(at(start, 900));
        holds.end_what_is_due(at(start, 1800));
        assert!(holds.let_through());
        holds.end_what_is_due(at(start, 1900));
        assert!(!holds.let_through());
        holds.is_still_held(at(start, 1900));
        assert!(!holds.let_through());
    }

    #[test]
    fn what_was_cut_needs_a_new_press() {
        let start = Instant::now();
        let mut holds = with(MicrophoneMode::PushToTalk);
        holds.talk(start);
        holds.stop_talking(start, Duration::from_secs(2));
        holds.cut();
        assert!(!holds.let_through() && holds.ends().is_none());
        holds.talk(start);
        holds.set_mode(MicrophoneMode::PushToMute);
        assert!(!holds.let_through());
        holds.set_mode(MicrophoneMode::PushToTalk);
        assert!(!holds.let_through());
    }

    #[test]
    fn push_to_mute_is_silent_until_somebody_looked() {
        let start = Instant::now();
        let mut holds = with(MicrophoneMode::PushToMute);
        assert!(!holds.let_through());
        assert!(!holds.is_watched(start) && !holds.let_through());
        holds.mute(start, false);
        assert!(holds.let_through());
        holds.mute(start, true);
        holds.cut();
        assert!(!holds.is_watched(start) && !holds.let_through());
        holds.mute(start, false);
        holds.is_unwatched();
        assert!(!holds.is_watched(start) && !holds.let_through());
    }

    #[test]
    fn push_to_mute_is_silent_while_nobody_watches() {
        let start = Instant::now();
        let mut holds = with(MicrophoneMode::PushToMute);
        holds.mute(start, false);
        assert!(!holds.is_watched(at(start, 900)));
        holds.end_what_is_due(at(start, 1800));
        assert!(holds.let_through());
        holds.end_what_is_due(at(start, 1900));
        assert!(!holds.let_through() && holds.ends().is_none());
        // It was only late, and says nothing of a press.
        assert!(holds.is_watched(at(start, 2000)) && holds.let_through());
    }

    #[test]
    fn an_open_microphone_asks_for_nothing() {
        let mut holds = Holds::default();
        holds.is_unwatched();
        assert!(holds.let_through());
        holds.mute(Instant::now(), true);
        assert!(holds.let_through() && holds.ends().is_none());
    }
}
