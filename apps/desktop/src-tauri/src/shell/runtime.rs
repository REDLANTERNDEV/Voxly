//! Tauri startup: plugins, managed state, and background tasks.
use super::installation::offer_desktop_link;
use super::tray::{self, show_current};
use super::voice::{handle_shortcut, start_delivery, VoiceEvent};
use super::{Inner, Shell};
use crate::{
    call_state, deep_links, installations, memory, native_notifications, shortcuts,
    update_installer, updates, window_placement,
};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64};
use tauri::Manager;
use tokio::sync::Mutex;

pub(super) fn run() {
    tauri::Builder::default()
        // tao registers the process for raw keyboard and mouse input by
        // default, and while a window of a process so registered is in front,
        // Windows stops calling its low-level keyboard hook (wry#1761). The
        // shortcut hook must see keys pressed in Voxly itself; nothing here
        // reads device events.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .manage(deep_links::PendingLink::default())
        .manage(super::update_commands::TrayUpdateRequest::default())
        .manage(super::home::Home::default())
        // Register first, before any other plugin initializes a webview.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(target) = deep_links::from_args(&args) {
                offer_desktop_link(app, target);
            } else if args.len() == 1 {
                show_current(app);
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        // Handle browser opening in Rust. The plugin's default injected click
        // listener would consume remote links and invoke its forbidden IPC API.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(handle_shortcut)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            super::diagnostics::save_voice_diagnostics,
            super::notification_commands::activate_installation,
            super::notification_commands::minimize_installation,
            super::notification_commands::reset_notification_permission,
            super::notification_commands::reset_microphone_permission,
            super::notification_commands::reset_camera_permission,
            super::notification_commands::set_installation_theme,
            super::notification_commands::show_desktop_notification,
            super::notification_commands::close_desktop_notification,
            super::installation::shell_state,
            super::settings::desktop_settings,
            super::settings::answer_shortcut_request,
            super::installation::take_desktop_link,
            super::home::take_home_requests,
            super::installation::transition_state,
            super::installation::report_call_state,
            super::installation::save_installation,
            super::installation::forget_installation,
            super::installation::connect_installation,
            super::installation::cancel_connection,
            super::installation::disconnect_installation,
            super::installation::open_installation_browser,
            super::installation::set_language,
            super::installation::acknowledge_tray,
            super::installation::quit_app,
            super::update_commands::shell_update_state,
            super::update_commands::take_tray_update_check,
            super::update_commands::read_desktop_update,
            super::update_commands::review_desktop_update,
            super::update_commands::check_shell_update,
            super::update_commands::download_shell_update,
            super::update_commands::cancel_shell_update,
            super::update_commands::install_shell_update,
            super::voice::set_mute_shortcut,
            super::voice::set_deafen_shortcut,
            super::voice::set_push_to_talk_shortcut,
            super::voice::set_push_to_mute_shortcut,
            super::voice::set_microphone_mode,
            super::voice::set_push_to_talk_release_delay
        ])
        .setup(|app| {
            crate::platform::configure_taskbar_identity(app.handle());
            crate::platform::hide_single_instance_window(app.handle());
            if let Ok(cache) = app.path().app_cache_dir() {
                update_installer::cleanup(&cache.join("updates"));
            }
            let updates_enabled = cfg!(target_os = "windows") && updates::configured(app.handle());
            if updates_enabled {
                // No updater plugin ACL is granted to any webview, including the shell.
                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            app.manage(updates::Updates::new(updates_enabled));
            let data = app.path().app_local_data_dir()?;
            let preferences = installations::load(&data.join("installations.json"))
                .map_err(std::io::Error::other)?;
            if !data.join("installations.json").exists() {
                installations::save(&data.join("installations.json"), &preferences)
                    .map_err(std::io::Error::other)?;
            }
            let language = preferences.language;
            let tray_menu = tray::create(app, language)?;
            let mut registrations = std::array::from_fn(|_| shortcuts::Registration::default());
            let latches = std::array::from_fn(|_| shortcuts::ShortcutLatch::default());
            for action in shortcuts::Action::ALL {
                if cfg!(target_os = "windows") {
                    registrations[action.index()].restore(
                        preferences.binding(action),
                        &mut shortcuts::NativeRegistry {
                            app: app.handle(),
                            action,
                            current: None,
                        },
                    );
                }
                latches[action.index()].bind(registrations[action.index()].active.as_deref());
            }
            let (shortcut_events, events) = tokio::sync::mpsc::unbounded_channel::<VoiceEvent>();
            let release_delay_ms = preferences.push_to_talk_release_delay_ms;
            let quit_on_close = preferences.quit_on_close;
            app.manage(native_notifications::Notifications::default());
            app.manage(window_placement::Placements::load(
                data.join("window-placements.json"),
            ));
            app.manage(Shell {
                reports: call_state::Reports::default(),
                recording_shortcut: AtomicBool::new(false),
                quit_on_close: AtomicBool::new(quit_on_close),
                ready_generation: AtomicU64::new(0),
                home_requested: AtomicBool::new(false),
                launch_sequence: AtomicU64::new(0),
                inner: Mutex::new(Inner {
                    preferences,
                    active: None,
                    active_chosen_locally: false,
                    loading: false,
                    loading_attempt: 0,
                    shortcuts: registrations,
                }),
                data,
                menu: tray_menu,
                shortcut_latches: latches,
                shortcut_events,
                voice_generation: AtomicU64::new(0),
                voice_target: std::sync::RwLock::new(None),
                push_to_talk_release_delay_ms: AtomicU16::new(release_delay_ms),
                call_query: Default::default(),
                window_changed: Default::default(),
                remote_shortcuts: Default::default(),
            });
            // Like Discord, a plain start shows the card while it checks, and Home
            // opens after it. A launch with arguments (a `voxly://` link, or the
            // reopening after a failed update) opens Home at once.
            let launch_card = (updates_enabled && std::env::args_os().len() == 1)
                .then(|| crate::update_card::LaunchCard::open(language))
                .flatten();
            let home_waits = launch_card.is_some();
            // A relaunch after a silent update closes the install card that waited
            // for it. A launch card does that itself once it is drawn, so the two
            // overlap and the screen is never left empty between them.
            if !home_waits {
                crate::update_card::dismiss();
            }
            if updates_enabled {
                let update_app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(card) = launch_card {
                        super::launch::run(&update_app, card).await;
                        let updates = update_app.state::<updates::Updates>();
                        tokio::time::sleep(updates.next_check_delay()).await;
                    }
                    loop {
                        let updates = update_app.state::<updates::Updates>();
                        let scheduled = updates::Trigger::Scheduled;
                        if updates.check(&update_app, scheduled).await.is_ok()
                            && updates.background_download_allowed()
                        {
                            let _ = updates.download(&update_app, scheduled).await;
                        }
                        // Native scheduling also runs while every window is hidden.
                        tokio::time::sleep(updates.next_check_delay()).await;
                    }
                });
            }
            start_delivery(app.handle(), events);
            #[cfg(target_os = "windows")]
            start_system_activity(app.handle().clone());
            start_visibility_checks(app.handle().clone());
            if !home_waits {
                open_shell(app.handle())?;
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("could not start Voxly desktop")
        .run(|app, event| {
            // The last window closed without a Quit. Voxly lives in the tray, so
            // it stays, with Home as the window to recover from.
            if let tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
                tray::show_shell(app);
            }
        });
}

