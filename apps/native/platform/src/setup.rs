//! The installed program, and putting a newer one in its place.
//!
//! It is installed for every user of the computer, in a folder where only administrators can
//! write. So this program cannot replace itself: it asks Windows to start it a second time
//! with an administrator's rights, and that one runs the installer.

use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::Command,
};

use crate::window::Handle;

/// How the installer is told that the program takes care of the rest.
const QUIETLY: [&str; 2] = ["/S", "/UPDATE"];

/// The folder of the installed program, if this is the installed program. It is spelled as
/// the installer registered it, and only administrators can change that. This program may have
/// been started by another way there, which the member's own programs can turn elsewhere.
pub fn installed_folder() -> Option<PathBuf> {
    let own = std::env::current_exe().ok()?;
    let folder = own.parent()?;
    if_same(folder, system::installed_folder()?)
}

fn if_same(own: &Path, installed: PathBuf) -> Option<PathBuf> {
    // The longer spelling that this gives is not for others: installers trip over it.
    let same = own.canonicalize().ok()? == installed.canonicalize().ok()?;
    same.then_some(installed)
}

/// The installer at work, with an administrator's rights.
pub struct Running(Box<dyn FnOnce() -> bool + Send>);

impl Running {
    /// `finished` waits for its end, and says whether the new version is there.
    pub fn new(finished: impl FnOnce() -> bool + Send + 'static) -> Self {
        Self(Box::new(finished))
    }

    /// This can take minutes.
    pub fn wait(self) -> bool {
        (self.0)()
    }
}

/// Starts the installed program once more, with an administrator's rights, after Windows has asked the
/// member over `window`. Without their consent there is nothing. This waits for the answer.
pub fn ask_administrator(
    window: Option<Handle>,
    arguments: &[&OsStr],
) -> io::Result<Option<Running>> {
    system::ask_administrator(window, arguments)
}

/// Runs an installer from a folder where only administrators can write, and says whether it
/// did its work. This program has their rights already.
pub fn install(setup: &Path) -> io::Result<bool> {
    let folder = setup.parent().unwrap_or(Path::new("."));
    // An installer unpacks parts of itself, and loads them. Where the member's own programs
    // can write, one of them could put its own there.
    let mut command = Command::new(setup);
    command.args(QUIETLY).current_dir(folder);
    for name in ["TEMP", "TMP"] {
        command.env(name, folder);
    }
    Ok(command.status()?.success())
}

/// Starts the program that is installed now, with the rights this one has. `own` is where
/// this one was started from.
pub fn start(own: &Path, option: &str) -> io::Result<()> {
    Command::new(own).arg(option).spawn().map(|_| ())
}

/// Each as one argument, as Windows programs take a command line apart. No path on Windows
/// has a quotation mark, and none of these ends in a backslash.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn command_line(arguments: &[&OsStr]) -> Option<std::ffi::OsString> {
    let mut line = std::ffi::OsString::new();
    for argument in arguments {
        let bytes = argument.as_encoded_bytes();
        if bytes.contains(&b'"') || bytes.ends_with(b"\\") {
            return None;
        }
        if !line.is_empty() {
            line.push(" ");
        }
        line.push("\"");
        line.push(argument);
        line.push("\"");
    }
    Some(line)
}

#[cfg(windows)]
mod system {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use windows::{
        Win32::{
            Foundation::{ERROR_CANCELLED, HANDLE, HWND, WAIT_OBJECT_0},
            System::{
                Com::{
                    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
                    CoUninitialize,
                },
                Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
            },
            UI::{
                Shell::{
                    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
                },
                WindowsAndMessaging::SW_HIDE,
            },
        },
        core::{HSTRING, PCWSTR, w},
    };
    use windows_registry::LOCAL_MACHINE;

    use super::*;
    use crate::identity::{INSTALLED, PROGRAM};

    pub fn installed_folder() -> Option<PathBuf> {
        let entry = LOCAL_MACHINE.open(INSTALLED).ok()?;
        entry.get_string("InstallLocation").ok().map(PathBuf::from)
    }

