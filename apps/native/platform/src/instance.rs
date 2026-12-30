//! One copy of the program for each user. A second one hands over what it was started for,
//! and ends.
//!
//! The lock is a file, which the computer lets go of however the program ends. What is
//! handed over comes from another program, so it is trusted no more than a link from a page.

use std::{
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// What a second copy was started for. A link may hold anything, so this cannot be logged.
#[derive(Clone, PartialEq, Eq)]
pub enum Message {
    Show,
    Link(String),
}

/// No link is longer.
const LONGEST: usize = 4096;
/// For the first copy to come up, or to end.
const PATIENCE: Duration = Duration::from_secs(5);

impl Message {
    /// Whether this looks like one of today's links, in any case, as Windows takes it.
    pub fn is_link(text: &str) -> bool {
        let start = text.get(..6);
        start.is_some_and(|start| start.eq_ignore_ascii_case("voxly:"))
    }

    fn text(&self) -> &str {
        match self {
            Self::Show => "show",
            Self::Link(link) => link,
        }
    }

    fn read(bytes: &[u8]) -> Option<Self> {
        match std::str::from_utf8(bytes).ok()? {
            "show" => Some(Self::Show),
            link if Self::is_link(link) && link.len() <= LONGEST => Some(Self::Link(link.into())),
            _ => None,
        }
    }
}

/// The one copy. The place is free again when this is gone.
pub struct First {
    folder: PathBuf,
    /// There is none when the computer cannot lock. Two copies are better than no Voxly.
    lock: Option<File>,
}

/// `None` when another copy runs. It has the message, unless it does not answer.
pub fn take_place(folder: &Path, message: &Message) -> Option<First> {
    take_place_within(PATIENCE, folder, message)
}

fn take_place_within(patience: Duration, folder: &Path, message: &Message) -> Option<First> {
    let first = |lock| First {
        folder: folder.to_owned(),
        lock,
    };
    let file = fs::create_dir_all(folder).and_then(|()| {
        let mut options = File::options();
        let options = options.read(true).write(true).create(true).truncate(false);
        options.open(folder.join("instance.lock"))
    });
    let Ok(file) = file else {
        return Some(first(None));
    };
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Some(first(Some(file))),
            Err(TryLockError::Error(_)) => return Some(first(None)),
            Err(TryLockError::WouldBlock) => {}
        }
        if system::hand_over(folder, message.text().as_bytes()) || start.elapsed() > patience {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

impl First {
    pub fn is_locked(&self) -> bool {
        self.lock.is_some()
    }

    /// Hears of every later copy, on a thread of its own and until the program ends. `heard`
    /// says whether the message was taken. A program that is ending takes none, and the later
    /// copy waits for its place.
    pub fn listen(&self, heard: impl Fn(Message) -> bool + Send + 'static) -> anyhow::Result<()> {
        if !self.is_locked() {
            return Ok(());
        }
        system::listen(&self.folder, move |bytes| {
            Message::read(bytes).is_some_and(&heard)
        })
    }
}

/// Through a hidden window, whose name only programs on the same desktop can look for.
#[cfg(windows)]
mod system {
    use std::path::Path;

    use windows::{
        Win32::{
            Foundation::{LPARAM, LRESULT, WPARAM},
            System::DataExchange::COPYDATASTRUCT,
            UI::WindowsAndMessaging::{
                AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, SMTO_ABORTIFHUNG,
                SendMessageTimeoutW, WM_COPYDATA,
            },
        },
        core::{HSTRING, PCWSTR},
    };

    use super::LONGEST;
    use crate::{hidden, identity::INSTANCE};

    /// Tells these messages from what other programs may send to every window.
    const KIND: usize = 0x766f_786c;

    pub fn hand_over(_: &Path, message: &[u8]) -> bool {
        let data = COPYDATASTRUCT {
            dwData: KIND,
            cbData: message.len() as u32,
            lpData: message.as_ptr() as *mut _,
        };
        let mut taken = 0;
        // SAFETY: the data and the answer outlive the call, which waits for the other side.
        unsafe {
            let Ok(window) = FindWindowW(&HSTRING::from(INSTANCE), PCWSTR::null()) else {
                return false;
            };
            // Windows lets only the program in front bring another one there.
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            let _ = AllowSetForegroundWindow(process);
            let sent = SendMessageTimeoutW(
                window,
                WM_COPYDATA,
                WPARAM(0),
                LPARAM(&raw const data as isize),
                SMTO_ABORTIFHUNG,
                2000,
                Some(&mut taken),
            );
            sent.0 != 0 && taken == 1
        }
    }

    pub fn listen(_: &Path, heard: impl Fn(&[u8]) -> bool + Send + 'static) -> anyhow::Result<()> {
        let window = move |_, message, _, data: LPARAM| {
            if message != WM_COPYDATA {
                return None;
            }
            // SAFETY: Windows copied this into the program, and keeps it during the message.
            let bytes = unsafe {
                let data = (data.0 as *const COPYDATASTRUCT).as_ref()?;
                if data.dwData != KIND || data.lpData.is_null() || data.cbData as usize > LONGEST {
                    return Some(LRESULT(0));
                }
                std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize)
            };
            Some(LRESULT(heard(bytes).into()))
        };
        hidden::open(INSTANCE, |_| Box::new(window)).map(|_| ())
    }
}

/// Through a socket next to the lock.
#[cfg(unix)]
mod system {
    use std::{
        fs,
        io::{Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        path::{Path, PathBuf},
        time::Duration,
    };

    use super::LONGEST;

    const WAIT: Option<Duration> = Some(Duration::from_secs(2));

    fn socket(folder: &Path) -> PathBuf {
        folder.join("instance")
    }

    pub fn hand_over(folder: &Path, message: &[u8]) -> bool {
        let talk = || {
            let mut other = UnixStream::connect(socket(folder))?;
            other.set_read_timeout(WAIT)?;
            other.set_write_timeout(WAIT)?;
            other.write_all(message)?;
            other.shutdown(std::net::Shutdown::Write)?;
            let mut taken = [0];
            other.read_exact(&mut taken)?;
            std::io::Result::Ok(taken == [1])
        };
        talk().unwrap_or(false)
    }

    pub fn listen(
        folder: &Path,
        heard: impl Fn(&[u8]) -> bool + Send + 'static,
    ) -> anyhow::Result<()> {
        let socket = socket(folder);
        // Whoever left it is gone, since the lock is held here.
        let _ = fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        std::thread::Builder::new()
            .name("other-copies".into())
            .spawn(move || {
                for other in listener.incoming().flatten() {
                    let _ = hear(other, &heard);
                }
            })?;
        Ok(())
    }

    fn hear(mut other: UnixStream, heard: &impl Fn(&[u8]) -> bool) -> std::io::Result<()> {
        other.set_read_timeout(WAIT)?;
        other.set_write_timeout(WAIT)?;
        let mut message = Vec::new();
        (&mut other)
            .take(LONGEST as u64 + 1)
            .read_to_end(&mut message)?;
        other.write_all(&[heard(&message).into()])
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    };

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let id = std::process::id();
            Self(std::env::temp_dir().join(format!("voxly-{name}-{id}")))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const LINK: &str = "voxly://open?origin=https%3A%2F%2Fchat.example";

    /// One test, because on Windows every first copy has the same window.
    #[test]
    fn a_second_copy_hands_over_and_ends() {
        let folder = Folder::new("instance");
        let first = take_place(&folder.0, &Message::Show).unwrap();
        assert!(first.is_locked());
        // One that never answers is not waited for long.
        let soon = Duration::from_millis(100);
        assert!(take_place_within(soon, &folder.0, &Message::Show).is_none());

        // The first may still be coming up as the second starts.
        let second = std::thread::spawn({
            let folder = folder.0.clone();
            move || take_place(&folder, &Message::Link(LINK.into())).is_none()
        });
        std::thread::sleep(Duration::from_millis(200));
        let (tell, heard) = mpsc::channel();
        let taken = Arc::new(AtomicBool::new(true));
        let takes = taken.clone();
        first
            .listen(move |message| takes.load(Ordering::Acquire) && tell.send(message).is_ok())
            .unwrap();
        assert!(second.join().unwrap());
        assert!(heard.recv().unwrap() == Message::Link(LINK.into()));

        assert!(take_place(&folder.0, &Message::Show).is_none());
        assert!(heard.recv().unwrap() == Message::Show);

        // Whatever else is sent there does nothing.
        for nonsense in [
            b"".as_slice(),
            b"quit",
            b"https://chat.example",
            b"voxly:\xff",
            format!("voxly:{}", "a".repeat(LONGEST)).as_bytes(),
        ] {
            assert!(!system::hand_over(&folder.0, nonsense));
        }
        assert!(heard.try_recv().is_err());

        // One that is ending takes nothing more, and its place is free as soon as it has ended.
        taken.store(false, Ordering::Release);
        assert!(take_place_within(soon, &folder.0, &Message::Show).is_none());
        assert!(heard.try_recv().is_err());
        drop(first);
        assert!(take_place(&folder.0, &Message::Show).unwrap().is_locked());
    }

    #[test]
    fn a_computer_that_cannot_lock_still_starts_the_program() {
        let folder = Folder::new("unlocked");
        fs::write(&folder.0, "a file, where the folder should be").unwrap();
        let first = take_place(&folder.0, &Message::Show).unwrap();
        assert!(!first.is_locked());
        first.listen(|_| true).unwrap();
        fs::remove_file(&folder.0).unwrap();
    }

    #[test]
    fn a_link_is_one_in_any_case() {
        for link in [LINK, "VOXLY://open", "Voxly:anything"] {
            assert!(Message::is_link(link), "{link}");
        }
        for other in ["", "voxly", "https://voxly:3000", "--lab", "voxlü:"] {
            assert!(!Message::is_link(other), "{other}");
        }
    }
}
