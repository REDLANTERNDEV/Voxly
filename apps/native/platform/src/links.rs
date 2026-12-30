//! Who opens the `voxly:` links of this computer.
//!
//! Installations only ever open `voxly:`. Today's Voxly registers it for the whole
//! computer. While that one is installed the links are its own: this program borrows them
//! for this Windows user while a sign-in waits for its link, and gives them back. Without
//! it, they come here.
//!
//! An entry of this program can outlive it, when it is killed while it borrows. A link then
//! starts this program, which settles that and passes the link on.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::{sync::mpsc, time::Instant};

/// Joining or recovering an Account takes a while in the browser. Until then today's Voxly
/// gets no links, so this is not longer than that needs.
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

/// Whose entry this user has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Preview,
    Another,
}

/// Where the computer keeps who opens the links. The user's entry comes before the
/// computer's.
pub trait Registry: Send + Sync {
    /// Today's Voxly, which every user of this computer has.
    fn installed(&self) -> Option<PathBuf>;
    fn own(&self) -> Option<Owner>;
    /// Makes the user's entry this program's. Unless it is `lasting`, Windows forgets it by
    /// itself when the user signs out of Windows.
    fn write(&self, lasting: bool) -> anyhow::Result<()>;
    fn remove(&self) -> anyhow::Result<()>;
    fn start(&self, program: &Path, link: &str) -> anyhow::Result<()>;
}

#[derive(Default)]
struct Waiting {
    /// Tells one sign-in from the next.
    turn: u64,
    link: Option<mpsc::UnboundedSender<String>>,
}

struct Inner {
    registry: Option<Box<dyn Registry>>,
    /// Held while the registry changes too, so that a sign-in and the end of the program do
    /// not undo each other.
    waiting: Mutex<Waiting>,
}

#[derive(Clone)]
pub struct Links(Arc<Inner>);

impl Links {
    pub fn here() -> Self {
        #[cfg(windows)]
        return Self::with(windows::Classes::new("voxly"));
        #[cfg(not(windows))]
        Self::nowhere()
    }

    /// For a script, which changes nothing on this computer.
    pub fn nowhere() -> Self {
        Self::over(None)
    }

    pub fn with(registry: impl Registry + 'static) -> Self {
        Self::over(Some(Box::new(registry)))
    }

    fn over(registry: Option<Box<dyn Registry>>) -> Self {
        Self(Arc::new(Inner {
            registry,
            waiting: Mutex::default(),
        }))
    }

    /// Whether a browser can open this program at all.
    pub fn can_arrive(&self) -> bool {
        self.0.registry.is_some()
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        let waiting = self.0.waiting.lock();
        waiting.unwrap_or_else(PoisonError::into_inner)
    }

    /// At the start and at the end of the program. No sign-in waits after this.
    pub fn settle(&self) {
        let mut waiting = self.waiting();
        waiting.link = None;
        self.give_back(&waiting);
    }

    /// The entry as it is while no sign-in waits.
    fn give_back(&self, _held: &Waiting) {
        let Some(registry) = &self.0.registry else {
            return;
        };
        let done = match (registry.own(), registry.installed()) {
            (Some(Owner::Another), _) | (None, Some(_)) => Ok(()),
            (Some(Owner::Preview), Some(_)) => registry.remove(),
            (_, None) => registry.write(true),
        };
        if let Err(error) = done {
            log::warn!("the links could not be settled: {error:#}");
        }
    }

    /// From here on the links come to this sign-in, until it lets go of them.
    pub fn borrow(&self) -> Result<Listening, Failure> {
        let registry = self.0.registry.as_ref().ok_or(Failure::Unsupported)?;
        let mut waiting = self.waiting();
        if registry.own() == Some(Owner::Another) {
            return Err(Failure::Taken);
        }
        let lasting = registry.installed().is_none();
        if let Err(error) = registry.write(lasting) {
            // It may have got half way.
            self.give_back(&waiting);
            return Err(Failure::System(error));
        }
        let (tell, links) = mpsc::unbounded_channel();
        waiting.turn += 1;
        waiting.link = Some(tell);
        Ok(Listening {
            owner: self.clone(),
            turn: waiting.turn,
            links,
            end: Instant::now() + PATIENCE,
        })
    }

