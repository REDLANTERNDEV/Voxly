//! Finite local preferences exposed to the current Installation, never generic IPC.
use super::trust::{report_caller_matches, trusted_shell};
use super::{for_remote, persist, snapshot, Shell, ShellSnapshot};
use crate::installations::{self, Installation};
use serde::Deserialize;
use std::sync::atomic::Ordering;
use tauri::{Emitter, Manager, WebviewWindow};

pub(super) async fn trusted_settings(
    window: &WebviewWindow,
    shell: &Shell,
) -> Result<(), &'static str> {
    if trusted_shell(window).is_ok() {
        return Ok(());
    }
    let inner = shell.inner.lock().await;
    validate_settings_caller(window, shell, &inner)
}

pub(super) fn validate_settings_caller(
    window: &WebviewWindow,
    shell: &Shell,
    inner: &super::Inner,
) -> Result<(), &'static str> {
    if trusted_shell(window).is_ok() {
        return Ok(());
    }
    let active = inner.active.as_ref().ok_or("forbidden")?;
    if report_caller_matches(
        shell.voice_generation.load(Ordering::Acquire),
        window.label(),
        &active.origin,
        &window.url().map_err(|_| "forbidden")?,
    ) {
        Ok(())
    } else {
        Err("forbidden")
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum Operation {
    Read {},
    Ready {},
    Recording {
        enabled: bool,
    },
    Home {},
    Default {
        id: Option<String>,
        enabled: bool,
    },
    Rename {
        id: String,
        name: String,
    },
    Display {
        display: installations::DisplayPreferences,
    },
    /// The member's local revocation of "don't ask again" for one Installation.
    ShortcutTrust {
        id: String,
        trusted: bool,
    },
    Shortcut {
        action: String,
        binding: Option<String>,
    },
    ResetShortcut {
        action: String,
    },
    Microphone {
        mode: installations::MicrophoneMode,
    },
    Delay {
        milliseconds: u16,
    },
    QuitOnClose {
        enabled: bool,
    },
    AuthenticationCompleted {},
}

/// A shortcut the remote Installation asked for, held to the chord the native
/// hook saw the person press while it recorded. The page may start and stop
/// recording but cannot name keys of its own (ADR-0020), or it could watch any
/// key system-wide. Clearing a binding needs no evidence.
fn authorize_remote_binding(
    binding: Option<String>,
    pressed: Option<Vec<std::collections::BTreeSet<u16>>>,
) -> Result<Option<String>, &'static str> {
    let Some(binding) = binding else {
        return Ok(None);
    };
    let parsed = crate::input_bindings::parse_physical(&binding)?;
    let observed = pressed.is_some_and(|chords| {
        chords
            .iter()
            .any(|chord| crate::input_bindings::matches_observed(&parsed, chord))
    });
    if observed {
        Ok(Some(binding))
    } else {
        Err("shortcut_unobserved")
    }
}

