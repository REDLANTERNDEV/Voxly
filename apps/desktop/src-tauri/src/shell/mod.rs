//! Desktop shell orchestration. Platform adapters remain at the crate root.
mod diagnostics;
mod home;
mod installation;
mod launch;
mod notification_commands;
mod remote_shortcuts;
mod runtime;
mod settings;
mod tray;
pub(crate) mod trust;
mod update_commands;
mod voice;

use crate::installations::{Installation, Preferences};
use crate::{call_state, installations, shortcuts};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64};
use tokio::sync::Mutex;
use tray::TrayMenu;
pub(crate) use update_commands::publish_update_state;
#[cfg(target_os = "windows")]
pub(crate) use voice::queue_voice_action;
use voice::VoiceEvent;

pub(crate) struct Shell {
    pub(crate) inner: Mutex<Inner>,
    recording_shortcut: AtomicBool,
    quit_on_close: AtomicBool,
    ready_generation: AtomicU64,
    home_requested: AtomicBool,
    launch_sequence: AtomicU64,
    pub(crate) reports: call_state::Reports,
    pub(crate) data: PathBuf,
    menu: TrayMenu,
    shortcut_latches: [shortcuts::ShortcutLatch; 4],
    shortcut_events: tokio::sync::mpsc::UnboundedSender<VoiceEvent>,
    pub(crate) voice_generation: AtomicU64,
    voice_target: std::sync::RwLock<Option<Installation>>,
    push_to_talk_release_delay_ms: AtomicU16,
    /// One call-state question at a time: a newer one replaces the older.
    call_query: Mutex<()>,
    /// Wakes the visibility check when the Installation window is hidden, shown,
    /// minimized or restored.
    pub(crate) window_changed: tokio::sync::Notify,
    /// A remote Installation's shortcut request and recording; see ADR-0020.
    remote_shortcuts: std::sync::Mutex<remote_shortcuts::RemoteShortcuts>,
}

impl Shell {
    /// Whether an Installation is open and its page has reported ready.
    /// Whether the current window's page has reported ready. Takes no lock, so
    /// window events may ask on the main thread: commands hold `voice_target`
    /// while they wait for that thread, and waiting on them there would hang.
    fn page_ready(&self) -> bool {
        use std::sync::atomic::Ordering;
        self.ready_generation.load(Ordering::Acquire)
            == self.voice_generation.load(Ordering::Acquire)
    }

    fn installation_ready(&self) -> bool {
        self.page_ready()
            && self
                .voice_target
                .read()
                .is_ok_and(|target| target.is_some())
    }
}

pub(crate) struct Inner {
    preferences: Preferences,
    pub(crate) active: Option<Installation>,
    /// Whether the member opened the active Installation themselves: a saved
    /// entry, a typed address, or a link they confirmed with the local Open.
    /// Only such an Installation may remember itself after signing in.
    active_chosen_locally: bool,
    loading: bool,
    loading_attempt: u64,
    shortcuts: [shortcuts::Registration; 4],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ShellSnapshot {
    preferences: Preferences,
    active: Option<Installation>,
    loading: bool,
    platform: &'static str,
    shell_version: &'static str,
    registered_mute_shortcut: Option<String>,
    shortcut_error: Option<&'static str>,
    registered_deafen_shortcut: Option<String>,
    deafen_shortcut_error: Option<&'static str>,
    registered_push_to_talk_shortcut: Option<String>,
    push_to_talk_shortcut_error: Option<&'static str>,
    registered_push_to_mute_shortcut: Option<String>,
    push_to_mute_shortcut_error: Option<&'static str>,
}

fn snapshot(inner: &Inner) -> ShellSnapshot {
    ShellSnapshot {
        preferences: inner.preferences.clone(),
        active: inner.active.clone(),
        loading: inner.loading,
        platform: std::env::consts::OS,
        shell_version: env!("CARGO_PKG_VERSION"),
        registered_mute_shortcut: inner.shortcuts[0].active.clone(),
        shortcut_error: inner.shortcuts[0].error,
        registered_deafen_shortcut: inner.shortcuts[1].active.clone(),
        deafen_shortcut_error: inner.shortcuts[1].error,
        registered_push_to_talk_shortcut: inner.shortcuts[2].active.clone(),
        push_to_talk_shortcut_error: inner.shortcuts[2].error,
        registered_push_to_mute_shortcut: inner.shortcuts[3].active.clone(),
        push_to_mute_shortcut_error: inner.shortcuts[3].error,
    }
}

/// What the Installation in the remote window may see: its own call settings,
/// not the member's other Installations or which of them opens at startup.
/// Those are other operators' servers, and choosing between them is the local
/// shell's (ADR-0023).
fn for_remote(mut snapshot: ShellSnapshot) -> ShellSnapshot {
    snapshot.preferences.installations.clear();
    snapshot.preferences.default_installation_id = None;
    snapshot.preferences.open_on_startup = false;
    snapshot
}

#[cfg(test)]
impl ShellSnapshot {
    fn for_test(preferences: Preferences) -> Self {
        ShellSnapshot {
            preferences,
            active: None,
            loading: false,
            platform: "test",
            shell_version: "0",
            registered_mute_shortcut: None,
            shortcut_error: None,
            registered_deafen_shortcut: None,
            deafen_shortcut_error: None,
            registered_push_to_talk_shortcut: None,
            push_to_talk_shortcut_error: None,
            registered_push_to_mute_shortcut: None,
            push_to_mute_shortcut_error: None,
        }
    }
}

fn persist(shell: &Shell, preferences: &Preferences) -> Result<(), &'static str> {
    installations::save(&shell.data.join("installations.json"), preferences)
}

pub(crate) fn run() {
    runtime::run();
}

// Native close buttons and Alt+F4 share the same trusted quit flow as the tray.
pub(crate) fn close_requested(window: &tauri::WebviewWindow) {
    use std::sync::atomic::Ordering;
    use tauri::Manager;
    if window
        .app_handle()
        .state::<Shell>()
        .quit_on_close
        .load(Ordering::Acquire)
    {
        home::request_quit(window.app_handle());
    } else if window.label() == "shell" {
        home::close(window);
    } else {
        let _ = window.hide();
        visibility_changed(window);
    }
}

/// The Installation window was hidden, shown, minimized or restored.
pub(crate) fn visibility_changed(window: &tauri::WebviewWindow) {
    use tauri::Manager;
    let shell = window.app_handle().state::<Shell>();
    crate::memory::sync_drawing(window, shell.page_ready());
    shell.window_changed.notify_one();
}

/// Brings the Installation window to the front. It draws again first, so it
/// doesn't come back blank.
fn reveal_installation(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    crate::memory::resume_drawing(window);
    window.unminimize()?;
    window.show()?;
    visibility_changed(window);
    window.set_focus()
}