/// Keeps what WebView2 is told in step with whether the Installation window can
/// be seen and whether it is in a call.
fn start_visibility_checks(app: tauri::AppHandle) {
    use std::sync::atomic::Ordering;
    tauri::async_runtime::spawn(async move {
        let mut applied = (0, memory::Target::Normal);
        loop {
            let shell = app.state::<Shell>();
            let _ = tokio::time::timeout(memory::RECHECK, shell.window_changed.notified()).await;
            let generation = shell.voice_generation.load(Ordering::Acquire);
            let Some(remote) = super::installation::remote_window(&app) else {
                continue;
            };
            if applied.0 != generation {
                applied = (generation, memory::Target::Normal);
            }
            // A loading window is hidden too, and must not be slowed down.
            let ready = shell.ready_generation.load(Ordering::Acquire) == generation;
            memory::sync_drawing(&remote, ready);
            let in_call = if ready && memory::hidden(&remote) {
                super::installation::query_call_state(&app, &shell)
                    .await
                    .map(|report| report.needs_confirmation())
            } else {
                None
            };
            if shell.voice_generation.load(Ordering::Acquire) != generation {
                continue;
            }
            // The member may have come back while the page answered.
            let target = memory::target(memory::hidden(&remote), in_call);
            if applied.1 != target {
                memory::apply(&remote, target);
                applied.1 = target;
            }
        }
    });
}

/// Polls Windows for machine-wide input and a locked session for as long as the
/// app runs. Delivery checks the remote window each time, so nothing here has to
/// follow installations being opened, switched or closed.
#[cfg(target_os = "windows")]
fn start_system_activity(app: tauri::AppHandle) {
    use crate::system_activity::{sample, Tracker, POLL_INTERVAL};
    let _ = std::thread::Builder::new()
        .name("system-activity".into())
        .spawn(move || {
            let mut tracker = Tracker::default();
            loop {
                if let Some(signal) =
                    sample().and_then(|(input, locked)| tracker.observe(input, locked))
                {
                    super::installation::deliver_system_activity(&app, signal);
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        });
}

/// The first Home, opened at setup or once the launch card has finished with it.
pub(super) fn open_shell(app: &tauri::AppHandle) -> tauri::Result<()> {
    super::home::open(app)?;
    super::update_commands::initialize_tray_check(app);
    // Validate the original, bounded URI rather than a plugin-normalized
    // URL. The same parser handles single-instance forwarded arguments.
    if cfg!(windows) {
        let args: Option<Vec<String>> = std::env::args_os()
            .take(3)
            .map(|arg| arg.into_string().ok())
            .collect();
        if let Some(target) = args.as_deref().and_then(deep_links::from_args) {
            offer_desktop_link(app, target);
        }
    }
    Ok(())
}
