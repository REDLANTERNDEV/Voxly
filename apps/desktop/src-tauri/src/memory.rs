//! Asks WebView2 for its low memory target while the Installation window is out
//! of sight and no call is running (ADR-0044).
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

#[cfg(test)]
mod tests {
    use super::*;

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