    /// Whether a sign-in waited for a link, and has it now.
    pub fn deliver(&self, link: &str) -> bool {
        let waiting = self.waiting();
        let sent = waiting.link.as_ref().map(|to| to.send(link.to_owned()));
        matches!(sent, Some(Ok(())))
    }

    /// Whether today's Voxly is installed, and has the link now. Only for one that was read
    /// and found good.
    pub fn pass_on(&self, link: &str) -> bool {
        let Some(registry) = &self.0.registry else {
            return false;
        };
        let Some(program) = registry.installed() else {
            return false;
        };
        let started = registry.start(&program, link);
        if let Err(error) = &started {
            log::warn!("the installed Voxly did not start: {error:#}");
        }
        started.is_ok()
    }
}

/// Links come here for as long as this lives, and at most for ten minutes.
pub struct Listening {
    owner: Links,
    turn: u64,
    links: mpsc::UnboundedReceiver<String>,
    end: Instant,
}

impl Listening {
    /// The next one. Any page can open a link, so the first may not be the one.
    pub async fn link(&mut self) -> Result<String, Failure> {
        let next = tokio::time::timeout_at(self.end, self.links.recv()).await;
        next.ok().flatten().ok_or(Failure::Late)
    }

    /// Gives the links back. Returns the ones that came meanwhile and nobody has read.
    pub fn end(mut self) -> Vec<String> {
        self.give_back();
        std::iter::from_fn(|| self.links.try_recv().ok()).collect()
    }

    fn give_back(&mut self) {
        let mut waiting = self.owner.waiting();
        if waiting.turn == self.turn && waiting.link.take().is_some() {
            self.owner.give_back(&waiting);
        }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.give_back();
    }
}

/// The program in a command that hands it the link and nothing else.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn program_in(command: &str) -> Option<PathBuf> {
    let (program, rest) = command.trim().strip_prefix('"')?.split_once('"')?;
    (!program.is_empty() && rest.trim() == "\"%1\"").then(|| program.into())
}

/// A computer to test with.
#[cfg(any(test, feature = "pretend"))]
pub mod pretend {
    use super::*;

    #[derive(Default)]
    pub struct State {
        pub installed: Option<PathBuf>,
        /// And whether it lasts.
        pub own: Option<(Owner, bool)>,
        /// What today's Voxly was started with.
        pub started: Vec<(PathBuf, String)>,
        pub broken: bool,
    }

    /// It stays as it is when the program that used it is gone.
    #[derive(Clone, Default)]
    pub struct Computer(Arc<Mutex<State>>);

    impl Computer {
        pub fn with_voxly() -> Self {
            let computer = Self::default();
            computer.state().installed = Some("today's Voxly".into());
            computer
        }

        pub fn state(&self) -> MutexGuard<'_, State> {
            self.0.lock().unwrap()
        }

