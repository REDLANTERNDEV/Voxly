//! Receiving the `voxly:` link of a sign-in that starts in the member's browser.
//!
//! Installations only ever open `voxly:`, which the installed Voxly registers for the
//! whole computer. While this program waits it adds a registration for this Windows
//! user, which comes first, and removes it again. The installed one's is never changed.

use std::time::Duration;

#[cfg(windows)]
const SCHEME: &str = "voxly";
/// Joining or recovering an Account takes a while in the browser. Until then the
/// installed Voxly gets no links, so this is not longer than that needs.
const PATIENCE: Duration = Duration::from_secs(10 * 60);

#[derive(Debug)]
pub enum Failure {
    /// Only Windows can do this so far.
    Unsupported,
    /// Another program of this Windows user already opens Voxly links.
    Taken,
    /// No link came in time.
    Late,
    System(anyhow::Error),
}

/// For the log. The window has words of its own for it.
impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported => {
                formatter.write_str("Signing in with a browser works on Windows only")
            }
            Self::Taken => formatter
                .write_str("Another program of this Windows user already opens Voxly links"),
            Self::Late => formatter.write_str("The browser did not open this program in time"),
            Self::System(error) => write!(formatter, "Could not listen for the browser: {error:#}"),
        }
    }
}

impl std::error::Error for Failure {}

/// Links come here for as long as this lives, and at most for ten minutes.
pub struct Listening {
    end: tokio::time::Instant,
}

impl Listening {
    pub fn start() -> Result<Self, Failure> {
        if !cfg!(windows) {
            return Err(Failure::Unsupported);
        }
        #[cfg(windows)]
        registry::register(SCHEME)?;
        Ok(Self {
            end: tokio::time::Instant::now() + PATIENCE,
        })
    }

