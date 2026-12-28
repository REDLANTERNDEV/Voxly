//! Receiving the `voxly:` link of a sign-in that starts in the member's browser.
//!
//! The installed Voxly registers that link for the whole computer. While this
//! program waits it adds a registration for this Windows user, which comes first,
//! and removes it again. The installed one's is never changed.

use std::time::Duration;

use anyhow::{Result, bail};

#[cfg(windows)]
const SCHEME: &str = "voxly";
/// A launch lasts three minutes on the server.
const PATIENCE: Duration = Duration::from_secs(180);

/// Links come here for as long as this lives.
pub struct Listening(());

impl Listening {
    pub fn start() -> Result<Self> {
        if !cfg!(windows) {
            bail!("Signing in with a browser works on Windows only");
        }
        #[cfg(windows)]
        registry::register(SCHEME)?;
        Ok(Self(()))
    }

    pub async fn link(self) -> Result<String> {
        let end = tokio::time::Instant::now() + PATIENCE;
        while tokio::time::Instant::now() < end {
            #[cfg(windows)]
            if let Some(link) = registry::take() {
                return Ok(link);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        bail!("The browser did not open this program in time")
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        stop();
    }
}

/// Also at the start and the end of the program, in case it could not finish.
pub fn stop() {
    #[cfg(windows)]
    registry::unregister(SCHEME);
}

/// Windows starts the program again for the link. That one passes it on and ends.
#[cfg(windows)]
pub fn deliver(link: &str) {
    registry::deliver(link);
}

#[cfg(windows)]
mod registry {
    use anyhow::{Result, bail};
    use windows_registry::CURRENT_USER;

    /// Exists only while this program is registered.
    const OWN: &str = r"Software\VoxlyPreview";

    pub fn register(scheme: &str) -> Result<()> {
        let class = format!(r"Software\Classes\{scheme}");
        if CURRENT_USER.open(&class).is_ok() && CURRENT_USER.open(OWN).is_err() {
            bail!("Another program of this Windows user already opens Voxly links");
        }
        let program = std::env::current_exe()?;
        CURRENT_USER.create(OWN)?;
        let key = CURRENT_USER.create(&class)?;
        key.set_string("", "URL:Voxly Preview")?;
        key.set_string("URL Protocol", "")?;
        key.create(r"shell\open\command")?
            .set_string("", format!("\"{}\" \"%1\"", program.display()))?;
        Ok(())
    }

    pub fn unregister(scheme: &str) {
        if CURRENT_USER.open(OWN).is_ok() {
            let _ = CURRENT_USER.remove_tree(format!(r"Software\Classes\{scheme}"));
            let _ = CURRENT_USER.remove_tree(OWN);
        }
    }

    pub fn deliver(link: &str) {
        if let Ok(own) = CURRENT_USER.options().write().open(OWN) {
            let _ = own.set_string("link", link);
        }
    }

    pub fn take() -> Option<String> {
        CURRENT_USER.open(OWN).ok()?.get_string("link").ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_link_arrives_and_nothing_stays_behind() {
            let scheme = "voxly-preview-test";
            let class = format!(r"Software\Classes\{scheme}");
            deliver("nobody waits");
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
            deliver("voxly://open?origin=x");
            assert_eq!(take().as_deref(), Some("voxly://open?origin=x"));
            unregister(scheme);
            assert!(CURRENT_USER.open(&class).is_err());
            assert!(CURRENT_USER.open(OWN).is_err());

            // Somebody else's registration is neither replaced nor removed.
            CURRENT_USER.create(&class).unwrap();
            assert!(register(scheme).is_err());
            unregister(scheme);
            assert!(CURRENT_USER.open(&class).is_ok());
            CURRENT_USER.remove_tree(&class).unwrap();
        }
    }
}
