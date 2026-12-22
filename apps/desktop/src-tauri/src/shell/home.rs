//! Home's lifetime. Home exists while it is visible or while no Installation is
//! ready, because its webview is a whole second set of browser processes
//! (ADR-0044).
use super::remote_shortcuts::ShortcutRequest;
use super::trust::{shell_navigation, trusted_shell};
use super::Shell;
use crate::{appearance, browser_surface, window_placement};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[derive(Default)]
pub(super) struct Home(Mutex<Lifetime>);

impl Home {
    fn lock(&self) -> MutexGuard<'_, Lifetime> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Hands something waiting over to Home's page, unless that page is about
    /// to be destroyed: it would take the request with it, and the Home built
    /// next would have nothing to show.
    pub(super) fn hand_over<T>(&self, take: impl FnOnce() -> T) -> Option<T> {
        self.lock().hand_over(|_| take())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// Startup opens the first Home, after the launch card when there is one.
    #[default]
    Starting,
    Absent,
    Building,
    Open,
    Closing,
}

#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    Show,
    Build,
}

#[derive(Default)]
struct Lifetime {
    stage: Stage,
    /// Counts reveals, so a release decided earlier cannot undo a later one.
    reveals: u64,
    /// Asked for while the old window was still closing.
    wanted: bool,
    /// Home was gone and came back only for a shortcut confirmation.
    for_shortcut: bool,
    quit: bool,
    review_update: bool,
}

impl Lifetime {
    /// Like `reveal`, but remembers when nothing else wanted Home.
    fn reveal_for_shortcut(&mut self) -> Step {
        let alone = self.for_shortcut
            || self.stage == Stage::Absent
            || (self.stage == Stage::Closing && !self.wanted);
        let step = self.reveal();
        self.for_shortcut = alone;
        step
    }

    fn reveal(&mut self) -> Step {
        self.reveals += 1;
        // Any other reason to open Home means the member wants it to stay.
        self.for_shortcut = false;
        match self.stage {
            Stage::Open => Step::Show,
            Stage::Absent => {
                self.stage = Stage::Building;
                Step::Build
            }
            Stage::Closing => {
                self.wanted = true;
                Step::Nothing
            }
            // It shows itself once built.
            Stage::Starting | Stage::Building => Step::Nothing,
        }
    }

    /// Whether the window should be destroyed now. `seen` is the reveal count
    /// from when the caller decided; a newer reveal keeps Home.
    fn release(&mut self, seen: Option<u64>) -> bool {
        if self.stage != Stage::Open || seen.is_some_and(|seen| seen != self.reveals) {
            return false;
        }
        self.stage = Stage::Closing;
        self.for_shortcut = false;
        true
    }

    fn closed(&mut self) -> Step {
        self.stage = Stage::Absent;
        if std::mem::take(&mut self.wanted) {
            self.stage = Stage::Building;
            Step::Build
        } else {
            Step::Nothing
        }
    }

    /// Returns whether a Quit was waiting to be asked about.
    fn build_failed(&mut self) -> bool {
        self.stage = Stage::Absent;
        self.quit
    }

    /// The member closed Home, and with it whatever it had yet to ask. A Quit
    /// left behind would otherwise run the next time Home opens.
    fn dismiss(&mut self) -> u64 {
        self.quit = false;
        self.review_update = false;
        self.reveals
    }

    fn hand_over<T>(&mut self, take: impl FnOnce(&mut Self) -> T) -> Option<T> {
        (self.stage != Stage::Closing).then(|| take(self))
    }
}

/// Shows Home, building it again if it was released.
pub(super) fn reveal(app: &AppHandle) {
    let step = app.state::<Home>().lock().reveal();
    take_step(app, step);
}

