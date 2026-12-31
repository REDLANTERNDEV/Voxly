//! Which shortcuts the member chose, and how their microphone works. Kept beside how things
//! sound, for each Account on each Installation.

use std::fmt;

use serde_json::{Map, Value};
use voxly_platform::shortcuts::{Action, Binding};

/// The longest that push to talk goes on after it was let go, in milliseconds.
pub const LONGEST_DELAY: u16 = 2000;
/// What push to talk begins with. A last word should not be cut off.
pub const USUAL_DELAY: u16 = 200;

/// Under these names they are saved.
pub(crate) const MODE: &str = "microphoneMode";
const DELAY: &str = "releaseDelay";

fn name(action: Action) -> &'static str {
    match action {
        Action::Mute => "muteShortcut",
        Action::Deafen => "deafenShortcut",
        Action::PushToTalk => "pushToTalkShortcut",
        Action::PushToMute => "pushToMuteShortcut",
    }
}

/// When the member is heard, as far as it is their own doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MicrophoneMode {
    #[default]
    Open,
    PushToTalk,
    PushToMute,
}

impl MicrophoneMode {
    pub const ALL: [Self; 3] = [Self::Open, Self::PushToTalk, Self::PushToMute];

    /// The shortcut it cannot do without.
    pub fn needs(self) -> Option<Action> {
        match self {
            Self::Open => None,
            Self::PushToTalk => Some(Action::PushToTalk),
            Self::PushToMute => Some(Action::PushToMute),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Open => "openMic",
            Self::PushToTalk => "pushToTalk",
            Self::PushToMute => "pushToMute",
        }
    }
}

/// Why a change was not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotChanged {
    /// Another one has it already.
    TakenBy(Action),
    /// The microphone could not be used without it.
    Needed,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Shortcuts {
    bindings: [Option<Binding>; 4],
    mode: MicrophoneMode,
    release_delay: u16,
}

/// Which keys somebody chose is nobody else's to read, wherever this is printed.
impl fmt::Debug for Shortcuts {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        to.write_str("Shortcuts")
    }
}

/// As in today's app.
fn usual(action: Action) -> Option<Binding> {
    match action {
        Action::Mute => Binding::read("Control+Shift+KeyM"),
        Action::Deafen => Binding::read("Control+Shift+KeyD"),
        Action::PushToTalk | Action::PushToMute => None,
    }
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            bindings: Action::ALL.map(usual),
            mode: MicrophoneMode::Open,
            release_delay: 0,
        }
    }
}

impl Shortcuts {
    /// Of somebody whose choice nobody can say any more. They may have chosen not to be heard
    /// without a key, so they are not until they choose again.
    pub(crate) fn lost() -> Self {
        Self {
            mode: MicrophoneMode::PushToTalk,
            release_delay: USUAL_DELAY,
            ..Self::default()
        }
    }

    pub fn of(&self, action: Action) -> Option<&Binding> {
        self.bindings[action as usize].as_ref()
    }

    pub fn mode(&self) -> MicrophoneMode {
        self.mode
    }

    /// In milliseconds.
    pub fn release_delay(&self) -> u16 {
        self.release_delay
    }

    /// Whether the mode has the shortcut it needs.
    pub fn is_complete(&self) -> bool {
        self.mode
            .needs()
            .is_none_or(|action| self.of(action).is_some())
    }

    /// Which other shortcut one press would mean too.
    pub fn taken_by(&self, action: Action, binding: &Binding) -> Option<Action> {
        let is_taken = |other: &Action| {
            *other != action && self.of(*other).is_some_and(|it| it.overlaps(binding))
        };
        Action::ALL.into_iter().find(is_taken)
    }

    /// Changes nothing if it says why not.
    pub fn set(&mut self, action: Action, binding: Option<Binding>) -> Result<(), NotChanged> {
        match &binding {
            None if self.mode.needs() == Some(action) => return Err(NotChanged::Needed),
            None => {}
            Some(binding) => {
                if let Some(other) = self.taken_by(action, binding) {
                    return Err(NotChanged::TakenBy(other));
                }
            }
        }
        self.bindings[action as usize] = binding;
        Ok(())
    }

    /// Back to what a new member has.
    pub fn reset(&mut self, action: Action) -> Result<(), NotChanged> {
        self.set(action, usual(action))
    }

    /// Without the shortcut it needs, nobody could be heard in it.
    pub fn set_mode(&mut self, mode: MicrophoneMode) -> Result<(), NotChanged> {
        if mode.needs().is_some_and(|it| self.of(it).is_none()) {
            return Err(NotChanged::Needed);
        }
        let begins = mode == MicrophoneMode::PushToTalk && self.mode != mode;
        if begins && self.release_delay == 0 {
            self.release_delay = USUAL_DELAY;
        }
        self.mode = mode;
        Ok(())
    }

