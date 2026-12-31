//! Windows' own way to see keys and buttons on their way to the program in front.
//!
//! Every key of the computer waits for this thread, so it does next to nothing: `Reader`
//! compares a few numbers. It never keeps a key from the program in front.

use std::{
    cell::RefCell,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use anyhow::Result;
use windows::Win32::{
    Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM},
    System::{
        LibraryLoader::GetModuleHandleW,
        Threading::{
            GetCurrentProcessId, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
        },
    },
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, MAPVK_VSC_TO_VK_EX, MapVirtualKeyW},
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW,
            GetWindowThreadProcessId, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, KillTimer, LLKHF_EXTENDED,
            LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, SetTimer, SetWindowsHookExW,
            UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_MBUTTONDOWN,
            WM_MBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_XBUTTONDOWN, WM_XBUTTONUP,
        },
    },
};

use super::{
    Heard, Input, LOOK_EVERY, Reader, Sees, Tell, Wanted,
    binding::{Code, MIDDLE_BUTTON, fixed_name, observed, side_button},
};

/// Windows drops a hook that was once too slow, and tells nobody.
const RENEW_EVERY: Duration = Duration::from_secs(30);

thread_local! {
    static READER: RefCell<Option<Reader>> = const { RefCell::new(None) };
}

/// With the reader of this thread. A hook that is called while another one is at work, which
/// Windows does not do, hears nothing.
fn with_reader(act: impl FnOnce(&mut Reader)) {
    READER.with(|reader| {
        if let Ok(mut reader) = reader.try_borrow_mut()
            && let Some(reader) = reader.as_mut()
        {
            act(reader);
        }
    });
}

struct Computer;

impl Sees for Computer {
    fn is_down(&self, name: u16) -> bool {
        // SAFETY: it only asks. The lowest bit says whether the key was pressed since the last
        // time anybody asked, and is not looked at.
        let state = unsafe { GetAsyncKeyState(name.into()) };
        state < 0
    }

    fn is_in_front(&self) -> bool {
        let mut process = 0;
        // SAFETY: there may be no window in front, and then there is no process.
        unsafe {
            GetWindowThreadProcessId(GetForegroundWindow(), Some(&raw mut process));
            process == GetCurrentProcessId()
        }
    }

    fn name_of(&self, code: Code) -> Option<u16> {
        fixed_name(code).or_else(|| {
            let scan = u32::from(code & 0xff) | if code & 0x100 == 0 { 0 } else { 0xe000 };
            // SAFETY: it looks into the keyboard's layout.
            let name = unsafe { MapVirtualKeyW(scan, MAPVK_VSC_TO_VK_EX) };
            u16::try_from(name).ok().filter(|name| *name != 0)
        })
    }
}

pub(super) fn start(wanted: Wanted, ended: Arc<AtomicBool>, tell: Tell) {
    let thread = std::thread::Builder::new().name("shortcuts".into());
    let failed = tell.clone();
    if let Err(error) = thread.spawn(move || run(wanted, ended, tell)) {
        log::warn!("no thread for the shortcuts: {error}");
        failed(Heard::Failed);
    }
}

fn run(wanted: Wanted, ended: Arc<AtomicBool>, tell: Tell) {
    let has_mouse = wanted.has_mouse();
    let hooks = match Hooks::set(has_mouse) {
        Ok(hooks) => hooks,
        Err(error) => {
            log::warn!("Windows gives no hook for the shortcuts: {error:#}");
            return tell(Heard::Failed);
        }
    };
    // SAFETY: only this thread's own priority. With a game in front every key would wait.
    if let Err(error) =
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) }
    {
        log::info!("the shortcuts have to wait their turn: {error}");
    }
    READER.with(|reader| *reader.borrow_mut() = Some(Reader::new(wanted, ended, &Computer, tell)));
    listen(hooks, has_mouse);
    let reader = READER.with(|reader| reader.borrow_mut().take());
    if let Some(reader) = reader.filter(|reader| !reader.is_over()) {
        (reader.tell)(Heard::Failed);
    }
}

/// Until nobody wants it any more, or Windows gives no more messages.
fn listen(mut hooks: Hooks, has_mouse: bool) {
    // SAFETY: without a window the timer belongs to this thread, and so do its messages.
    let timer = unsafe { SetTimer(None, 0, LOOK_EVERY.as_millis() as u32, None) };
    if timer == 0 {
        log::warn!("the shortcuts have no clock");
        return;
    }
    let mut renewed = std::time::Instant::now();
    let mut message = MSG::default();
    // Windows calls the hooks from inside this.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        if message.message != WM_TIMER {
            unsafe { DispatchMessageW(&raw const message) };
            continue;
        }
        let mut is_over = false;
        with_reader(|reader| {
            reader.look(&Computer);
            is_over = reader.is_over();
        });
        if is_over {
            break;
        }
        if renewed.elapsed() >= RENEW_EVERY {
            renewed = std::time::Instant::now();
            // The old ones go only after this, and no message is read in between, so nothing
            // is heard twice.
            match Hooks::set(has_mouse) {
                Ok(new) => hooks = new,
                Err(error) => log::warn!("the hooks for the shortcuts stay old: {error:#}"),
            }
        }
    }
    drop(hooks);
    let _ = unsafe { KillTimer(None, timer) };
}

struct Hook(HHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: it is this thread's own. One that Windows dropped before fails the call.
        let _ = unsafe { UnhookWindowsHookEx(self.0) };
    }
}

struct Hooks {
    _keyboard: Hook,
    /// Every move of the mouse would wait for it, so it is there only for a button.
    _mouse: Option<Hook>,
}

