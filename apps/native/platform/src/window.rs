//! Hiding a window and bringing it back, which the interface library cannot do on Windows.

use raw_window_handle::HasWindowHandle;

/// Names a window from outside it. Windows calls into the window during these, so none may
/// be used while the window is busy with something.
#[derive(Clone, Copy, Debug)]
pub struct Handle {
    #[cfg(windows)]
    window: isize,
}

impl Handle {
    /// Only on Windows.
    pub fn of(window: &impl HasWindowHandle) -> Option<Self> {
        #[cfg(windows)]
        {
            use raw_window_handle::RawWindowHandle;
            match window.window_handle().ok()?.as_raw() {
                RawWindowHandle::Win32(handle) => Some(Self {
                    window: handle.hwnd.get(),
                }),
                _ => None,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = window;
            None
        }
    }

    /// Away from the screen and the taskbar.
    pub fn hide(self) {
        #[cfg(windows)]
        self.set_shown(false);
    }

    /// Where it was, or where the member can reach it if a monitor has gone since.
    pub fn show(self) {
        #[cfg(windows)]
        {
            self.set_shown(true);
            self.restore();
            self.bring_into_reach();
        }
    }

    /// After the monitors changed. A hidden or minimized one waits until it is shown again.
    pub fn bring_into_reach(self) {
        #[cfg(windows)]
        if let Err(error) = self.move_into_reach() {
            log::warn!("the window could not be moved: {error}");
        }
    }
}

#[cfg(windows)]
impl Handle {
    fn window(self) -> windows::Win32::Foundation::HWND {
        windows::Win32::Foundation::HWND(self.window as *mut _)
    }

    fn set_shown(self, shown: bool) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOW, ShowWindow};
        // SAFETY: nothing is borrowed. A window that is gone fails the call.
        unsafe {
            let _ = ShowWindow(self.window(), if shown { SW_SHOW } else { SW_HIDE });
        }
    }

    /// Back from the taskbar. A window that was maximized is again.
    fn restore(self) {
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, ShowWindow};
        // SAFETY: nothing is borrowed. A window that is gone fails the calls.
        unsafe {
            if IsIconic(self.window()).as_bool() {
                let _ = ShowWindow(self.window(), SW_RESTORE);
            }
        }
    }

    fn move_into_reach(self) -> windows::core::Result<()> {
        use windows::Win32::{
            Foundation::RECT,
            Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
            UI::{
                HiDpi::GetDpiForWindow,
                WindowsAndMessaging::{
                    GetWindowRect, IsIconic, IsWindowVisible, IsZoomed, SW_MAXIMIZE, SW_RESTORE,
                    SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow,
                },
            },
        };

        let window = self.window();
        // SAFETY: the rectangle outlives the call that fills it.
        unsafe {
            // Windows finds a screen for a minimized one when it gets its size back.
            if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                return Ok(());
            }
            let place = || {
                let scale = GetDpiForWindow(window).max(96) as f32 / 96.;
                let mut rect = RECT::default();
                GetWindowRect(window, &mut rect).map(|()| (area(rect, scale), scale))
            };
            let (now, scale) = place()?;
            let screens: Vec<_> = monitors()
                .into_iter()
                .filter_map(|it| work_area(it, scale))
                .collect();
            if now.is_in_reach(&screens) {
                return Ok(());
            }
            let nearest = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            // One that fills its screen has to be let go of before it can be moved.
            let maximized = IsZoomed(window).as_bool();
            if maximized {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            // Twice, because a screen with another scale changes its size as it gets there.
            for _ in 0..2 {
                let (now, scale) = place()?;
                let Some(screen) = work_area(nearest, scale) else {
                    break;
                };
                let there = now.within(&screen);
                let whole = |length: f32| (length * scale).round() as i32;
                SetWindowPos(
                    window,
                    None,
                    whole(there.x),
                    whole(there.y),
                    whole(there.width),
                    whole(there.height),
                    SWP_NOACTIVATE | SWP_NOZORDER,
                )?;
            }
            if maximized {
                let _ = ShowWindow(window, SW_MAXIMIZE);
            }
            Ok(())
        }
    }
}

/// In the pixels of the window's own scale, as `Area` counts what has to be seen.
#[cfg(windows)]
fn area(rect: windows::Win32::Foundation::RECT, scale: f32) -> crate::placement::Area {
    crate::placement::Area {
        x: rect.left as f32 / scale,
        y: rect.top as f32 / scale,
        width: (rect.right - rect.left) as f32 / scale,
        height: (rect.bottom - rect.top) as f32 / scale,
    }
}

/// Without the taskbar.
#[cfg(windows)]
fn work_area(
    monitor: windows::Win32::Graphics::Gdi::HMONITOR,
    scale: f32,
) -> Option<crate::placement::Area> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the size is the one of what is filled.
    let known = unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool();
    known.then(|| area(info.rcWork, scale))
}

#[cfg(windows)]
fn monitors() -> Vec<windows::Win32::Graphics::Gdi::HMONITOR> {
    use windows::{
        Win32::{
            Foundation::{LPARAM, RECT},
            Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
        },
        core::BOOL,
    };

    unsafe extern "system" fn note(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        // SAFETY: this is the list below, which nothing else uses meanwhile.
        let found = unsafe { &mut *(found.0 as *mut Vec<HMONITOR>) };
        found.push(monitor);
        true.into()
    }
    let mut found = Vec::<HMONITOR>::new();
    // SAFETY: the list outlives the call, which ends before it is read.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(note), LPARAM(&raw mut found as isize));
    }
    found
}
