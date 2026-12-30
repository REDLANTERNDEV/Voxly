//! Whether somebody uses this computer, in whatever program.
//!
//! Windows keeps the time of the last input in the session, and which desktop has it. A
//! look says at most that somebody is here or that the computer was locked. What was typed
//! or where is never asked for.

/// How long between two looks. A locked computer shows within that time.
pub const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// There was input, or the computer was unlocked.
    Input,
    Locked,
}

/// What the look before saw, so that only news is told.
#[derive(Default)]
pub struct Watch {
    last_input: Option<u32>,
    locked: bool,
}

impl Watch {
    /// `None` without news, or where this program does not know how to look.
    pub fn look(&mut self) -> Option<Activity> {
        let (last_input, locked) = sample()?;
        self.observe(last_input, locked)
    }

    /// Whether `look` sees input for other programs too.
    pub fn is_machine_wide() -> bool {
        cfg!(windows)
    }

    /// `last_input` is a time that only counts when it moves. The first says nothing, since
    /// that input may be from long ago.
    fn observe(&mut self, last_input: u32, locked: bool) -> Option<Activity> {
        let before = self.last_input.replace(last_input);
        let was_locked = std::mem::replace(&mut self.locked, locked);
        if locked {
            // Input on the lock screen does not say that the member is back.
            return (!was_locked).then_some(Activity::Locked);
        }
        let moved = before.is_some_and(|before| before != last_input);
        (was_locked || moved).then_some(Activity::Input)
    }
}

/// When the last input was, and whether the computer is locked: then another desktop has
/// the input, which this program may not open.
#[cfg(windows)]
fn sample() -> Option<(u32, bool)> {
    use windows::Win32::{
        System::StationsAndDesktops::{
            CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_SWITCHDESKTOP, OpenInputDesktop,
        },
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if !GetLastInputInfo(&raw mut info).as_bool() {
            return None;
        }
        let desktop = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP);
        let locked = desktop.is_err();
        if let Ok(desktop) = desktop {
            let _ = CloseDesktop(desktop);
        }
        Some((info.dwTime, locked))
    }
}

#[cfg(not(windows))]
fn sample() -> Option<(u32, bool)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_input_since_the_last_look_is_news() {
        let mut watch = Watch::default();
        assert_eq!(watch.observe(100, false), None);
        assert_eq!(watch.observe(100, false), None);
        assert_eq!(watch.observe(250, false), Some(Activity::Input));
        assert_eq!(watch.observe(250, false), None);
        // The clock starts again after 49.7 days.
        assert_eq!(watch.observe(3, false), Some(Activity::Input));
    }

    #[test]
    fn a_lock_is_told_once_and_the_unlock_is_input() {
        let mut watch = Watch::default();
        watch.observe(100, false);
        assert_eq!(watch.observe(100, true), Some(Activity::Locked));
        assert_eq!(watch.observe(400, true), None);
        assert_eq!(watch.observe(400, false), Some(Activity::Input));
        // Started while the computer is locked.
        assert_eq!(Watch::default().observe(100, true), Some(Activity::Locked));
    }
}
