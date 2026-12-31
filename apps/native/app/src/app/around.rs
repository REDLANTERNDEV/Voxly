//! What reaches the window from the computer around it: closing, quitting, the icon beside
//! the clock, links from a browser, and whether anybody can see it.

use std::{pin::pin, rc::Rc};

use futures_util::future::{Either, select};
use gpui::{App, Context, Entity, Task, Window};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};
use voxly_client::{ClientCommand, link::OpenLink};
use voxly_platform::tray::Labels;

use crate::{
    desk::{Arrival, Desk},
    entry::{Entry, LAST_WORDS, Outcome},
    parts::{buttons::Tone, dialogs::Question, layers},
    settings::{self, say},
    update::Updates,
    web::words,
    words::{self as own, Word},
};

use super::Voxly;

const QUIT: &str = "quit-question";

/// The rows beside the clock, in the member's language.
pub fn labels(has_update: bool, cx: &App) -> Labels {
    let say = |word: Word| say(word, cx).to_owned();
    Labels {
        name: voxly_platform::identity::NAME.into(),
        show: say(own::SHOW_WINDOW),
        home: say(words::DESKTOP_SETTINGS_HOME),
        update: say(if has_update {
            own::UPDATE_INSTALL
        } else {
            own::CHECK_FOR_UPDATES
        }),
        quit: say(own::QUIT),
    }
}

/// Hears what reaches the program, for as long as the window is there.
pub(super) struct Hearing {
    stop: oneshot::Sender<()>,
    arrivals: Task<mpsc::UnboundedReceiver<Arrival>>,
}

impl Hearing {
    /// What arrives from here on is for somebody else to hear.
    pub(super) fn hand_over(self) -> Task<mpsc::UnboundedReceiver<Arrival>> {
        let _ = self.stop.send(());
        self.arrivals
    }
}

impl Voxly {
    pub(super) fn watch_surroundings(
        mut arrivals: mpsc::UnboundedReceiver<Arrival>,
        desk: &Rc<dyn Desk>,
        updates: &Entity<Updates>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Hearing {
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let may_close = this.update(cx, |this, cx| this.closing(window, cx));
            may_close.unwrap_or(true)
        });
        cx.on_app_quit(|this, cx| {
            this.end(cx);
            std::future::ready(())
        })
        .detach();
        let (stop, mut stopped) = oneshot::channel();
        let hearing = cx.spawn_in(window, async move |this, cx| {
            loop {
                let arrival = match select(pin!(arrivals.recv()), &mut stopped).await {
                    Either::Left((arrival, _)) => arrival,
                    Either::Right(_) => None,
                };
                let Some(arrival) = arrival else {
                    return arrivals;
                };
                let _ = this.update_in(cx, |this, window, cx| this.arrive(arrival, window, cx));
            }
        });

