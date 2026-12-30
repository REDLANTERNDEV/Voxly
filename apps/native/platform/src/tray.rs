//! The icon beside the clock, and its menu. Only Windows has one so far.

/// What the member chose there. Pressing the icon itself is `Show`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Show,
    Home,
    Update,
    Quit,
}

/// In the member's language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Labels {
    pub name: String,
    pub show: String,
    pub home: String,
    pub update: String,
    pub quit: String,
}

/// Gone when this is dropped.
pub struct Tray {
    #[cfg(windows)]
    icon: windows::Icon,
}

impl Tray {
    /// `chosen` is called on a thread of its own.
    pub fn start(labels: Labels, chosen: impl Fn(Choice) + Send + 'static) -> Option<Self> {
        #[cfg(windows)]
        return match windows::Icon::start(labels, chosen) {
            Ok(icon) => Some(Self { icon }),
            Err(error) => {
                log::warn!("there is no icon beside the clock: {error:#}");
                None
            }
        };
        #[cfg(not(windows))]
        {
            let _ = (labels, chosen);
            None
        }
    }

    pub fn relabel(&self, labels: Labels) {
        #[cfg(windows)]
        self.icon.relabel(labels);
        #[cfg(not(windows))]
        let _ = labels;
    }

    /// Whether Windows shows it now. It may not have a taskbar at the moment.
    pub fn is_shown(&self) -> bool {
        #[cfg(windows)]
        return self.icon.is_shown();
        #[cfg(not(windows))]
        false
    }
}

/// The picture closest to that size in an `.ico` file, but no smaller if there is one.
#[cfg(any(windows, test))]
fn picture(ico: &[u8], size: u32) -> Option<&[u8]> {
    let number = |at: usize, length: usize| {
        let bytes = ico.get(at..at + length)?;
        let bytes = bytes.iter().rev();
        Some(bytes.fold(0, |number, byte| number << 8 | *byte as usize))
    };
    let count = number(4, 2)?;
    let pictures = (0..count).filter_map(|index| {
        let entry = 6 + index * 16;
        let width = match number(entry, 1)? {
            0 => 256,
            width => width as u32,
        };
        let (length, start) = (number(entry + 8, 4)?, number(entry + 12, 4)?);
        Some((width, ico.get(start..start.checked_add(length)?)?))
    });
    let best = pictures.min_by_key(|(width, _)| (*width < size, width.abs_diff(size)));
    best.map(|(_, picture)| picture)
}