/// The chords the native hook captured for the remote Installation's
/// recording, taken so they cannot be committed twice. Shortcuts exist only
/// on Windows.
fn recorded_chord() -> Option<Vec<std::collections::BTreeSet<u16>>> {
    #[cfg(target_os = "windows")]
    {
        crate::mouse_hook::take_capture()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Stops watching keys but keeps the chord already pressed, so the member's
/// Stop can still commit it after the recording window closed.
fn pause_shortcut_capture() {
    #[cfg(target_os = "windows")]
    crate::mouse_hook::pause_capture();
}

/// Drops any capture in progress: the window it belonged to is gone or reset.
pub(super) fn discard_shortcut_capture() {
    #[cfg(target_os = "windows")]
    let _ = crate::mouse_hook::take_capture();
}

/// Drops the remote window's capture and any request it left for the member
/// to answer: neither may outlive the page that made it.
pub(super) fn discard_remote_shortcuts(shell: &Shell) {
    if let Ok(mut remote) = shell.remote_shortcuts.lock() {
        remote.discard();
    }
    discard_shortcut_capture();
}

/// Holds a remote shortcut change for the member to confirm in the Home shell.
/// The page asked; nothing is saved until the local Confirm (ADR-0020).
async fn request_remote_shortcut(
    app: &tauri::AppHandle,
    shell: &Shell,
    action: &str,
    binding: Option<String>,
) -> Result<ShellSnapshot, &'static str> {
    let action = super::remote_shortcuts::parse_action(action)?;
    let origin = {
        let inner = shell.inner.lock().await;
        inner.active.as_ref().ok_or("forbidden")?.origin.clone()
    };
    shell
        .remote_shortcuts
        .lock()
        .map_err(|_| "shortcut_failed")?
        .propose(
            action,
            binding,
            origin,
            shell.voice_generation.load(Ordering::Acquire),
        );
    super::home::request_shortcut_confirmation(app);
    Err("shortcut_pending")
}

/// The Home shell's answer to a remote shortcut request. Only an accepted,
/// current request is saved, and with the binding native code held, not one
/// the answer names.
#[tauri::command]
pub(super) async fn answer_shortcut_request(
    app: tauri::AppHandle,
    window: WebviewWindow,
    shell: tauri::State<'_, Shell>,
    id: u64,
    accept: bool,
    trust: Option<bool>,
) -> Result<ShellSnapshot, &'static str> {
    trusted_shell(&window)?;
    let seen = super::home::reveals(&app);
    let request = shell
        .remote_shortcuts
        .lock()
        .map_err(|_| "shortcut_failed")?
        .answer(id, shell.voice_generation.load(Ordering::Acquire));
    let answered = request.is_some();
    let result = match request {
        Some(request) if accept => {
            let origin = request.origin.clone();
            let saved = super::voice::set_shortcut(
                app.clone(),
                window,
                shell.clone(),
                request.binding,
                request.action,
            )
            .await;
            if saved.is_ok() && trust == Some(true) {
                trust_active_installation(&shell, &origin).await
            } else {
                saved
            }
        }
        _ => Ok(snapshot(&*shell.inner.lock().await)),
    };
    // A newer request keeps Home in front: its dialog cancels the one it
    // replaced, and it can also arrive while this answer is being saved. An
    // answer to a request whose window was replaced has no page to return to.
    let waiting = shell
        .remote_shortcuts
        .lock()
        .is_ok_and(|remote| remote.is_pending());
    if !answered || waiting {
        return result;
    }
    // Back to the page that asked; it re-reads its settings when focused.
    if let Some(remote) = super::installation::remote_window(&app) {
        let _ = remote.show();
        let _ = remote.set_focus();
        // A refusal is reported in Home, which stays to show it.
        if result.is_ok() {
            super::home::release_after_shortcut(&app, seen);
        }
    }
    result
}

/// Remembers "don't ask again" for the Installation the request came from. An
/// address the member never saved stays one that asks.
async fn trust_active_installation(
    shell: &tauri::State<'_, Shell>,
    origin: &str,
) -> Result<ShellSnapshot, &'static str> {
    let mut inner = shell.inner.lock().await;
    let Some(id) = inner
        .active
        .as_ref()
        .filter(|active| active.origin == origin)
        .map(|active| active.id.clone())
    else {
        return Ok(snapshot(&inner));
    };
    let mut next = inner.preferences.clone();
    if next.trust_shortcut_changes(&id, true).is_err() {
        return Ok(snapshot(&inner));
    }
    persist(shell, &next)?;
    inner.preferences = next;
    Ok(snapshot(&inner))
}

/// Which operations the Installation in the remote window may ask for. Which
/// Installations exist, what they are called and which opens at startup are
/// the local shell's to change (ADR-0023); the page only reaches its own call
/// settings.
fn remote_permits(operation: &Operation) -> bool {
    !matches!(
        operation,
        Operation::Default { .. }
            | Operation::Rename { .. }
            | Operation::Display { .. }
            | Operation::ShortcutTrust { .. }
    )
}

#[tauri::command]
pub(super) async fn desktop_settings(
    app: tauri::AppHandle,
    window: WebviewWindow,
    shell: tauri::State<'_, Shell>,
    operation: Operation,
) -> Result<ShellSnapshot, &'static str> {
    trusted_settings(&window, &shell).await?;
    let remote = trusted_shell(&window).is_err();
    if remote && !remote_permits(&operation) {
        return Err("forbidden");
    }
    let result = apply(app, window, shell, operation).await;
    if remote {
        result.map(for_remote)
    } else {
        result
    }
}

