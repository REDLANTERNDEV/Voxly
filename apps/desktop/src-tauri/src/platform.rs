use crate::installations::Installation;
use std::path::Path;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[cfg(windows)]
use webview2_com::{
    take_pwstr,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
        COREWEBVIEW2_PERMISSION_STATE, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
    },
    PermissionRequestedEventHandler, SetPermissionStateCompletedHandler,
};

#[cfg(any(windows, test))]
#[derive(Clone, Copy)]
enum Requested {
    MicrophoneOrCamera,
    Notification,
}

/// Choosing an Installation is the consent to its calls (ADR-0045). A
/// reconnect or a changed device asks without a click, so none is needed.
#[cfg(any(windows, test))]
fn grants(requested: Requested, origin: &str, requester: &str, user_initiated: bool) -> bool {
    url::Url::parse(requester).is_ok_and(|url| crate::installations::same_origin(origin, &url))
        && match requested {
            Requested::MicrophoneOrCamera => true,
            Requested::Notification => user_initiated,
        }
}

pub fn installation_label(generation: u64) -> String {
    format!("installation-{generation}")
}

// Each Windows installation owns an entire WebView2 profile, including cookies,
// local storage, IndexedDB, and permissions. The shell uses the default profile.
pub fn open_installation(
    app: &AppHandle,
    saved: &Installation,
    data: &Path,
    microphone_mode: crate::installations::MicrophoneMode,
    generation: u64,
    desktop_launch: Option<&str>,
) -> Result<WebviewWindow, &'static str> {
    if !cfg!(target_os = "windows") {
        return Err("unsupported_platform");
    }
    let mut url: url::Url = saved.origin.parse().map_err(|_| "invalid_address")?;
    if let Some(id) = desktop_launch {
        if !crate::deep_links::launch_id(id) {
            return Err("invalid_address");
        }
        url.set_path("/link-device");
        url.query_pairs_mut().append_pair("desktopLaunch", id);
    }
    let origin = saved.origin.clone();
    let mut bootstrap = format!(
        "{}({}, {});\n{}({});\n{}({});\n{}({});\n{}({});\n{}({});\n{}({});\n{}({});",
        include_str!("voice-bridge.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?,
        serde_json::to_string(&microphone_mode).map_err(|_| "invalid_address")?,
        include_str!("call-state.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?,
        include_str!("navigation.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?,
        include_str!("activation.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?,
        include_str!("appearance.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?,
        include_str!("native-notifications.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?,
        include_str!("notifications.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?,
        include_str!("update-bridge.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?
    );
    bootstrap.push_str(&format!(
        "\n{}({});",
        include_str!("diagnostics-bridge.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?
    ));
    bootstrap.push_str(&format!(
        "\n{}({});",
        include_str!("settings-bridge.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?
    ));
    bootstrap.push_str(&format!(
        "\n{}({});",
        include_str!("media-permissions.js"),
        serde_json::to_string(&saved.origin).map_err(|_| "invalid_address")?
    ));
    let opener_app = app.clone();
    let label = installation_label(generation);
    // Grants never accumulate on a label reused by another installation.
    app.add_capability(
        tauri::ipc::CapabilityBuilder::new(format!("call-state-{generation}"))
            .local(false)
            .remote(format!("{}/*", saved.origin))
            .webview(&label)
            .permission("allow-report-call-state")
            .permission("allow-activate-installation")
            .permission("allow-minimize-installation")
            .permission("allow-reset-notification-permission")
            .permission("allow-reset-microphone-permission")
            .permission("allow-reset-camera-permission")
            .permission("allow-set-installation-theme")
            .permission("allow-show-desktop-notification")
            .permission("allow-close-desktop-notification")
            .permission("allow-read-desktop-update")
            .permission("allow-desktop-settings")
            .permission("allow-save-voice-diagnostics")
            .permission("allow-review-desktop-update"),
    )
    .map_err(|_| "window_failed")?;
    let navigation_app = app.clone();
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(format!("Voxly | {}", saved.origin))
        .visible(false)
        .background_color(tauri::window::Color(15, 19, 25, 255))
        .inner_size(1280.0, 800.0)
        .min_inner_size(380.0, 520.0)
        .data_directory(data.join("profiles").join(&saved.id))
        .disable_drag_drop_handler()
        // Voice intent stays one-way; the separate state bridge can only report.
        .initialization_script(&bootstrap)
        .on_navigation(move |url| {
            if let Some(alerts) =
                navigation_app.try_state::<crate::native_notifications::Notifications>()
            {
                alerts.clear(&installation_label(generation));
            }
            if let Some(shell) = navigation_app.try_state::<crate::shell::Shell>() {
                shell.reports.invalidate();
            }
            crate::installations::same_origin(&origin, url)
        })
        .on_new_window(move |url, _| {
            if crate::installations::browser_url(&url) {
                use tauri_plugin_opener::OpenerExt;
                let _ = opener_app.opener().open_url(url.as_str(), None::<&str>);
            }
            tauri::webview::NewWindowResponse::Deny
        })
        // Downloads are outside the feasibility client's authority.
        .on_download(|_, _| false)
        .build()
        .map_err(|_| "window_failed")?;
    #[cfg(windows)]
    {
        let permission_origin = saved.origin.clone();
        let notification_window = window.clone();
        window
            .with_webview(move |webview| unsafe {
                let Ok(core) = webview.controller().CoreWebView2() else {
                    return;
                };
                crate::native_notifications::suppress_focused_webview_notifications(
                    &notification_window,
                    &core,
                );
                // A block saved by the browser prompt of an earlier version would
                // otherwise answer before the handler below is asked.
                for kind in [
                    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
                    COREWEBVIEW2_PERMISSION_KIND_CAMERA,
                ] {
                    let outcome = save_permission(
                        &core,
                        kind,
                        &permission_origin,
                        COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                        |result| {
                            if result.is_err() {
                                eprintln!("Could not save a capture permission");
                            }
                        },
                    );
                    if outcome.is_err() {
                        eprintln!("Could not reach the saved capture permissions");
                    }
                }
                let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut kind = Default::default();
                    args.PermissionKind(&mut kind)?;
                    let requested = match kind {
                        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE
                        | COREWEBVIEW2_PERMISSION_KIND_CAMERA => Requested::MicrophoneOrCamera,
                        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => Requested::Notification,
                        _ => return Ok(()),
                    };
                    let mut uri = windows::core::PWSTR::null();
                    args.Uri(&mut uri)?;
                    let requester = take_pwstr(uri);
                    let mut initiated = windows::core::BOOL(0);
                    args.IsUserInitiated(&mut initiated)?;
                    if grants(
                        requested,
                        &permission_origin,
                        &requester,
                        initiated.as_bool(),
                    ) {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)?;
                    }
                    Ok(())
                }));
                let mut token = 0_i64;
                let _ = core.add_PermissionRequested(&handler, &mut token);
            })
            .map_err(|_| "window_failed")?;
    }
    crate::browser_surface::apply(&window);
    // Still hidden: maximizing waits for the reveal once the page is ready.
    crate::window_placement::apply(&window, &saved.id);
    crate::window_placement::track(&window, saved.id.clone());
    let close_window = window.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            close_window
                .app_handle()
                .state::<crate::native_notifications::Notifications>()
                .clear(close_window.label());
        }
        // Focus and size change when the window is minimized, restored or shown.
        if matches!(
            event,
            tauri::WindowEvent::Focused(_) | tauri::WindowEvent::Resized(_)
        ) {
            crate::shell::visibility_changed(&close_window);
        }
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            crate::shell::close_requested(&close_window);
        }
    });
    Ok(window)
}

/// Replaces the saved answer for one origin in this webview's own profile.
#[cfg(windows)]
unsafe fn save_permission(
    core: &ICoreWebView2,
    kind: COREWEBVIEW2_PERMISSION_KIND,
    origin: &str,
    state: COREWEBVIEW2_PERMISSION_STATE,
    done: impl FnOnce(windows::core::Result<()>) + 'static,
) -> Result<(), &'static str> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Profile4, ICoreWebView2_13};
    use windows::core::{Interface, HSTRING};

    let view: ICoreWebView2_13 = core.cast().map_err(|_| "unsupported_platform")?;
    let profile: ICoreWebView2Profile4 = view
        .Profile()
        .and_then(|profile| profile.cast())
        .map_err(|_| "unsupported_platform")?;
    let completion = SetPermissionStateCompletedHandler::create(Box::new(move |result| {
        done(result);
        Ok(())
    }));
    profile
        .SetPermissionState(kind, &HSTRING::from(origin), state, &completion)
        .map_err(|_| "permission_failed")
}

