//! What reaches the window from the computer around it: closing, quitting, the icon beside
//! the clock, links from a browser, and whether anybody can see it.

use std::rc::Rc;

use gpui::{App, Context, Window};
use tokio::sync::mpsc;
use voxly_client::link::OpenLink;
use voxly_platform::tray::Labels;

use crate::{
    desk::{Arrival, Desk},
    entry::{Entry, Outcome},
    parts::{buttons::Tone, dialogs::Question, layers},
    settings::{self, say},
    web::words,
    words::{self as own, Word},
};

use super::Voxly;

const QUIT: &str = "quit-question";

/// The rows beside the clock, in the member's language.
pub fn labels(cx: &App) -> Labels {
    let say = |word: Word| say(word, cx).to_owned();
    Labels {
        name: voxly_platform::identity::NAME.into(),
        show: say(own::SHOW_WINDOW),
        home: say(words::DESKTOP_SETTINGS_HOME),
        update: say(own::CHECK_FOR_UPDATES),
        quit: say(own::QUIT),
    }
}

impl Voxly {
    pub(super) fn watch_surroundings(
        mut arrivals: mpsc::UnboundedReceiver<Arrival>,
        desk: &Rc<dyn Desk>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        cx.spawn_in(window, async move |this, cx| {
            while let Some(arrival) = arrivals.recv().await {
                let _ = this.update_in(cx, |this, window, cx| this.arrive(arrival, window, cx));
            }
        })
        .detach();

        settings::observe(window, cx, {
            let desk = desk.clone();
            move |cx| desk.label(labels(cx))
        });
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
        if layers::is_open(&QUIT.into(), window, cx) {
            if !layers::is_topmost(&QUIT.into(), window, cx) {
                // The connection was lost since, which covered it.
                layers::close(&QUIT.into(), window, cx);
                self.show_connection(window, cx);
                self.ask_to_quit(window, cx);
            }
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

    fn ask_to_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut ends = self.what_would_end();
        if self.has_unsaved_nicknames(cx) {
            ends.push(own::QUIT_UNSAVED);
        }
        let desk = self.desk.clone();
        let question = Question {
            title: own::QUIT_TITLE.into(),
            copy: (move |cx: &App| {
                let ends = ends.iter().map(|word| say(*word, cx));
                let all: Vec<_> = ends.chain([say(own::QUIT_HELP, cx)]).collect();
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

    /// What counts as an active call (ADR-0022). A test of the microphone belongs here too,
    /// once there is one.
    fn what_would_end(&self) -> Vec<Word> {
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
    fn end(&mut self, cx: &mut Context<Self>) {
        self.entry.update(cx, |entry, _| entry.end());
        self.workspace.settle();
        self.links.settle();
        self.desk.end();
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
                self.go_home(window, cx);
                self.entry
                    .update(cx, |entry, cx| entry.say_about_updates(cx));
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
        if self.entry.read(cx).is_signing_in() || is_open && !self.looking_around {
            return;
        }
        if !self.looking_around {
            self.go_home(window, cx);
        }
        self.entry
            .update(cx, |entry, cx| entry.follow(text, window, cx));
    }
}
