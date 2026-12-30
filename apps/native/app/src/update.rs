//! Updates as the member meets them: the card at the start and while one is installed, and
//! what the rest of the window knows about them.
//!
//! The program that is replaced stays until the end. It shows the card, waits for the
//! installer, and starts the new version with the member's own rights.

use std::{process::ExitCode, rc::Rc, time::Duration};

use futures_util::future::{Either, select};
use gpui::{
    Animation, AnimationExt, AnyElement, App, AsyncApp, Bounds, Context, Entity, FontWeight, Role,
    SharedString, Task, Window, WindowBounds, WindowHandle, WindowOptions, div, img, prelude::*,
    px, relative, size,
};
use tokio::{runtime::Handle, sync::mpsc, task::JoinHandle};
use voxly_client::updates::{
    Asked, Phase, State, Trouble, UpdateChannel, Updater, Version, Waiting,
};
use voxly_platform::setup::{self, Running};

use crate::{
    desk::{Arrival, Desk},
    look::Look,
    parts::people,
    settings::{self, fonts, look, say},
    web::words,
    words::{self as own, Word, fill},
};

/// How long the start waits to hear whether there is something newer, and then for the
/// download.
const LOOKING: Duration = Duration::from_secs(3);
const FETCHING: Duration = Duration::from_secs(90);
/// No installer takes this long. One that hangs is not waited for.
const INSTALLING: Duration = Duration::from_secs(600);
/// Long enough to read that nothing was installed.
const FAILED: Duration = Duration::from_secs(4);

/// For the installed program alone. A copy that somebody unpacked cannot be replaced.
pub fn here() -> Option<Updater> {
    let channel = UpdateChannel::built_in()?;
    setup::installed_folder()?;
    let folder = voxly_platform::local_folder()?.join("updates");
    Some(Updater::new(channel, Version::own(), folder))
}