async fn apply(
    app: tauri::AppHandle,
    window: WebviewWindow,
    shell: tauri::State<'_, Shell>,
    operation: Operation,
) -> Result<ShellSnapshot, &'static str> {
    match operation {
        Operation::Shortcut { action, binding } => {
            if trusted_shell(&window).is_err() {
                // The F(c) chord check stays: the member is only ever asked
                // about keys they actually pressed while recording.
                let binding = authorize_remote_binding(binding, recorded_chord())?;
                let trusted = {
                    let inner = shell.inner.lock().await;
                    inner.active.as_ref().is_some_and(|active| {
                        inner
                            .preferences
                            .shortcut_changes_trusted(&active.id, &active.origin)
                    })
                };
                if !trusted {
                    return request_remote_shortcut(&app, &shell, &action, binding).await;
                }
                // The member said not to ask again for this Installation; the
                // observed-chord check above still holds it to real presses.
                let action = super::remote_shortcuts::parse_action(&action)?;
                return super::voice::set_shortcut(app, window, shell, binding, action).await;
            }
            return match action.as_str() {
                "mute" => super::voice::set_mute_shortcut(app, window, shell, binding).await,
                "deafen" => super::voice::set_deafen_shortcut(app, window, shell, binding).await,
                "pushToTalk" => {
                    super::voice::set_push_to_talk_shortcut(app, window, shell, binding).await
                }
                "pushToMute" => {
                    super::voice::set_push_to_mute_shortcut(app, window, shell, binding).await
                }
                _ => Err("shortcut_invalid"),
            };
        }
        Operation::ResetShortcut { action } => {
            let action = match action.as_str() {
                "mute" => crate::shortcuts::Action::Mute,
                "deafen" => crate::shortcuts::Action::Deafen,
                "pushToTalk" => crate::shortcuts::Action::PushToTalk,
                "pushToMute" => crate::shortcuts::Action::PushToMute,
                _ => return Err("shortcut_invalid"),
            };
            return super::voice::reset_shortcut(app, window, shell, action).await;
        }
        Operation::Microphone { mode } => {
            return super::voice::set_microphone_mode(app, window, shell, mode).await
        }
        Operation::Delay { milliseconds } => {
            return super::voice::set_push_to_talk_release_delay(app, window, shell, milliseconds)
                .await
        }
        _ => {}
    }
    let mut inner = shell.inner.lock().await;
    // Revalidate after acquiring the mutation lease: a window replacement may have raced it.
    if trusted_shell(&window).is_err() {
        let active = inner.active.as_ref().ok_or("forbidden")?;
        if !report_caller_matches(
            shell.voice_generation.load(Ordering::Acquire),
            window.label(),
            &active.origin,
            &window.url().map_err(|_| "forbidden")?,
        ) {
            return Err("forbidden");
        }
    }
    let mut next = inner.preferences.clone();
    match operation {
        Operation::Read {} => return Ok(snapshot(&inner)),
        Operation::Ready {} => {
            if trusted_shell(&window).is_ok() {
                return Err("forbidden");
            }
            if inner.loading
                && inner.loading_attempt != shell.launch_sequence.load(Ordering::Acquire)
            {
                return Err("connection_cancelled");
            }
            if shell.ready_generation.load(Ordering::Acquire)
                == shell.voice_generation.load(Ordering::Acquire)
            {
                return Ok(snapshot(&inner));
            }
            shell.recording_shortcut.store(false, Ordering::Release);
            discard_remote_shortcuts(&shell);
            shell.ready_generation.store(
                shell.voice_generation.load(Ordering::Acquire),
                Ordering::Release,
            );
            inner.loading = false;
            if !shell.home_requested.load(Ordering::Acquire) {
                if inner.active.as_ref().is_some_and(|active| {
                    crate::window_placement::opens_maximized(&app, &active.id)
                }) {
                    let _ = window.maximize();
                }
                window.show().map_err(|_| "window_failed")?;
                window.set_focus().map_err(|_| "window_failed")?;
                super::home::release(&app);
            }
            let _ = app.emit_to("shell", "shell:ready", &snapshot(&inner));
            return Ok(snapshot(&inner));
        }
        Operation::Recording { enabled } => {
            shell.recording_shortcut.store(enabled, Ordering::Release);
            if enabled {
                super::voice::release_shortcut_holds(&app);
            }
            if trusted_shell(&window).is_err() {
                expire_remote_recording(&app, &shell, enabled)?;
            }
            // The page's own key events are its word; the hook's are the
            // person's. Recording from the remote page captures the latter.
            #[cfg(target_os = "windows")]
            if trusted_shell(&window).is_err() && enabled {
                crate::mouse_hook::begin_capture(&app)?;
            }
            // The page saves before it stops recording, so a recording that
            // ends with keys still held was cancelled: drop them.
            if trusted_shell(&window).is_err() && !enabled {
                discard_shortcut_capture();
            }
            return Ok(snapshot(&inner));
        }
        Operation::Home {} => {
            super::tray::show_shell(&app);
            return Ok(snapshot(&inner));
        }
        Operation::Default { id, enabled } => {
            next.select_default(id, enabled)?;
        }
        Operation::Rename { id, name } => {
            installations::validate_name(Some(&name))?;
            let entry = next
                .installations
                .iter_mut()
                .find(|entry| entry.id == id)
                .ok_or("installation_missing")?;
            entry.name = if name.trim().is_empty() {
                None
            } else {
                Some(name.trim().to_string())
            };
        }
        Operation::Display { display } => next.display = display,
        Operation::ShortcutTrust { id, trusted } => next.trust_shortcut_changes(&id, trusted)?,
        Operation::QuitOnClose { enabled } => next.quit_on_close = enabled,
        Operation::AuthenticationCompleted {} => {
            // Origin comes exclusively from the locally selected, current window.
            if trusted_shell(&window).is_ok() {
                return Err("forbidden");
            }
            let active = authentication_target(inner.active.as_ref(), inner.active_chosen_locally)?;
            next.remember_authenticated(&active)?;
        }
        _ => return Err("forbidden"),
    }
    persist(&shell, &next)?;
    shell
        .quit_on_close
        .store(next.quit_on_close, Ordering::Release);
    inner.preferences = next;
    let _ = app.emit_to("shell", "shell:preferences", ());
    Ok(snapshot(&inner))
}