    /// The next one. Any page can open a link, so the first may not be the one.
    pub async fn link(&mut self) -> Result<String, Failure> {
        while tokio::time::Instant::now() < self.end {
            #[cfg(windows)]
            if let Some(link) = registry::take() {
                return Ok(link);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        Err(Failure::Late)
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        stop();
    }
}

/// Also at the start and the end of the program, in case it could not finish. Another
/// copy of the program that waits is left alone.
pub fn stop() {
    #[cfg(windows)]
    registry::unregister(SCHEME);
}

/// Windows starts the program again for the link. That one passes it on and ends, or
/// goes on by itself when this answers `false`: then no sign-in waits for a link.
pub fn deliver(link: &str) -> bool {
    #[cfg(windows)]
    return registry::deliver(link);
    #[cfg(not(windows))]
    {
        let _ = link;
        false
    }
}

#[cfg(windows)]
mod registry {
    use windows::{
        Win32::{
            Foundation::{CloseHandle, STILL_ACTIVE},
            System::Threading::{
                GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
        core::PWSTR,
    };
    use windows_registry::CURRENT_USER;

    use super::Failure;
    use crate::identity::{NAME, WAITING_KEY as OWN};

    const PROCESS: &str = "process";

    /// The copy of this program that waits for a link, if it still runs. Killed, it leaves
    /// its registration behind.
    fn waiting() -> Option<u32> {
        let id = CURRENT_USER.open(OWN).ok()?.get_u32(PROCESS).ok()?;
        (id == std::process::id() || is_this_program(id)).then_some(id)
    }

    /// Windows uses the number of an ended process again, so its file has to match.
    fn is_this_program(id: u32) -> bool {
        let Ok(own) = std::env::current_exe() else {
            return false;
        };
        let mut name = [0; 32768];
        let mut length = name.len() as u32;
        let mut state = 0;
        // SAFETY: the buffer and both numbers outlive the calls, `length` is the buffer's,
        // and the handle is closed once.
        let found = unsafe {
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else {
                return false;
            };
            let text = PWSTR(name.as_mut_ptr());
            let found = GetExitCodeProcess(process, &mut state)
                .and_then(|()| {
                    QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, text, &mut length)
                })
                .is_ok();
            let _ = CloseHandle(process);
            found
        };
        let file = String::from_utf16_lossy(&name[..length as usize]);
        found && state == STILL_ACTIVE.0 as u32 && file.eq_ignore_ascii_case(&own.to_string_lossy())
    }

    pub fn register(scheme: &str) -> Result<(), Failure> {
        let class = format!(r"Software\Classes\{scheme}");
        unregister(scheme);
        if CURRENT_USER.open(&class).is_ok() || waiting().is_some() {
            return Err(Failure::Taken);
        }
        write(&class).map_err(Failure::System)
    }

    fn write(class: &str) -> anyhow::Result<()> {
        let program = std::env::current_exe()?;
        CURRENT_USER
            .create(OWN)?
            .set_u32(PROCESS, std::process::id())?;
        let key = CURRENT_USER.create(class)?;
        key.set_string("", format!("URL:{NAME}"))?;
        key.set_string("URL Protocol", "")?;
        key.create(r"shell\open\command")?
            .set_string("", format!("\"{}\" \"%1\"", program.display()))?;
        Ok(())
    }

    pub fn unregister(scheme: &str) {
        let anothers = waiting().is_some_and(|id| id != std::process::id());
        if CURRENT_USER.open(OWN).is_ok() && !anothers {
            let _ = CURRENT_USER.remove_tree(format!(r"Software\Classes\{scheme}"));
            let _ = CURRENT_USER.remove_tree(OWN);
        }
    }

    pub fn deliver(link: &str) -> bool {
        waiting().is_some()
            && CURRENT_USER
                .options()
                .write()
                .open(OWN)
                .and_then(|own| own.set_string("link", link))
                .is_ok()
    }

    pub fn take() -> Option<String> {
        let own = CURRENT_USER.options().read().write().open(OWN).ok()?;
        let link = own.get_string("link").ok()?;
        let _ = own.remove_value("link");
        Some(link)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_link_arrives_and_nothing_stays_behind() {
            let scheme = "voxly-preview-test";
            let class = format!(r"Software\Classes\{scheme}");
            assert!(!deliver("nobody waits"));
            assert!(CURRENT_USER.open(OWN).is_err());

            register(scheme).unwrap();
            // What Windows itself reads: this user's entry over the computer's.
            let command = windows_registry::CLASSES_ROOT
                .open(format!(r"{scheme}\shell\open\command"))
                .unwrap()
                .get_string("")
                .unwrap();
            assert!(command.ends_with("\" \"%1\""));
            assert_eq!(take(), None);
            assert!(deliver("voxly://open?origin=x"));
            assert_eq!(take().as_deref(), Some("voxly://open?origin=x"));
            assert_eq!(take(), None);
            unregister(scheme);
            assert!(CURRENT_USER.open(&class).is_err());
            assert!(CURRENT_USER.open(OWN).is_err());

            // Killed while it waited: what it left takes no links, and goes.
            let mut ended = std::process::Command::new("cmd")
                .args(["/c", "exit"])
                .spawn()
                .unwrap();
            ended.wait().unwrap();
            register(scheme).unwrap();
            let own = CURRENT_USER.create(OWN).unwrap();
            own.set_u32(PROCESS, ended.id()).unwrap();
            assert!(!deliver("voxly://open?origin=x"));
            register(scheme).unwrap();
            assert!(deliver("voxly://open?origin=x"));
            unregister(scheme);
            assert!(CURRENT_USER.open(OWN).is_err());
            // It is this very program that runs, whatever number it is given.
            assert!(is_this_program(std::process::id()));

            // Somebody else's registration is neither replaced nor removed.
            CURRENT_USER.create(&class).unwrap();
            assert!(matches!(register(scheme), Err(Failure::Taken)));
            unregister(scheme);
            assert!(CURRENT_USER.open(&class).is_ok());
            CURRENT_USER.remove_tree(&class).unwrap();
        }
    }
}