        settings::observe(window, cx, {
            let (desk, updates) = (desk.clone(), updates.clone());
            move |cx| desk.label(labels(updates.read(cx).is_ready(), cx))
        });
        let mut was_ready = false;
        cx.observe(updates, move |this, updates, cx| {
            let is_ready = updates.read(cx).is_ready();
            if std::mem::replace(&mut was_ready, is_ready) != is_ready {
                this.desk.label(labels(is_ready, cx));
            }
            cx.notify();
        })
        .detach();
        cx.observe_window_bounds(window, |this, window, cx| {
            this.placement.moved(|this| &mut this.placement, window, cx);
        })
        .detach();
        // A monitor that goes takes no window with it, not even a hidden one.
        let handle = window.window_handle();
        let displays = cx.observe_displays({
            let desk = desk.clone();
            // At once: what is put off here waits for the next thing the window does.
            move |_, cx| {
                let _ = handle.update(cx, |_, window, cx| desk.bring_into_reach(window, cx));
            }
        });
        displays.detach();
        let this = cx.weak_entity();
        let visibility = window.observe_window_visibility(move |visibility, window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.visibility_changed(visibility.is_visible(), window, cx);
            });
        });
        visibility.detach();
        Hearing {
            stop,
            arrivals: hearing,
        }
    }

    /// While nobody can see the window, pictures are not even made ready for it. Calls and
    /// messages go on.
    fn visibility_changed(&mut self, seen: bool, window: &mut Window, cx: &mut Context<Self>) {
        for screen in self.screens.values() {
            screen.video.show(seen);
        }
        if seen {
            let viewed: Vec<_> = self.screens.keys().cloned().collect();
            for viewed in viewed {
                self.show_picture(&viewed, window);
            }
            // Windows alone decides where a minimized one comes back.
            self.desk.bring_into_reach(window, cx);
            cx.notify();
        }
    }

    /// The member closes the window. Whether it goes, and the program with it.
    fn closing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.placement.keep(window, cx);
        if self.desk.keeps_hidden() && !settings::choices(cx).quit_on_close {
            self.close_sound_and_shortcuts(window, cx);
            self.desk.hide(window, cx);
            return false;
        }
        let may_quit = self.may_quit(window, cx);
        if may_quit {
            self.end(cx);
        }
        may_quit
    }

    /// Asks first when something would be lost, where the member can see it.
    pub(super) fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.placement.keep(window, cx);
        if self.may_quit(window, cx) {
            self.desk.quit(cx);
        } else {
            self.desk.show(window, cx);
        }
    }

    /// One question at a time. Asked again meanwhile, it stays the same one.
    fn may_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_asked(QUIT, window, cx) {
            return false;
        }
        if !self.may_leave_nicknames(cx) {
            return false;
        }
        if !self.what_would_end().is_empty() {
            self.ask_to_quit(window, cx);
            return false;
        }
        if !self.has_unsaved_nicknames(cx) {
            return true;
        }
        if !self.looking_around {
            self.go_home(window, cx);
        }
        self.entry.update(cx, |entry, cx| {
            let quit = |_: &mut Entry, _: &mut Window, cx: &mut Context<Entry>| {
                cx.emit(Outcome::Quit);
            };
            entry.ask_about_unsaved("quit-unsaved", quit, window, cx);
        });
        false
    }

    /// Whether this question is there to be answered. A lost connection may have covered it
    /// since: then it goes, for whoever asks to ask it again on top.
    pub(super) fn is_asked(
        &mut self,
        question: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let question = question.into();
        if layers::is_topmost(&question, window, cx) {
            return true;
        }
        if layers::is_open(&question, window, cx) {
            layers::close(&question, window, cx);
            self.show_connection(window, cx);
        }
        false
    }

    fn ask_to_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut ends = self.what_would_be_lost(cx);
        if self.would_end_a_call() {
            ends.push(own::QUIT_HELP);
        }
        let desk = self.desk.clone();
        let question = Question {
            title: own::QUIT_TITLE.into(),
            copy: (move |cx: &App| {
                let all: Vec<_> = ends.iter().map(|word| say(*word, cx)).collect();
                all.join(" ").into()
            })
            .into(),
            confirm: own::QUIT_CONFIRM.into(),
            tone: Tone::Danger,
            typed: None,
            act: Rc::new(move |_, cx| desk.quit(cx)),
        };
        question
            .dialog(QUIT, window, cx)
            .otherwise(&self.home)
            .open(window, cx);
    }

    /// For a question before the program ends.
    pub(super) fn what_would_be_lost(&self, cx: &App) -> Vec<Word> {
        let mut ends = self.what_would_end();
        if self.has_unsaved_nicknames(cx) {
            ends.push(own::QUIT_UNSAVED);
        }
        ends
    }

    /// What counts as an active call (ADR-0022).
    pub(super) fn would_end_a_call(&self) -> bool {
        !self.what_a_call_is().is_empty()
    }

    /// The active call, and a test of the microphone with it.
    pub(super) fn what_would_end(&self) -> Vec<Word> {
        let mut ends = self.what_a_call_is();
        if self.sound.is_testing() {
            ends.push(own::QUIT_TESTING);
        }
        ends
    }

    fn what_a_call_is(&self) -> Vec<Word> {
        let mut ends = Vec::new();
        if self.workspace.joined().is_some() {
            ends.push(own::QUIT_IN_CALL);
        }
        if self.workspace.is_entering() {
            ends.push(own::QUIT_JOINING);
        }
        if self.sharing.is_some() {
            ends.push(own::QUIT_SHARING);
        }
        ends
    }

    /// The program ends. This may be said twice.
    pub(super) fn end(&mut self, cx: &mut Context<Self>) {
        self.entry.update(cx, |entry, _| entry.end());
        self.end_client();
        self.workspace.settle();
        self.sound.settings.settle();
        self.links.settle();
        self.desk.end();
    }

    /// Otherwise the server would hold the member's place in the call, and nobody is left to
    /// say goodbye. It waits for that, but not for long.
    fn end_client(&mut self) {
        let Some(commands) = self.commands.take() else {
            return;
        };
        let (tell, ended) = oneshot::channel();
        let _ = commands.send(ClientCommand::Finish(tell));
        let _ = self
            .runtime
            .block_on(async { timeout(LAST_WORDS, ended).await });
    }

    fn arrive(&mut self, arrival: Arrival, window: &mut Window, cx: &mut Context<Self>) {
        match arrival {
            Arrival::Show => self.desk.show(window, cx),
            Arrival::Home => {
                self.desk.show(window, cx);
                self.go_home(window, cx);
            }
            Arrival::Update => {
                self.desk.show(window, cx);
                self.show_update(window, cx);
            }
            Arrival::Quit => self.quit(window, cx),
            Arrival::Link(link) => self.open_link(&link, window, cx),
        }
    }

    /// Any page can open one, and any program can hand one over.
    fn open_link(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        // It reads the link itself, and says what is wrong with it.
        if self.links.deliver(text) {
            return;
        }
        let Some(link) = OpenLink::read(text) else {
            return log::info!("a link that Voxly does not know was not opened");
        };
        // This program no longer borrows the links, so it was meant for the other.
        if self.links.pass_on(text) {
            return;
        }
        self.desk.show(window, cx);
        let is_open = self.open.as_ref() == Some(&link.address);
        if self.entry.read(cx).is_signing_in() {
            return;
        }
        if is_open {
            self.ask_about_link(link.launch);
            if !self.looking_around {
                return;
            }
        }
        if !self.looking_around {
            self.go_home(window, cx);
        }
        self.entry
            .update(cx, |entry, cx| entry.follow(text, window, cx));
    }

    /// Whoever is signed in needs no link to sign in with, but it may carry an Invite.
    pub(super) fn ask_about_link(&self, launch: Option<String>) {
        if let Some(launch) = launch {
            self.send(ClientCommand::AskAboutLink(launch));
        }
    }
}