/// A recording the page started stops watching keys by itself once
/// `RECORDING_LIMIT` passes: the page cannot leave capture running behind the
/// member's typing. What was pressed inside the window waits `STOP_GRACE` for
/// the member's Stop; throwing it away at once refused every Stop pressed
/// after the limit, and keeping it forever let a page claim it at leisure.
fn expire_remote_recording(
    app: &tauri::AppHandle,
    shell: &Shell,
    enabled: bool,
) -> Result<(), &'static str> {
    let mut remote = shell
        .remote_shortcuts
        .lock()
        .map_err(|_| "shortcut_failed")?;
    if !enabled {
        remote.end_recording();
        return Ok(());
    }
    let recording = remote.begin_recording();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(super::remote_shortcuts::RECORDING_LIMIT).await;
        let shell = app.state::<Shell>();
        let expired = shell
            .remote_shortcuts
            .lock()
            .map(|mut remote| remote.expire_recording(recording))
            .unwrap_or(false);
        if !expired {
            return;
        }
        shell.recording_shortcut.store(false, Ordering::Release);
        pause_shortcut_capture();
        tokio::time::sleep(super::remote_shortcuts::STOP_GRACE).await;
        let abandoned = shell
            .remote_shortcuts
            .lock()
            .map(|mut remote| remote.abandon_recording(recording))
            .unwrap_or(false);
        if abandoned {
            discard_shortcut_capture();
        }
    });
    Ok(())
}

/// The Installation a completed sign-in may remember: the active one, and only
/// when the member opened it themselves. A `voxly://` link to an unsaved
/// address can come from any web page, so the page it loads may not save
/// itself as the startup Installation (ADR-0027).
fn authentication_target(
    active: Option<&Installation>,
    chosen_locally: bool,
) -> Result<Installation, &'static str> {
    match active {
        Some(active) if chosen_locally => Ok(active.clone()),
        _ => Err("forbidden"),
    }
}

#[cfg(test)]
mod tests {
    use super::{authentication_target, authorize_remote_binding, remote_permits, Operation};

    #[test]
    fn an_installation_can_bind_only_keys_the_person_pressed_while_recording() {
        let pressed = |keys: &[u16]| {
            Some(vec![keys
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<u16>>()])
        };
        assert_eq!(
            authorize_remote_binding(Some("ControlLeft+KeyM".into()), pressed(&[0x1d, 0x32])),
            Ok(Some("ControlLeft+KeyM".into()))
        );
        // Named by the page with no recording, or not what was pressed.
        assert_eq!(
            authorize_remote_binding(Some("KeyA".into()), None),
            Err("shortcut_unobserved")
        );
        assert_eq!(
            authorize_remote_binding(Some("Control+KeyC".into()), pressed(&[0x1d, 0x32])),
            Err("shortcut_unobserved")
        );
        // Any of the recent chords counts: Stop reached by Tab and Enter
        // comes after the shortcut it saves.
        let set = |keys: &[u16]| {
            keys.iter()
                .copied()
                .collect::<std::collections::BTreeSet<u16>>()
        };
        assert_eq!(
            authorize_remote_binding(
                Some("ControlLeft+KeyM".into()),
                Some(vec![set(&[0x1c]), set(&[0x0f]), set(&[0x1d, 0x32])])
            ),
            Ok(Some("ControlLeft+KeyM".into()))
        );
        // Clearing a binding takes nothing away from the person.
        assert_eq!(authorize_remote_binding(None, None), Ok(None));
        assert_eq!(
            authorize_remote_binding(Some("NotAKey".into()), pressed(&[0x1d])),
            Err("shortcut_invalid")
        );
    }
    use crate::installations::{installation, Preferences};