pub enum PermissionToReset {
    Notification,
    Microphone,
    Camera,
}

pub async fn reset_permission(
    window: &WebviewWindow,
    origin: String,
    permission: PermissionToReset,
) -> Result<(), &'static str> {
    #[cfg(windows)]
    {
        use windows::core::PWSTR;

        let (send, receive) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |webview| {
                // Dropping the sender on any preflight/API error fails the request.
                let _ = (|| -> Result<(), &'static str> {
                    let core = unsafe { webview.controller().CoreWebView2() }
                        .map_err(|_| "permission_failed")?;
                    let mut source = PWSTR::null();
                    unsafe { core.Source(&mut source) }.map_err(|_| "permission_failed")?;
                    let source = take_pwstr(source);
                    if !url::Url::parse(&source)
                        .is_ok_and(|url| crate::installations::same_origin(&origin, &url))
                    {
                        return Err("forbidden");
                    }
                    let kind = match permission {
                        PermissionToReset::Notification => {
                            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS
                        }
                        PermissionToReset::Microphone => COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
                        PermissionToReset::Camera => COREWEBVIEW2_PERMISSION_KIND_CAMERA,
                    };
                    unsafe {
                        save_permission(
                            &core,
                            kind,
                            &origin,
                            COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
                            move |result| {
                                let _ = send.send(result.map_err(|_| "permission_failed"));
                            },
                        )
                    }
                })();
            })
            .map_err(|_| "permission_failed")?;
        tokio::time::timeout(std::time::Duration::from_secs(3), receive)
            .await
            .map_err(|_| "permission_failed")?
            .map_err(|_| "permission_failed")?
    }
    #[cfg(not(windows))]
    {
        let _ = (window, origin, permission);
        Err("unsupported_platform")
    }
}