    pub fn set_release_delay(&mut self, milliseconds: u16) {
        self.release_delay = milliseconds.min(LONGEST_DELAY);
    }

    /// Those that do something in this mode. A key that does nothing is not watched.
    pub(crate) fn used(&self) -> Vec<(Action, Binding)> {
        let is_used = |action: &Action| match action {
            Action::Mute | Action::Deafen => true,
            Action::PushToTalk | Action::PushToMute => self.mode.needs() == Some(*action),
        };
        let used = Action::ALL.into_iter().filter(is_used);
        used.filter_map(|action| Some((action, self.of(action)?.clone())))
            .collect()
    }

    /// What cannot be read must not let anybody be heard: whoever chose a mode that this
    /// version does not know stays silent, and so does whoever lost the shortcut for theirs.
    pub(crate) fn read(saved: &Map<String, Value>) -> Self {
        let mode = saved.get(MODE).map(|saved| {
            let known = MicrophoneMode::ALL.into_iter();
            let mut known = known.filter(|mode| saved == mode.name());
            known.next().unwrap_or(MicrophoneMode::PushToTalk)
        });
        let delay = saved.get(DELAY).and_then(Value::as_f64);
        let mut all = Self {
            bindings: [const { None }; 4],
            mode: mode.unwrap_or_default(),
            release_delay: delay.map_or(0, |it| it.round().clamp(0.0, LONGEST_DELAY.into()) as u16),
        };
        // First what the member chose, so that nothing usual is in its way.
        let chosen = |action: &Action| saved.contains_key(name(*action));
        for action in Action::ALL.into_iter().filter(chosen) {
            let binding = saved[name(action)].as_str().and_then(Binding::read);
            let is_free = |it: &Binding| all.taken_by(action, it).is_none();
            all.bindings[action as usize] = binding.filter(is_free);
        }
        for action in Action::ALL.into_iter().filter(|it| !chosen(it)) {
            let is_free = |it: &Binding| all.taken_by(action, it).is_none();
            all.bindings[action as usize] = usual(action).filter(is_free);
        }
        all
    }

