//! A window nobody sees, on a thread of its own, for what Windows only tells windows.

use std::sync::mpsc;

use anyhow::{Context as _, Result};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
            GetMessageW, GetWindowLongPtrW, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
            SetWindowLongPtrW, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY,
            WNDCLASSEXW, WS_OVERLAPPED,
        },
    },
    core::HSTRING,
};

/// Answers a message, or leaves it to Windows. A menu lets more messages in while one is
/// answered, so this may be called again meanwhile.
pub type Answers = Box<dyn Fn(HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>>;

/// To talk to the window from other threads.
#[derive(Clone, Copy)]
pub struct Hidden(isize);

impl Hidden {
    /// Whether the window has the message now. It answers later.
    pub fn post(self, message: u32) -> bool {
        // SAFETY: nothing is borrowed. A window that is gone fails the call.
        unsafe { PostMessageW(Some(HWND(self.0 as *mut _)), message, WPARAM(0), LPARAM(0)) }.is_ok()
    }

    pub fn raw(self) -> isize {
        self.0
    }

    pub fn close(self) {
        self.post(END);
    }
}

/// From this program. Others can ask every window to close, and this one has to stay.
const END: u32 = WM_APP;

/// `answers` is made on the window's thread, where it stays. The window has the name of its
/// `class`, and there is one of each in a program.
pub fn open(class: &str, answers: impl FnOnce(HWND) -> Answers + Send + 'static) -> Result<Hidden> {
    let (tell, opened) = mpsc::channel();
    let class = HSTRING::from(class);
    std::thread::Builder::new()
        .name("hidden-window".into())
        .spawn(move || {
            // SAFETY: the class and `answers` stay where they are until the window, which only
            // this thread uses, is gone.
            unsafe {
                let window = match create(&class) {
                    Ok(window) => window,
                    Err(error) => {
                        let _ = tell.send(Err(error));
                        return;
                    }
                };
                let answers: *mut Answers = Box::into_raw(Box::new(answers(window)));
                SetWindowLongPtrW(window, GWLP_USERDATA, answers as isize);
                let _ = tell.send(Ok(Hidden(window.0 as isize)));
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                drop(Box::from_raw(answers));
            }
        })?;
    opened.recv().context("the hidden window did not open")?
}

unsafe fn create(class: &HSTRING) -> Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(answer),
            hInstance: module.into(),
            lpszClassName: windows::core::PCWSTR(class.as_ptr()),
            ..Default::default()
        });
        // Not one for messages alone: others could not find it, and it would not hear what
        // Windows tells every window.
        Ok(CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            class,
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )?)
    }
}

extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: this is the window's own thread. The pointer is set right after the window
    // opens, and what it points to outlives the window's last message.
    unsafe {
        if message == WM_CLOSE {
            return LRESULT(0);
        }
        if message == END {
            let _ = DestroyWindow(window);
            return LRESULT(0);
        }
        if message == WM_DESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            PostQuitMessage(0);
            return LRESULT(0);
        }
        let answers = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Answers;
        let answered = answers
            .as_ref()
            .and_then(|answers| answers(window, message, w, l));
        answered.unwrap_or_else(|| DefWindowProcW(window, message, w, l))
    }
}