// Set the process identity before creating windows so Home and Installations
// use the same taskbar group as the installed Voxly shortcut.
pub(crate) fn configure_taskbar_identity(app: &AppHandle) {
    #[cfg(windows)]
    {
        let identity: Vec<u16> = app
            .config()
            .identifier
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let result = unsafe {
            windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(
                identity.as_ptr(),
            )
        };
        if result < 0 {
            eprintln!("Could not set Voxly taskbar identity: HRESULT {result:#x}");
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

// tauri-plugin-single-instance keeps a zero-size layered window so a second
// launch can find this process and hand it its arguments. The plugin marks that
// window visible, and the screen-share picker lists every visible titled window,
// so it appeared there as a black "<identifier>-siw" tile. Hiding it changes
// nothing for the handover: FindWindowW still finds hidden windows and
// WM_COPYDATA is delivered regardless of visibility.
pub(crate) fn hide_single_instance_window(app: &AppHandle) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetWindowThreadProcessId, ShowWindow, SW_HIDE,
        };
        let wide = |suffix: &str| -> Vec<u16> {
            format!("{}-{suffix}", app.config().identifier)
                .encode_utf16()
                .chain(Some(0))
                .collect()
        };
        let (class, title) = (wide("sic"), wide("siw"));
        unsafe {
            let hwnd = FindWindowW(class.as_ptr(), title.as_ptr());
            if hwnd.is_null() {
                return;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, &mut owner);
            // Only ever touch this process's own window.
            if owner == GetCurrentProcessId() {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "https://chat.example";

    #[test]
    fn capture_is_granted_to_the_chosen_origin_alone_without_a_click() {
        for clicked in [true, false] {
            let capture = |url| grants(Requested::MicrophoneOrCamera, ORIGIN, url, clicked);
            assert!(capture("https://chat.example/"));
            for other in [
                "http://chat.example/",
                "https://chat.example:8443/",
                "https://sub.chat.example/",
                "https://example/",
                "https://user@chat.example/",
                "null",
                "",
            ] {
                assert!(!capture(other), "{other}");
            }
        }
    }

    #[test]
    fn notifications_still_need_a_click_from_the_chosen_origin() {
        let alert = |url, clicked| grants(Requested::Notification, ORIGIN, url, clicked);
        assert!(alert("https://chat.example/", true));
        assert!(!alert("https://chat.example/", false));
        assert!(!alert("https://evil.example/", true));
    }
}