/// This program with an administrator's rights. Any program can ask for this, so it trusts
/// nothing but the signature, and says nothing but whether it worked.
pub fn install(waiting: &Waiting) -> ExitCode {
    let install = || {
        let folder = setup::installed_folder()?.join("update");
        let copy = UpdateChannel::built_in()?.unpack(Version::own(), waiting, &folder);
        let done = copy.ok().and_then(|copy| setup::install(&copy).ok());
        let _ = std::fs::remove_dir_all(folder);
        done
    };
    if install() == Some(true) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// What came of asking Windows to start the installer.
pub enum Began {
    Yes(Running),
    /// The member did not give their consent.
    Refused,
    Failed,
}

/// What the window knows about updates.
pub struct Updates {
    updater: Option<Updater>,
    runtime: Handle,
    state: State,
    /// The program was started again because the last one could not be installed.
    failed: bool,
    _hearing: Option<Task<()>>,
}

impl Updates {
    pub fn new(
        updater: Option<Updater>,
        failed: bool,
        runtime: Handle,
        cx: &mut Context<Self>,
    ) -> Self {
        let hearing = updater.as_ref().map(|updater| {
            let mut states = updater.states();
            cx.spawn(async move |this, cx| {
                while states.changed().await.is_ok() {
                    let state = states.borrow_and_update().clone();
                    let heard = this.update(cx, |this: &mut Self, cx| {
                        this.state = state;
                        cx.notify();
                    });
                    if heard.is_err() {
                        return;
                    }
                }
            })
        });
        Self {
            state: updater.as_ref().map(Updater::state).unwrap_or_default(),
            updater,
            runtime,
            failed,
            _hearing: hearing,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Whether this program can be updated at all.
    pub fn are_possible(&self) -> bool {
        self.updater.is_some()
    }

    pub fn is_ready(&self) -> bool {
        self.state.phase == Phase::Ready
    }

    pub fn is_installing(&self) -> bool {
        self.state.phase == Phase::Installing
    }

    /// The member wants to know, and to have it if there is something.
    pub fn look(&mut self) {
        self.failed = false;
        if let Some(updater) = self.updater.clone() {
            self.runtime
                .spawn(async move { updater.look(Asked::Member).await });
        }
    }

    pub fn fetch(&mut self) {
        self.failed = false;
        if let Some(updater) = self.updater.clone() {
            self.runtime
                .spawn(async move { updater.fetch(Asked::Member).await });
        }
    }

    pub fn cancel(&self) {
        if let Some(updater) = &self.updater {
            updater.cancel();
        }
    }

    pub fn take(&mut self) -> Option<JoinHandle<Option<Waiting>>> {
        self.failed = false;
        let updater = self.updater.clone()?;
        Some(self.runtime.spawn(async move { updater.take().await }))
    }

    pub fn not_installed(&self, failed: bool) {
        if let Some(updater) = &self.updater {
            updater.not_installed(failed);
        }
    }

    /// The line for the dock and whether it is about trouble, or none when there is nothing to
    /// do about it.
    pub fn notice(&self) -> Option<(Word, bool)> {
        let trouble = match self.state.trouble {
            Some(Trouble::Unreachable) => Some((words::DESKTOP_UPDATE_ERROR, true)),
            Some(Trouble::NotGenuine | Trouble::NotForThis) => {
                Some((words::DESKTOP_UPDATE_INVALID, true))
            }
            Some(Trouble::NotInstalled) | None => None,
        };
        match self.state.phase {
            Phase::Downloading { .. } => Some((words::DESKTOP_UPDATE_DOWNLOADING, false)),
            Phase::Ready => Some((words::DESKTOP_UPDATE_READY, false)),
            Phase::Installing => Some((words::DESKTOP_UPDATE_INSTALLING, false)),
            Phase::Available if self.state.put_off => None,
            Phase::Available => trouble.or(Some((words::DESKTOP_UPDATE_AVAILABLE, false))),
            Phase::Idle | Phase::Checking | Phase::Current | Phase::Failed => trouble,
        }
    }

    /// How things stand, in a whole sentence, and whether that is trouble.
    pub fn sentence(&self, cx: &App) -> (String, bool) {
        let State { phase, trouble, .. } = &self.state;
        let (word, wrong) = match trouble {
            _ if self.failed => (own::UPDATE_FAILED, true),
            Some(Trouble::Unreachable) => (own::UPDATE_UNREACHABLE, true),
            Some(Trouble::NotGenuine) => (own::UPDATE_NOT_GENUINE, true),
            Some(Trouble::NotForThis) => (own::UPDATE_NOT_FOR_THIS, true),
            Some(Trouble::NotInstalled) => (own::UPDATE_FAILED, true),
            None => {
                let word = match phase {
                    Phase::Idle | Phase::Failed => own::UPDATE_IDLE,
                    Phase::Checking => own::CHECKING,
                    Phase::Current => own::UPDATE_CURRENT,
                    Phase::Available => own::UPDATE_AVAILABLE,
                    Phase::Downloading { .. } => own::DOWNLOADING,
                    Phase::Ready => own::UPDATE_READY,
                    Phase::Installing => own::UPDATE_STARTING,
                };
                (word, false)
            }
        };
        (self.with_version(say(word, cx)), wrong)
    }

    /// The newer version in place of its name.
    pub fn with_version(&self, text: &str) -> String {
        let version = self.state.version.map(|version| version.to_string());
        fill(text, "version", &version.unwrap_or_default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Looking,
    Fetching(Version, Option<u8>),
    Installing(Version),
    /// Nothing was installed, and this version starts again.
    Failed,
}

impl Stage {
    fn words(self) -> (Word, Word, Option<Version>) {
        match self {
            Self::Looking => (own::STARTING, own::CHECKING, None),
            Self::Fetching(version, _) => (own::UPDATING, own::DOWNLOADING, Some(version)),
            Self::Installing(version) => (own::UPDATING, own::INSTALLING, Some(version)),
            Self::Failed => (own::NOT_INSTALLED, own::REOPENING, None),
        }
    }
}

/// A small window of its own, where there is no other.
pub struct Card {
    stage: Stage,
}

/// The card, and whether Windows let it open.
type Opened = Task<anyhow::Result<WindowHandle<Card>>>;

impl Card {
    pub fn open(stage: Stage, cx: &mut App) -> (Entity<Self>, Opened) {
        let card = cx.new(|_| Self { stage });
        let bounds = Bounds::centered(None, size(px(300.), px(340.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let root = card.clone();
        let opened = cx.open_window(options, move |window, cx| {
            settings::follow(window, cx);
            // It goes when there is something to take its place.
            window.on_window_should_close(cx, |_, _| false);
            root
        });
        (card, opened)
    }

    /// As it looks at different times, for the gallery.
    #[cfg(any(debug_assertions, feature = "lab"))]
    pub fn all(cx: &mut App) -> [Entity<Self>; 4] {
        let next = Version::own();
        let stages = [
            Stage::Looking,
            Stage::Fetching(next, Some(60)),
            Stage::Installing(next),
            Stage::Failed,
        ];
        stages.map(|stage| cx.new(|_| Self { stage }))
    }

    fn turn(&mut self, stage: Stage, cx: &mut Context<Self>) {
        if self.stage != stage {
            self.stage = stage;
            cx.notify();
        }
    }
}

impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let (title, detail, version) = self.stage.words();
        let title = say(title, cx);
        let version = version.map(|version| version.to_string());
        let detail = fill(say(detail, cx), "version", &version.unwrap_or_default());
        // It is what the taskbar shows and what is read out.
        let both = SharedString::from(format!("{title} · {detail}"));
        window.set_window_title(&both);
        let bar = match self.stage {
            Stage::Looking | Stage::Failed => None,
            Stage::Fetching(_, percent) => Some(bar(look, percent, cx)),
            Stage::Installing(_) => Some(bar(look, None, cx)),
        };
        div()
            .id("update-card")
            .role(Role::Status)
            .aria_label(both)
            .size_full()
            .p(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .bg(look.surface)
            .text_color(look.fg)
            .font_family(fonts(cx).text.clone())
            .text_size(px(14.))
            .line_height(relative(1.5))
            .text_center()
            .child(img(people::mark(look).path()).size(px(72.)).mb(px(16.)))
            .child(
                div()
                    .font_family(fonts(cx).heading.clone())
                    .font_weight(FontWeight(610.))
                    .text_size(px(16.))
                    .child(title),
            )
            // The places of two lines and of the bar are kept, so that nothing jumps.
            .child(
                div()
                    .h(px(42.))
                    .text_color(look.muted)
                    .child(SharedString::from(detail)),
            )
            .child(div().mt(px(12.)).w(px(180.)).h(px(4.)).children(bar))
    }
}

/// How much is done, or that something is.
pub fn bar(look: &'static Look, percent: Option<u8>, cx: &App) -> AnyElement {
    let track = div()
        .id("progress")
        .role(Role::ProgressIndicator)
        .aria_label(say(own::UPDATE_PROGRESS, cx))
        .w_full()
        .h(px(4.))
        .rounded_full()
        .overflow_hidden()
        .bg(look.surface_2);
    let part = div().h_full().rounded_full().bg(look.accent);
    if let Some(percent) = percent {
        return track
            .aria_numeric_value(percent.into())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(100.)
            .child(part.w(relative(f32::from(percent) / 100.)))
            .into_any_element();
    }
    let part = part.w(relative(0.3));
    if cx.reduce_motion() {
        return track.child(part.ml(relative(0.35))).into_any_element();
    }
    let sweep = Animation::new(Duration::from_millis(1500)).repeat();
    let part = part.with_animation("sweep", sweep, |part, time| {
        part.ml(relative(time * 1.3 - 0.3))
    });
    track.child(part).into_any_element()
}

/// Shows the card, takes the window away and waits for the installer. The program ends with
/// this, and another one starts.
pub fn replace(
    desk: Rc<dyn Desk>,
    version: Version,
    running: Running,
    arrivals: Option<Task<mpsc::UnboundedReceiver<Arrival>>>,
    window: &mut Window,
    cx: &mut App,
) {
    let old = window.window_handle();
    let (card, opened) = Card::open(Stage::Installing(version), cx);
    cx.spawn(async move |cx| {
        let mut arrivals = match arrivals {
            Some(arrivals) => arrivals.await,
            None => mpsc::unbounded_channel().1,
        };
        match opened.await {
            Ok(_) => _ = old.update(cx, |_, window, _| window.remove_window()),
            // The old one stays then: without any window the program would end too early.
            Err(error) => log::warn!("the update card could not open: {error:#}"),
        }
        finish(&desk, &card, version, running, &mut arrivals, cx).await;
    })
    .detach();
}

/// Whatever reaches the program meanwhile waits. The version that comes next gets a link.
async fn finish(
    desk: &Rc<dyn Desk>,
    card: &Entity<Card>,
    version: Version,
    running: Running,
    arrivals: &mut mpsc::UnboundedReceiver<Arrival>,
    cx: &mut AsyncApp,
) {
    desk.end();
    card.update(cx, |card, cx| card.turn(Stage::Installing(version), cx));
    let executor = cx.background_executor().clone();
    let waiting = executor.spawn(async move { running.wait() });
    let done = match select(waiting, executor.timer(INSTALLING)).await {
        Either::Left((done, _)) => done,
        Either::Right(_) => false,
    };
    if !done {
        log::warn!("the update was not installed");
        card.update(cx, |card, cx| card.turn(Stage::Failed, cx));
        executor.timer(FAILED).await;
    }
    // A copy that starts from here on is not heard, and waits until this program has ended.
    arrivals.close();
    let mut link = None;
    while let Ok(arrival) = arrivals.try_recv() {
        if let Arrival::Link(newest) = arrival {
            link = Some(newest);
        }
    }
    desk.start_again(done, link);
    cx.update(|cx| desk.quit(cx));
}

/// What follows the card at the start.
pub enum Next {
    /// The window, and then this goes.
    Window(Option<WindowHandle<Card>>),
    /// Another version, which starts by itself.
    Nothing,
}

/// The program was simply started: nobody is in a call yet and nothing is open. So a newer
/// version comes first, if there is one soon. Consent is what Windows asks for. Whatever
/// reaches the program meanwhile ends the wait, and is handed on by `tell`.
pub async fn at_the_start(
    updater: Updater,
    runtime: Handle,
    desk: Rc<dyn Desk>,
    arrivals: &mut mpsc::UnboundedReceiver<Arrival>,
    tell: &mpsc::UnboundedSender<Arrival>,
    cx: &mut AsyncApp,
) -> Next {
    let (card, opened) = cx.update(|cx| Card::open(Stage::Looking, cx));
    let window = match opened.await {
        Ok(window) => window,
        Err(error) => {
            log::warn!("the update card could not open: {error:#}");
            return Next::Window(None);
        }
    };
    let waiting = {
        let ready = until_ready(&updater, &card, cx.clone());
        let arrival = arrivals.recv();
        match select(std::pin::pin!(ready), std::pin::pin!(arrival)).await {
            Either::Left((ready, _)) => ready,
            Either::Right((arrival, _)) => {
                if let Some(arrival) = arrival {
                    let _ = tell.send(arrival);
                }
                false
            }
        }
    };
    if !waiting {
        return Next::Window(Some(window));
    }
    let taking = updater.clone();
    let taken = runtime.spawn(async move { taking.take().await });
    let Some(waiting) = taken.await.ok().flatten() else {
        return Next::Window(Some(window));
    };
    let version = waiting.version;
    card.update(cx, |card, cx| card.turn(Stage::Installing(version), cx));
    let began = window.update(cx, |_, window, cx| desk.install(&waiting, window, cx));
    let began = match began {
        Ok(began) => began.await,
        Err(_) => Began::Failed,
    };
    match began {
        Began::Yes(running) => {
            finish(&desk, &card, version, running, arrivals, cx).await;
            Next::Nothing
        }
        refused => {
            updater.not_installed(matches!(refused, Began::Failed));
            Next::Window(Some(window))
        }
    }
}

/// Whether there is an update to install before anything else.
async fn until_ready(updater: &Updater, card: &Entity<Card>, mut cx: AsyncApp) -> bool {
    let executor = cx.background_executor().clone();
    let mut states = updater.states();
    let mut late = executor.timer(LOOKING);
    let mut is_fetching = false;
    loop {
        let State {
            phase,
            version,
            looked,
            ..
        } = states.borrow_and_update().clone();
        match (phase, version) {
            (Phase::Ready, _) => return true,
            (Phase::Downloading { percent }, Some(version)) => {
                if !is_fetching {
                    is_fetching = true;
                    late = executor.timer(FETCHING);
                }
                card.update(&mut cx, |card, cx| {
                    card.turn(Stage::Fetching(version, percent), cx);
                });
            }
            _ if looked => return false,
            _ => {}
        }
        match select(std::pin::pin!(states.changed()), &mut late).await {
            Either::Left((Ok(()), _)) => {}
            _ => return false,
        }
    }
}

/// What an installed copy asks Windows for.
pub fn begin(waiting: &Waiting, window: &Window, cx: &App) -> Task<Began> {
    let waiting = waiting.clone();
    let handle = voxly_platform::window::Handle::of(window);
    // Windows asks the member meanwhile, and this window goes on.
    cx.background_spawn(async move {
        let version = waiting.version.to_string();
        let arguments = [
            crate::arguments::INSTALL.as_ref(),
            version.as_ref(),
            waiting.file.as_os_str(),
        ];
        match setup::ask_administrator(handle, &arguments) {
            Ok(Some(running)) => Began::Yes(running),
            Ok(None) => Began::Refused,
            Err(error) => {
                log::warn!("the installer did not start: {error}");
                Began::Failed
            }
        }
    })
}

#[cfg(all(test, debug_assertions))]
mod tests;