fn take_step(app: &AppHandle, step: Step) {
    match step {
        Step::Nothing => {}
        Step::Show => {
            if let Some(window) = app.get_webview_window("shell") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
        Step::Build => rebuild(app),
    }
}

/// Destroys Home, and with it the browser processes only Home uses. Without a
/// ready Installation it stays, as the window to recover from.
pub(super) fn release(app: &AppHandle) {
    release_unless_revealed(app, None);
}

fn release_unless_revealed(app: &AppHandle, seen: Option<u64>) {
    let shell = app.state::<Shell>();
    if !shell.installation_ready() || !app.state::<Home>().lock().release(seen) {
        return;
    }
    // Home cannot end its own recording once its page is gone.
    shell.recording_shortcut.store(false, Ordering::Release);
    // A move made just now may still be waiting for its delayed write.
    let _ = app.state::<window_placement::Placements>().save();
    let Some(window) = app.get_webview_window("shell") else {
        return;
    };
    if window.destroy().is_err() {
        app.state::<Home>().lock().stage = Stage::Open;
        let _ = window.hide();
    }
}

/// The member closed Home. It hides at once, and goes away for good when an
/// Installation is ready to stand in for it.
pub(super) fn close(window: &WebviewWindow) {
    let app = window.app_handle();
    let seen = app.state::<Home>().lock().dismiss();
    // Home is no longer asked for, so an Installation still loading shows
    // itself once ready instead of leaving both windows hidden.
    app.state::<Shell>()
        .home_requested
        .store(false, Ordering::Release);
    let _ = window.hide();
    release_when_settled(app, seen);
}

/// The member answered a shortcut confirmation. A Home that came back only to
/// ask goes away again; one the member opened stays.
pub(super) fn release_after_shortcut(app: &AppHandle, seen: u64) {
    if app.state::<Home>().lock().for_shortcut {
        release_when_settled(app, seen);
    }
}

/// How often Home has been revealed, for `release_when_settled`.
pub(super) fn reveals(app: &AppHandle) -> u64 {
    app.state::<Home>().lock().reveals
}

/// Releases Home unless it was revealed again after `seen`. Waits for any
/// connection under way: a switch destroys the old window before the new one
/// exists, and Home must be there in between.
fn release_when_settled(app: &AppHandle, seen: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let shell = app.state::<Shell>();
        let _settled = shell.inner.lock().await;
        release_unless_revealed(&app, Some(seen));
    });
}

/// Creating a webview inside an event handler deadlocks on Windows, and a
/// destroyed window keeps its label until its event has been handled. Leaving
/// the main thread first queues the work behind both.
fn rebuild(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let main = app.clone();
        let queued = app.run_on_main_thread(move || match open(&main) {
            Ok(window) => {
                let _ = window.set_focus();
            }
            Err(_) => build_failed(&main),
        });
        if queued.is_err() {
            build_failed(&app);
        }
    });
}

fn build_failed(app: &AppHandle) {
    let quitting = app.state::<Home>().lock().build_failed();
    eprintln!("Could not open Voxly Home");
    // With nowhere to ask, an explicit Quit must still end the app.
    if quitting {
        app.exit(0);
    }
}

pub(super) fn open(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
        // Shown once it is where the member left it.
        .visible(false)
        .background_color(tauri::window::Color(15, 19, 25, 255))
        .on_navigation(shell_navigation)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .build()?;
    browser_surface::apply(&window);
    app.state::<Home>().lock().stage = Stage::Open;
    let _ = appearance::apply(&window, appearance::WindowTheme::Welcome);
    match window_placement::apply(&window, window_placement::HOME) {
        Some(true) => {
            let _ = window.maximize();
        }
        Some(false) => {}
        None => {
            let _ = window.center();
        }
    }
    window_placement::track(&window, window_placement::HOME.to_owned());
    let home = window.clone();
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::Focused(true) => {
            let _ = appearance::apply(&home, appearance::WindowTheme::Welcome);
        }
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            super::close_requested(&home);
        }
        tauri::WindowEvent::Destroyed => {
            let app = home.app_handle();
            let step = app.state::<Home>().lock().closed();
            if step == Step::Build {
                rebuild(app);
            }
        }
        _ => {}
    });
    window.show()?;
    Ok(window)
}

/// The events only say that something is waiting: Home may still be loading,
/// or may not exist yet, so the request itself is held here until taken.
pub(super) fn request_quit(app: &AppHandle) {
    app.state::<Home>().lock().quit = true;
    super::tray::show_shell(app);
    let _ = app.emit_to("shell", "shell:quit-requested", ());
}

/// The request itself waits in `RemoteShortcuts`.
pub(super) fn request_shortcut_confirmation(app: &AppHandle) {
    super::tray::ask_for_home(app);
    let step = app.state::<Home>().lock().reveal_for_shortcut();
    take_step(app, step);
    let _ = app.emit_to("shell", "shell:shortcut-request", ());
}