    /// `null` for one that was cleared.
    pub(crate) fn write(&self) -> impl Iterator<Item = (&'static str, Value)> {
        let bindings = Action::ALL.map(|action| {
            let written = self.of(action).map(Binding::written);
            (name(action), written.map_or(Value::Null, Value::from))
        });
        let rest = [
            (MODE, self.mode.name().into()),
            (DELAY, self.release_delay.into()),
        ];
        bindings.into_iter().chain(rest)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn binding(written: &str) -> Option<Binding> {
        Some(Binding::read(written).unwrap())
    }

    fn read(saved: Value) -> Shortcuts {
        Shortcuts::read(saved.as_object().unwrap())
    }

    fn written(shortcuts: &Shortcuts) -> [String; 4] {
        Action::ALL.map(|it| shortcuts.of(it).map_or("-".into(), Binding::written))
    }

    #[test]
    fn a_new_member_has_what_todays_app_begins_with() {
        let usual = Shortcuts::default();
        let all = ["Control+Shift+KeyM", "Control+Shift+KeyD", "-", "-"];
        assert_eq!(written(&usual), all);
        assert_eq!((usual.mode(), usual.release_delay()), Default::default());
        assert!(read(json!({})) == usual);
    }

    #[test]
    fn one_press_never_means_two_things() {
        let mut all = Shortcuts::default();
        let taken = Err(NotChanged::TakenBy(Action::Mute));
        let clash = binding("ControlLeft+ShiftLeft+KeyM");
        assert_eq!(all.set(Action::PushToTalk, clash), taken);
        assert_eq!(written(&all)[2], "-");
        assert_eq!(all.set(Action::Mute, binding("ControlLeft+KeyM")), Ok(()));
        assert_eq!(
            all.set(Action::Deafen, binding("Control+Shift+KeyM")),
            Ok(())
        );
        // The usual one is taken now.
        let taken = Err(NotChanged::TakenBy(Action::Deafen));
        assert_eq!(all.reset(Action::Mute), taken);
        assert_eq!(written(&all)[0], "ControlLeft+KeyM");
        assert_eq!(all.set(Action::Deafen, None), Ok(()));
        assert_eq!(all.reset(Action::Mute), Ok(()));
        assert_eq!(all.reset(Action::Deafen), Ok(()));
        assert!(all == Shortcuts::default());
    }

    #[test]
    fn a_mode_keeps_the_shortcut_it_needs() {
        let mut all = Shortcuts::default();
        for (mode, action) in [
            (MicrophoneMode::PushToTalk, Action::PushToTalk),
            (MicrophoneMode::PushToMute, Action::PushToMute),
        ] {
            assert_eq!(all.set_mode(mode), Err(NotChanged::Needed));
            assert_eq!(all.mode(), MicrophoneMode::Open);
            all.set(action, binding("Mouse4")).unwrap();
            all.set_mode(mode).unwrap();
            for refused in [all.set(action, None), all.reset(action)] {
                assert_eq!(refused, Err(NotChanged::Needed));
            }
            // Another one takes its place at any time.
            all.set(action, binding("Mouse5")).unwrap();
            all.set_mode(MicrophoneMode::Open).unwrap();
            assert_eq!(all.reset(action), Ok(()));
        }
    }

    #[test]
    fn push_to_talk_begins_with_a_delay_that_can_be_turned_off() {
        let mut all = Shortcuts::default();
        all.set(Action::PushToTalk, binding("KeyV")).unwrap();
        all.set_mode(MicrophoneMode::PushToTalk).unwrap();
        assert_eq!(all.release_delay(), 200);
        all.set_release_delay(0);
        all.set_mode(MicrophoneMode::PushToTalk).unwrap();
        assert_eq!(all.release_delay(), 0);
        all.set_release_delay(5000);
        all.set_mode(MicrophoneMode::Open).unwrap();
        all.set_mode(MicrophoneMode::PushToTalk).unwrap();
        assert_eq!(all.release_delay(), 2000);
    }

    #[test]
    fn only_what_does_something_is_listened_for() {
        let mut all = Shortcuts::default();
        all.set(Action::PushToTalk, binding("KeyV")).unwrap();
        all.set(Action::PushToMute, binding("KeyB")).unwrap();
        all.set(Action::Deafen, None).unwrap();
        let used = |all: &Shortcuts| -> Vec<_> {
            all.used().into_iter().map(|(action, _)| action).collect()
        };
        assert_eq!(used(&all), [Action::Mute]);
        all.set_mode(MicrophoneMode::PushToMute).unwrap();
        assert_eq!(used(&all), [Action::Mute, Action::PushToMute]);
        all.set_mode(MicrophoneMode::PushToTalk).unwrap();
        assert_eq!(used(&all), [Action::Mute, Action::PushToTalk]);
    }

    #[test]
    fn what_cannot_be_read_lets_nobody_be_heard() {
        let all = read(json!({
            "muteShortcut": null, "deafenShortcut": 5, "pushToTalkShortcut": "KeyV+",
            "microphoneMode": "pushToTalk", "releaseDelay": -4,
        }));
        assert_eq!(written(&all), ["-"; 4]);
        assert_eq!(all.mode(), MicrophoneMode::PushToTalk);
        assert!(!all.is_complete());
        assert_eq!(all.release_delay(), 0);

        let newer = read(json!({ "microphoneMode": "whenIRaiseMyHand", "releaseDelay": 9e9 }));
        assert_eq!(newer.mode(), MicrophoneMode::PushToTalk);
        assert!(!newer.is_complete());
        assert_eq!(newer.release_delay(), 2000);
    }

    /// Two copies of the program, or a hand, may have written what no dialog allows.
    #[test]
    fn of_two_that_clash_the_chosen_one_stays() {
        let all = read(json!({ "pushToTalkShortcut": "ControlLeft+ShiftLeft+KeyM" }));
        let kept = ["-", "Control+Shift+KeyD", "ControlLeft+ShiftLeft+KeyM", "-"];
        assert_eq!(written(&all), kept);
        let all = read(json!({ "muteShortcut": "KeyV", "pushToMuteShortcut": "KeyV" }));
        assert_eq!(written(&all), ["KeyV", "Control+Shift+KeyD", "-", "-"]);
    }

    #[test]
    fn it_is_the_same_once_it_is_read_again_and_prints_no_key() {
        let mut all = Shortcuts::default();
        all.set(Action::PushToMute, binding("AltRight")).unwrap();
        all.set(Action::Deafen, None).unwrap();
        all.set_mode(MicrophoneMode::PushToMute).unwrap();
        all.set_release_delay(350);
        let saved: Map<String, Value> = all
            .write()
            .map(|(name, value)| (name.into(), value))
            .collect();
        assert!(Shortcuts::read(&saved) == all);
        assert_eq!(format!("{all:?}"), "Shortcuts");
    }
}