        /// Where Windows takes a link.
        pub fn opens(&self) -> &'static str {
            let state = self.state();
            match (&state.own, &state.installed) {
                (Some((Owner::Preview, _)), _) => "Preview",
                (Some((Owner::Another, _)), _) => "another program",
                (None, Some(_)) => "today's Voxly",
                (None, None) => "nothing",
            }
        }
    }

    impl Registry for Computer {
        fn installed(&self) -> Option<PathBuf> {
            self.state().installed.clone()
        }

        fn own(&self) -> Option<Owner> {
            self.state().own.map(|(owner, _)| owner)
        }

        fn write(&self, lasting: bool) -> anyhow::Result<()> {
            self.state().own = Some((Owner::Preview, lasting));
            anyhow::ensure!(!self.state().broken, "it broke half way");
            Ok(())
        }

        fn remove(&self) -> anyhow::Result<()> {
            self.state().own = None;
            Ok(())
        }

        fn start(&self, program: &Path, link: &str) -> anyhow::Result<()> {
            let started = (program.to_owned(), link.to_owned());
            self.state().started.push(started);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(windows)]
mod windows {
    use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};

    use super::*;
    use crate::identity::NAME;

    pub struct Classes {
        class: String,
    }

    impl Classes {
        pub fn new(scheme: &str) -> Self {
            Self {
                class: format!(r"Software\Classes\{scheme}"),
            }
        }

        /// What every entry of this program says, and no other.
        fn mark() -> String {
            format!("URL:{NAME}")
        }

        fn create(path: &str, lasting: bool) -> windows_registry::Result<Key> {
            let mut options = CURRENT_USER.options();
            options.read().write().create();
            if !lasting {
                options.volatile();
            }
            options.open(path)
        }
    }

    impl Registry for Classes {
        fn installed(&self) -> Option<PathBuf> {
            let command = format!(r"{}\shell\open\command", self.class);
            let command = LOCAL_MACHINE.open(command).ok()?.get_string("").ok()?;
            program_in(&command).filter(|program| program.is_file())
        }

        fn own(&self) -> Option<Owner> {
            let class = CURRENT_USER.open(&self.class).ok()?;
            match class.get_string("") {
                Ok(name) if name == Self::mark() => Some(Owner::Preview),
                // Left before anything was in it.
                Err(_) if class.open("shell").is_err() => None,
                _ => Some(Owner::Another),
            }
        }

        fn write(&self, lasting: bool) -> anyhow::Result<()> {
            let program = std::env::current_exe()?;
            // Whether an entry lasts is decided when it is made.
            if CURRENT_USER.open(&self.class).is_ok() {
                self.remove()?;
            }
            // The mark first: whatever comes of the rest, this program knows its own.
            let class = Self::create(&self.class, lasting)?;
            class.set_string("", Self::mark())?;
            class.set_string("URL Protocol", "")?;
            let mut path = self.class.clone();
            for part in ["shell", "open", "command"] {
                path = format!(r"{path}\{part}");
                Self::create(&path, lasting)?;
            }
            CURRENT_USER
                .options()
                .write()
                .open(&path)?
                .set_string("", format!("\"{}\" \"%1\"", program.display()))?;
            Ok(())
        }

        fn remove(&self) -> anyhow::Result<()> {
            Ok(CURRENT_USER.remove_tree(&self.class)?)
        }

        fn start(&self, program: &Path, link: &str) -> anyhow::Result<()> {
            std::process::Command::new(program).arg(link).spawn()?;
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn windows_reads_the_entry_and_nothing_of_it_stays() {
            let scheme = "voxly-preview-test";
            let classes = Classes::new(scheme);
            let _ = CURRENT_USER.remove_tree(&classes.class);
            assert_eq!(classes.own(), None);
            assert_eq!(classes.installed(), None);

            for lasting in [false, true, false] {
                classes.write(lasting).unwrap();
                assert_eq!(classes.own(), Some(Owner::Preview));
                // What Windows itself reads: this user's entry over the computer's.
                let command = windows_registry::CLASSES_ROOT
                    .open(format!(r"{scheme}\shell\open\command"))
                    .unwrap()
                    .get_string("")
                    .unwrap();
                assert_eq!(program_in(&command), std::env::current_exe().ok());
            }
            classes.remove().unwrap();
            assert!(CURRENT_USER.open(&classes.class).is_err());

            // Ended before it wrote anything into it.
            CURRENT_USER.create(&classes.class).unwrap();
            assert_eq!(classes.own(), None);
            classes.write(true).unwrap();
            assert_eq!(classes.own(), Some(Owner::Preview));
            classes.remove().unwrap();

            let another = CURRENT_USER.create(&classes.class).unwrap();
            another.create(r"shell\open\command").unwrap();
            assert_eq!(classes.own(), Some(Owner::Another));
            another.set_string("", "URL:Another").unwrap();
            assert_eq!(classes.own(), Some(Owner::Another));
            CURRENT_USER.remove_tree(&classes.class).unwrap();
        }
    }
}