    #[test]
    fn an_installation_sees_only_its_own_call_settings() {
        // The member's other Installations are other operators' servers; the
        // page loaded in this window has no business knowing or renaming them.
        let mut preferences = Preferences::default();
        preferences.installations = vec![
            installation("https://chat.example.com").unwrap(),
            installation("https://other.example.org").unwrap(),
        ];
        preferences.default_installation_id = Some(preferences.installations[1].id.clone());
        preferences.open_on_startup = true;
        preferences.quit_on_close = true;
        preferences.mute_shortcut = Some("ControlLeft+KeyM".into());
        let remote = super::super::for_remote(super::super::ShellSnapshot::for_test(preferences));
        let json = serde_json::to_value(&remote).unwrap();
        assert_eq!(json["preferences"]["installations"], serde_json::json!([]));
        assert_eq!(
            json["preferences"]["defaultInstallationId"],
            serde_json::Value::Null
        );
        assert_eq!(
            json["preferences"]["openOnStartup"],
            serde_json::json!(false)
        );
        assert_eq!(json["preferences"]["quitOnClose"], serde_json::json!(true));
        assert_eq!(
            json["preferences"]["muteShortcut"],
            serde_json::json!("ControlLeft+KeyM")
        );
    }

    #[test]
    fn an_installation_cannot_change_which_installations_exist_or_open() {
        for value in [
            r#"{"kind":"default","id":null,"enabled":false}"#,
            r#"{"kind":"rename","id":"saved","name":"Name"}"#,
            // Only the member, in the Home shell, decides whether to be asked.
            r#"{"kind":"shortcutTrust","id":"saved","trusted":true}"#,
            r#"{"kind":"shortcutTrust","id":"saved","trusted":false}"#,
        ] {
            assert!(!remote_permits(
                &serde_json::from_str::<Operation>(value).unwrap()
            ));
        }
        for value in [
            r#"{"kind":"read"}"#,
            r#"{"kind":"ready"}"#,
            r#"{"kind":"recording","enabled":true}"#,
            r#"{"kind":"home"}"#,
            r#"{"kind":"quitOnClose","enabled":true}"#,
            r#"{"kind":"microphone","mode":"pushToTalk"}"#,
            r#"{"kind":"delay","milliseconds":200}"#,
            r#"{"kind":"shortcut","action":"mute","binding":null}"#,
            r#"{"kind":"resetShortcut","action":"mute"}"#,
            r#"{"kind":"authenticationCompleted"}"#,
        ] {
            assert!(
                remote_permits(&serde_json::from_str::<Operation>(value).unwrap()),
                "{value}"
            );
        }
    }

    #[test]
    fn authentication_is_remembered_only_for_an_address_chosen_locally() {
        let active = installation("https://chat.example.com").unwrap();
        assert_eq!(
            authentication_target(Some(&active), true).map(|entry| entry.origin),
            Ok(active.origin.clone())
        );
        // A deep link opened without the local Open action.
        assert_eq!(
            authentication_target(Some(&active), false),
            Err("forbidden")
        );
        assert_eq!(authentication_target(None, true), Err("forbidden"));
    }

    #[test]
    fn settings_accept_only_finite_intents_and_never_caller_supplied_authentication_origins() {
        for value in [
            r#"{"kind":"read"}"#,
            r#"{"kind":"quitOnClose","enabled":true}"#,
            r#"{"kind":"resetShortcut","action":"mute"}"#,
            r#"{"kind":"home"}"#,
            r#"{"kind":"authenticationCompleted"}"#,
            r#"{"kind":"microphone","mode":"pushToTalk"}"#,
            r#"{"kind":"default","id":null,"enabled":false}"#,
        ] {
            assert!(serde_json::from_str::<Operation>(value).is_ok());
        }
        for value in [
            r#"{"kind":"authenticationCompleted","origin":"https://evil.example"}"#,
            r#"{"kind":"microphone","mode":"anything"}"#,
            r#"{"kind":"execute","command":"anything"}"#,
            r#"{"kind":"quitOnClose","enabled":"true"}"#,
            r#"{"kind":"quitOnClose","enabled":true,"origin":"https://evil.example"}"#,
            r#"{"kind":"resetShortcut","action":"mute","binding":"Alt+KeyK"}"#,
            r#"{"kind":"update","endpoint":"https://evil.example"}"#,
            r#"{"kind":"rename","id":"saved","name":"Name","path":"../profile"}"#,
        ] {
            assert!(serde_json::from_str::<Operation>(value).is_err());
        }
    }
}