impl Hooks {
    fn set(has_mouse: bool) -> Result<Self> {
        // SAFETY: both functions are there for as long as the program runs, and are called on
        // this thread, which reads messages.
        unsafe {
            let module: HINSTANCE = GetModuleHandleW(None)?.into();
            let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), Some(module), 0)?;
            let _keyboard = Hook(keyboard);
            let _mouse = if has_mouse {
                let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), Some(module), 0)?;
                Some(Hook(mouse))
            } else {
                None
            };
            Ok(Self { _keyboard, _mouse })
        }
    }
}

unsafe extern "system" fn keyboard(code: i32, message: WPARAM, about: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let is_down = match message.0 as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
            WM_KEYUP | WM_SYSKEYUP => Some(false),
            _ => None,
        };
        // SAFETY: with this code Windows gives exactly this.
        let key = unsafe { &*(about.0 as *const KBDLLHOOKSTRUCT) };
        let is_extended = key.flags.contains(LLKHF_EXTENDED);
        if let Some(is_down) = is_down
            && let Some(code) = observed(key.scanCode, is_extended, key.vkCode)
        {
            let input = Input {
                code,
                name: key.vkCode as u16,
                is_down,
                is_injected: key.flags.contains(LLKHF_INJECTED),
            };
            with_reader(|reader| reader.hear(&input, &Computer));
        }
    }
    // SAFETY: as it came, for the next hook and then for the program in front.
    unsafe { CallNextHookEx(None, code, message, about) }
}

unsafe extern "system" fn mouse(code: i32, message: WPARAM, about: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: with this code Windows gives exactly this.
        let mouse = unsafe { &*(about.0 as *const MSLLHOOKSTRUCT) };
        let button = match message.0 as u32 {
            WM_MBUTTONDOWN => Some((MIDDLE_BUTTON, true)),
            WM_MBUTTONUP => Some((MIDDLE_BUTTON, false)),
            WM_XBUTTONDOWN => side_button(mouse.mouseData).map(|side| (side, true)),
            WM_XBUTTONUP => side_button(mouse.mouseData).map(|side| (side, false)),
            _ => None,
        };
        with_reader(|reader| match button {
            Some((code, is_down)) => {
                let Some(name) = fixed_name(code) else { return };
                let is_injected = mouse.flags & LLMHF_INJECTED != 0;
                let input = Input {
                    code,
                    name,
                    is_down,
                    is_injected,
                };
                reader.hear(&input, &Computer);
            }
            None => reader.mouse_is_there(),
        });
    }
    // SAFETY: as it came, for the next hook and then for the program in front.
    unsafe { CallNextHookEx(None, code, message, about) }
}

#[cfg(test)]
mod tests {
    use std::sync::{atomic::Ordering, mpsc};

    use windows::Win32::UI::WindowsAndMessaging::{WM_MOUSEMOVE, WM_MOUSEWHEEL};

    use super::{super::binding::Binding, *};
    use crate::shortcuts::Action;

    /// Whatever a hook returns but zero keeps the key from the program in front.
    #[test]
    fn every_key_and_button_goes_on_to_the_program_in_front() {
        let talk = Binding::read("KeyV").unwrap();
        let side = Binding::read("Mouse4").unwrap();
        let wanted = [
            || Wanted::Recording,
            // A shortcut is no exception.
            || Wanted::Shortcuts(Vec::new()),
        ];
        let bound = Wanted::Shortcuts(vec![(Action::PushToTalk, talk), (Action::Mute, side)]);
        for wanted in wanted.map(|wanted| wanted()).into_iter().chain([bound]) {
            let reader = Reader::new(wanted, Arc::default(), &Computer, Arc::new(|_| ()));
            READER.with(|it| *it.borrow_mut() = Some(reader));
            for scan in 0..0x80 {
                let key = KBDLLHOOKSTRUCT {
                    scanCode: scan,
                    ..Default::default()
                };
                let about = LPARAM(&raw const key as isize);
                for message in [WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP] {
                    let passed = unsafe { keyboard(HC_ACTION as i32, WPARAM(message as _), about) };
                    assert_eq!(passed.0, 0);
                }
            }
            // The last two are a wheel, turned each way.
            for button in [0, 1, 2, 3, 0x78, 0xff88] {
                let about = MSLLHOOKSTRUCT {
                    mouseData: button << 16,
                    ..Default::default()
                };
                let about = LPARAM(&raw const about as isize);
                let messages = [
                    WM_MBUTTONDOWN,
                    WM_MBUTTONUP,
                    WM_XBUTTONDOWN,
                    WM_XBUTTONUP,
                    WM_MOUSEWHEEL,
                    WM_MOUSEMOVE,
                ];
                for message in messages {
                    let passed = unsafe { mouse(HC_ACTION as i32, WPARAM(message as _), about) };
                    assert_eq!(passed.0, 0);
                }
            }
        }
        READER.with(|it| *it.borrow_mut() = None);
    }

    #[test]
    fn windows_gives_a_hook_and_takes_it_back() {
        let (tell, told) = mpsc::channel();
        let ended = Arc::new(AtomicBool::new(false));
        let wanted = Wanted::Shortcuts(vec![(Action::Mute, Binding::read("F24").unwrap())]);
        let tell = Arc::new(move |heard| drop(tell.send(heard)));
        start(wanted, ended.clone(), tell);
        let patience = Duration::from_secs(10);
        assert!(matches!(
            told.recv_timeout(patience),
            Ok(Heard::Ready { is_muting: false })
        ));
        ended.store(true, Ordering::Release);
        let gone = told.recv_timeout(patience);
        assert!(matches!(gone, Err(mpsc::RecvTimeoutError::Disconnected)));
    }
}