    pub fn ask_administrator(
        window: Option<Handle>,
        arguments: &[&OsStr],
    ) -> io::Result<Option<Running>> {
        let folder = super::installed_folder().ok_or(io::ErrorKind::NotFound)?;
        let program = HSTRING::from(folder.join(PROGRAM).as_os_str());
        let line = command_line(arguments).ok_or(io::ErrorKind::InvalidInput)?;
        let line = HSTRING::from(line);
        let mut request = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // The thread waits for the answer here, and wants the process it leads to.
            fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
            hwnd: window.map_or(HWND::default(), Handle::raw),
            lpVerb: w!("runas"),
            lpFile: PCWSTR(program.as_ptr()),
            lpParameters: PCWSTR(line.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        // SAFETY: the texts outlive the call. COM is let go of only if it was taken here.
        let asked = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let asked = ShellExecuteExW(&mut request);
            if com.is_ok() {
                CoUninitialize();
            }
            asked
        };
        match asked {
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(error) => return Err(error.into()),
            Ok(()) if request.hProcess.is_invalid() => {
                return Err(io::Error::other("Windows started nothing"));
            }
            Ok(()) => {}
        }
        // SAFETY: the call above made this handle for its caller, and nobody else has it.
        let process = unsafe { OwnedHandle::from_raw_handle(request.hProcess.0) };
        Ok(Some(Running::new(move || {
            let process = HANDLE(process.as_raw_handle());
            let mut code = 1;
            // SAFETY: the handle is open until this closure ends, and so is the number.
            unsafe {
                WaitForSingleObject(process, INFINITE) == WAIT_OBJECT_0
                    && GetExitCodeProcess(process, &mut code).is_ok()
                    && code == 0
            }
        })))
    }
}

#[cfg(not(windows))]
mod system {
    use super::*;

    pub fn installed_folder() -> Option<PathBuf> {
        None
    }

    pub fn ask_administrator(_: Option<Handle>, _: &[&OsStr]) -> io::Result<Option<Running>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test, a build or a copy that somebody unpacked replaces nothing.
    #[test]
    fn only_the_installed_program_is_the_installed_one() {
        assert_eq!(installed_folder(), None);
    }

    /// Any program can make another way to the folder, and turn it elsewhere later.
    #[cfg(unix)]
    #[test]
    fn the_installed_folder_is_the_one_that_was_registered() {
        let folder = std::env::temp_dir().join(format!("voxly-ways-{}", std::process::id()));
        let (installed, way) = (folder.join("installed"), folder.join("way"));
        std::fs::create_dir_all(&installed).unwrap();
        std::os::unix::fs::symlink(&installed, &way).unwrap();
        assert_eq!(if_same(&way, installed.clone()), Some(installed.clone()));
        assert_eq!(if_same(&folder, installed), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn each_argument_stays_one() {
        let line = |arguments: &[&str]| {
            let arguments: Vec<_> = arguments.iter().map(OsStr::new).collect();
            command_line(&arguments).map(|line| line.into_string().unwrap())
        };
        assert_eq!(
            line(&["--install", r"C:\Users\Ada L\setup.exe"]).unwrap(),
            r#""--install" "C:\Users\Ada L\setup.exe""#
        );
        assert_eq!(line(&["a\" --lab"]), None);
        assert_eq!(line(&[r"C:\folder\"]), None);
    }

    #[cfg(unix)]
    #[test]
    fn an_installer_is_quiet_and_unpacks_beside_itself() {
        use std::os::unix::fs::PermissionsExt;

        let folder = std::env::temp_dir().join(format!("voxly-setup-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let setup = folder.join("setup");
        let says = "#!/bin/sh\necho \"$* $TEMP $TMP\" > heard\ntest ! -e broken\n";
        std::fs::write(&setup, says).unwrap();
        std::fs::set_permissions(&setup, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(install(&setup).unwrap());
        let heard = std::fs::read_to_string(folder.join("heard")).unwrap();
        let there = folder.display();
        assert_eq!(heard, format!("/S /UPDATE {there} {there}\n"));
        std::fs::write(folder.join("broken"), "").unwrap();
        assert!(!install(&setup).unwrap());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