pub(super) fn request_update_review(app: &AppHandle) {
    app.state::<Home>().lock().review_update = true;
    super::tray::show_shell(app);
    let _ = app.emit_to("shell", "shell:review-update", ());
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HomeRequests {
    quit: bool,
    review_update: bool,
    shortcut: Option<ShortcutRequest>,
}

/// Everything waiting for Home, each handed over once.
#[tauri::command]
pub(super) async fn take_home_requests(
    window: WebviewWindow,
    shell: tauri::State<'_, Shell>,
    home: tauri::State<'_, Home>,
) -> Result<HomeRequests, &'static str> {
    trusted_shell(&window)?;
    home.lock()
        .hand_over(|lifetime| {
            let shortcut = shell
                .remote_shortcuts
                .lock()
                .map_err(|_| "shortcut_failed")?
                .present(shell.voice_generation.load(Ordering::Acquire));
            Ok(HomeRequests {
                quit: std::mem::take(&mut lifetime.quit),
                review_update: std::mem::take(&mut lifetime.review_update),
                shortcut,
            })
        })
        .unwrap_or_else(|| Ok(HomeRequests::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Lifetime {
        Lifetime {
            stage: Stage::Open,
            ..Default::default()
        }
    }

    #[test]
    fn startup_and_a_build_under_way_never_open_a_second_home() {
        let mut home = Lifetime::default();
        assert_eq!(home.reveal(), Step::Nothing);
        assert_eq!(home.stage, Stage::Starting);
        home.stage = Stage::Absent;
        assert_eq!(home.reveal(), Step::Build);
        assert_eq!(home.reveal(), Step::Nothing);
    }

    #[test]
    fn an_open_home_is_shown_and_released_once() {
        let mut home = open();
        assert_eq!(home.reveal(), Step::Show);
        assert!(home.release(None));
        assert!(!home.release(None));
        assert_eq!(home.closed(), Step::Nothing);
        assert_eq!(home.stage, Stage::Absent);
    }

    #[test]
    fn a_reveal_while_closing_opens_home_again_after_it_closed() {
        let mut home = open();
        assert!(home.release(None));
        assert_eq!(home.reveal(), Step::Nothing);
        assert_eq!(home.reveal(), Step::Nothing);
        assert_eq!(home.closed(), Step::Build);
        assert_eq!(home.reveal(), Step::Nothing);
        home.stage = Stage::Open;
        assert!(home.release(None));
        assert_eq!(home.closed(), Step::Nothing);
    }

    #[test]
    fn home_leaves_after_a_shortcut_answer_only_if_it_came_back_for_it() {
        let mut home = Lifetime {
            stage: Stage::Absent,
            ..Default::default()
        };
        assert_eq!(home.reveal_for_shortcut(), Step::Build);
        home.stage = Stage::Open;
        // A newer request replaces the question, not the reason.
        assert_eq!(home.reveal_for_shortcut(), Step::Show);
        assert!(home.for_shortcut);
        // Opening Home from the tray meanwhile means it stays.
        home.reveal();
        home.reveal_for_shortcut();
        assert!(!home.for_shortcut);

        assert!(home.release(None));
        home.reveal_for_shortcut();
        assert!(home.for_shortcut);
        assert_eq!(home.closed(), Step::Build);

        let mut wanted = open();
        assert!(wanted.release(None));
        wanted.reveal();
        wanted.reveal_for_shortcut();
        assert!(!wanted.for_shortcut);
    }

    #[test]
    fn a_later_reveal_keeps_home_from_an_earlier_close() {
        let mut home = open();
        let seen = home.reveals;
        home.reveal();
        assert!(!home.release(Some(seen)));
        assert!(home.release(Some(home.reveals)));
    }

    #[test]
    fn a_closing_home_leaves_requests_for_the_one_built_next() {
        let mut home = open();
        home.quit = true;
        assert!(home.release(None));
        assert_eq!(home.reveal(), Step::Nothing);
        assert_eq!(home.hand_over(|home| std::mem::take(&mut home.quit)), None);
        assert_eq!(home.closed(), Step::Build);
        assert_eq!(
            home.hand_over(|home| std::mem::take(&mut home.quit)),
            Some(true)
        );
    }

    #[test]
    fn closing_home_drops_a_quit_it_never_asked_about() {
        let mut home = open();
        home.quit = true;
        home.review_update = true;
        home.dismiss();
        assert!(!home.quit && !home.review_update);
        assert!(!home.build_failed());
    }

    #[test]
    fn a_quit_that_cannot_be_asked_still_ends_the_app() {
        let mut home = Lifetime {
            stage: Stage::Building,
            quit: true,
            ..Default::default()
        };
        assert!(home.build_failed());
        assert_eq!(home.stage, Stage::Absent);
        assert_eq!(home.reveal(), Step::Build);
    }
}
