//! What WebView2 is told while the Installation window is out of sight: to stop
//! drawing, and outside a call to use its low memory target (ADR-0044).
use tauri::WebviewWindow;

/// A call can start or end while the window is hidden.
pub const RECHECK: std::time::Duration = std::time::Duration::from_secs(15);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Target {
    #[default]
    Normal,
    Low,
}

/// `in_call` is `None` when the page gave no answer, which counts as a call.
pub fn target(hidden: bool, in_call: Option<bool>) -> Target {
    if hidden && in_call == Some(false) {
        Target::Low
    } else {
        Target::Normal
    }
}

pub fn hidden(window: &WebviewWindow) -> bool {
    !window.is_visible().unwrap_or(true) || window.is_minimized().unwrap_or(false)
}

/// Best effort: a WebView2 runtime without this API keeps its normal target.
pub fn apply(window: &WebviewWindow, target: Target) {
    #[cfg(windows)]
    let _ = window.with_webview(move |webview| {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows::core::Interface;
        let level = match target {
            Target::Normal => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
            Target::Low => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        };
        unsafe {
            if let Ok(view) = webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_19>())
            {
                let _ = view.SetMemoryUsageTargetLevel(level);
            }
        }
    });
    #[cfg(not(windows))]
    let _ = (window, target);
}

/// A loading page is hidden too, and must be able to draw its way to ready.
#[cfg_attr(not(windows), allow(dead_code))]
fn draws(ready: bool, hidden: bool) -> bool {
    !(ready && hidden)
}

/// Turns drawing on ahead of showing the window.
pub fn resume_drawing(window: &WebviewWindow) {
    #[cfg(windows)]
    let _ = window.with_webview(|webview| {
        let _ = unsafe { webview.controller().SetIsVisible(true) };
    });
    #[cfg(not(windows))]
    let _ = window;
}

/// WebView2 isn't told when its window is hidden or minimized, and draws on
/// until the host says so. The window is read on the main thread, where this
/// takes effect, so a late call can't blank a window that has come back.
pub fn sync_drawing(window: &WebviewWindow, ready: bool) {
    #[cfg(windows)]
    {
        let Ok(hwnd) = window.hwnd().map(|hwnd| hwnd.0 as usize) else {
            return;
        };
        let _ = window.with_webview(move |webview| {
            use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
            use windows::Win32::{
                Foundation::HWND,
                UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic, IsWindowVisible},
            };
            let controller = webview.controller();
            unsafe {
                let hwnd = HWND(hwnd as *mut _);
                let hidden = !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool();
                let draw = draws(ready, hidden);
                let mut drawing = windows::core::BOOL(0);
                if controller.IsVisible(&mut drawing).is_ok() && drawing.as_bool() == draw {
                    return;
                }
                // A webview that isn't drawing refuses focus, so a window that
                // came back in front may have already failed to pass it on.
                if controller.SetIsVisible(draw).is_ok() && draw && GetForegroundWindow() == hwnd {
                    let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (window, ready);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_ready_window_out_of_sight_stops_drawing() {
        assert!(!draws(true, true));
        assert!(draws(true, false));
        assert!(draws(false, true));
        assert!(draws(false, false));
    }

    #[test]
    fn only_a_hidden_window_known_to_be_outside_a_call_uses_less() {
        assert_eq!(target(true, Some(false)), Target::Low);
        for (hidden, in_call) in [
            (true, Some(true)),
            (true, None),
            (false, Some(false)),
            (false, Some(true)),
            (false, None),
        ] {
            assert_eq!(target(hidden, in_call), Target::Normal);
        }
    }
}