#[cfg(windows)]
mod windows {
    use std::{
        cell::Cell,
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicBool, Ordering},
        },
    };

    use anyhow::{Context as _, Result};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, WPARAM},
            UI::{
                HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi},
                Shell::{
                    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                    NIM_SETFOCUS, NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4,
                    NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
                },
                WindowsAndMessaging::{
                    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, DestroyIcon,
                    DestroyMenu, GetSystemMetrics, HICON, LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING,
                    PostMessageW, RegisterWindowMessageW, SM_CXSMICON, SM_MENUDROPALIGNMENT,
                    SetForegroundWindow, SetMenuDefaultItem, TPM_LEFTALIGN, TPM_NONOTIFY,
                    TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_APP,
                    WM_CONTEXTMENU, WM_NULL,
                },
            },
        },
        core::{HSTRING, PCWSTR, w},
    };

    use super::{Choice, Labels, picture};
    use crate::{hidden, identity};

    /// Today's, until this program has an installer and an icon of its own.
    const ICON: &[u8] = include_bytes!("../../../desktop/branding/tauri/icons/icon.ico");
    /// From the icon, and from this program about its labels.
    const TOUCHED: u32 = WM_APP + 1;
    const RELABEL: u32 = WM_APP + 2;
    /// The icon was chosen with the keyboard. The bindings do not have it.
    const NIN_KEYSELECT: u32 = NIN_SELECT + 1;

    #[derive(Clone)]
    struct Shared {
        labels: Arc<Mutex<Labels>>,
        shown: Arc<AtomicBool>,
    }

    impl Shared {
        fn labels(&self) -> Labels {
            let labels = self.labels.lock();
            labels.unwrap_or_else(PoisonError::into_inner).clone()
        }
    }

    pub struct Icon {
        window: hidden::Hidden,
        shared: Shared,
    }

    impl Icon {
        pub fn start(labels: Labels, chosen: impl Fn(Choice) + Send + 'static) -> Result<Self> {
            let shared = Shared {
                labels: Arc::new(Mutex::new(labels)),
                shown: Arc::default(),
            };
            let icon = load()?.0 as isize;
            // The taskbar says this to every window when it starts, and again after a crash.
            // SAFETY: the text is a constant.
            let taskbar = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
            let window = hidden::open(identity::TRAY, {
                let shared = shared.clone();
                move |window| {
                    let beside = Beside {
                        shared,
                        icon: HICON(icon as *mut _),
                        open: Cell::new(false),
                        chosen: Box::new(chosen),
                    };
                    beside.add(window);
                    Box::new(move |window, message, w, l| {
                        beside.answer(window, message, w, l, taskbar)
                    })
                }
            })?;
            Ok(Self { window, shared })
        }

        pub fn relabel(&self, labels: Labels) {
            let now = self.shared.labels.lock();
            *now.unwrap_or_else(PoisonError::into_inner) = labels;
            self.window.post(RELABEL);
        }

        pub fn is_shown(&self) -> bool {
            self.shared.shown.load(Ordering::Acquire)
        }
    }

    impl Drop for Icon {
        fn drop(&mut self) {
            // Here and not on the window's thread, which the end of the program may not wait
            // for. Without this the icon stays until the pointer finds it.
            // SAFETY: the data outlives the call.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data(HWND(self.window.raw() as *mut _)));
            }
            self.window.close();
        }
    }

    fn load() -> Result<HICON> {
        // SAFETY: the bytes are a constant, and Windows copies what it needs of them.
        unsafe {
            let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
            let picture = picture(ICON, size.max(1) as u32).context("the icon has no picture")?;
            // The version of the format, which has not changed since Windows 3.
            let version = 0x0003_0000;
            Ok(CreateIconFromResourceEx(
                picture,
                true,
                version,
                size,
                size,
                LR_DEFAULTCOLOR,
            )?)
        }
    }

    fn data(window: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            ..Default::default()
        }
    }

    /// What the window's thread has.
    struct Beside {
        shared: Shared,
        icon: HICON,
        /// The menu is open, and lets messages in.
        open: Cell<bool>,
        chosen: Box<dyn Fn(Choice)>,
    }

    impl Beside {
        fn described(&self, window: HWND) -> NOTIFYICONDATAW {
            let mut data = data(window);
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            data.uCallbackMessage = TOUCHED;
            data.hIcon = self.icon;
            let name = self.shared.labels().name;
            // The last place stays empty, to end the text.
            for (to, from) in data.szTip[..127].iter_mut().zip(name.encode_utf16()) {
                *to = from;
            }
            data
        }

        fn add(&self, window: HWND) {
            let mut data = self.described(window);
            // SAFETY: the data outlives the calls.
            let added = unsafe {
                let added = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
                data.Anonymous = NOTIFYICONDATAW_0 {
                    uVersion: NOTIFYICON_VERSION_4,
                };
                added && Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool()
            };
            self.shared.shown.store(added, Ordering::Release);
        }

        fn answer(
            &self,
            window: HWND,
            message: u32,
            w: WPARAM,
            l: LPARAM,
            taskbar: u32,
        ) -> Option<LRESULT> {
            match message {
                TOUCHED => match l.0 as u32 & 0xffff {
                    NIN_SELECT | NIN_KEYSELECT => (self.chosen)(Choice::Show),
                    WM_CONTEXTMENU => {
                        // Two signed halves: a monitor may be left of the first one.
                        let (x, y) = (w.0 as u16 as i16, (w.0 >> 16) as u16 as i16);
                        self.open_menu(window, x.into(), y.into());
                    }
                    _ => {}
                },
                RELABEL => {
                    // SAFETY: the data outlives the call.
                    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.described(window)) };
                }
                _ if message == taskbar && taskbar != 0 => self.add(window),
                _ => return None,
            }
            Some(LRESULT(0))
        }

        fn open_menu(&self, window: HWND, x: i32, y: i32) {
            if self.open.replace(true) {
                return;
            }
            if let Err(error) = self.ask(window, x, y) {
                log::warn!("the menu beside the clock did not open: {error}");
            }
            self.open.set(false);
        }

        fn ask(&self, window: HWND, x: i32, y: i32) -> windows::core::Result<()> {
            let labels = self.shared.labels();
            let rows = [
                (Choice::Show, labels.show),
                (Choice::Home, labels.home),
                (Choice::Update, labels.update),
                (Choice::Quit, labels.quit),
            ];
            // SAFETY: the menu is this function's own, and the texts outlive their calls.
            let chosen = unsafe {
                let menu = CreatePopupMenu()?;
                for (number, (choice, label)) in (1..).zip(&rows) {
                    if *choice == Choice::Quit {
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                    }
                    let _ = AppendMenuW(menu, MF_STRING, number, &HSTRING::from(label));
                }
                let _ = SetMenuDefaultItem(menu, 1, 0);
                // Without this the menu would stay open when the member looks elsewhere, and
                // without the empty message after it, the next one would not open.
                let _ = SetForegroundWindow(window);
                let side = if GetSystemMetrics(SM_MENUDROPALIGNMENT) == 0 {
                    TPM_LEFTALIGN
                } else {
                    TPM_RIGHTALIGN
                };
                let how = side | TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
                let chosen = TrackPopupMenuEx(menu, how.0, x, y, window, None);
                let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
                let _ = DestroyMenu(menu);
                chosen.0 as usize
            };
            match chosen.checked_sub(1).and_then(|index| rows.get(index)) {
                Some((choice, _)) => (self.chosen)(*choice),
                // Back to where the keyboard was.
                // SAFETY: the data outlives the call.
                None => unsafe {
                    let _ = Shell_NotifyIconW(NIM_SETFOCUS, &data(window));
                },
            }
            Ok(())
        }
    }

    impl Drop for Beside {
        fn drop(&mut self) {
            // SAFETY: nothing uses the icon any more.
            let _ = unsafe { DestroyIcon(self.icon) };
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn windows_reads_the_picture() {
            super::load().unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_comes_closest_to_the_size() {
        let ico = include_bytes!("../../../desktop/branding/tauri/icons/icon.ico");
        // Each is a PNG, which has its width at this place.
        let width = |size| {
            let picture = picture(ico, size).unwrap();
            assert_eq!(&picture[1..4], b"PNG");
            u32::from_be_bytes(picture[16..20].try_into().unwrap())
        };
        assert_eq!([16, 20, 24, 300].map(width), [16, 24, 24, 256]);
        assert_eq!(picture(&ico[..40], 16), None);
        assert_eq!(picture(b"", 16), None);
    }
}
