//! An update in the window that is open: that there is one, and the question before it.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Role, SharedString, Window, div, prelude::*, px};

use super::{Voxly, around};
use crate::{
    parts::{Control, Focus, buttons::Tone, dialogs::Question},
    settings::{look, say},
    update::{self, Began},
    web::icons,
    words as own,
};

/// The question before one is installed.
const UPDATE: &str = "update-question";

impl Voxly {
    /// For the dock, while there is something to say.
    pub(super) fn update_notice(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let updates = self.updates.read(cx);
        let text = SharedString::from(say(updates.notice()?.0, cx));
        let disabled = updates.is_installing();
        let look = look(cx);
        let line = Control {
            look,
            id: "update".into(),
            role: Role::Button,
            name: text.clone(),
            radius: 6.,
            border: 0.,
            disabled,
            focus: Focus::Outline,
            handle: None,
        };
        let line = line
            .build(window, cx)
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(5.))
            .text_size(px(12.))
            .text_color(look.fg_2)
            .when(!disabled, |line| {
                line.on_click(cx.listener(|this, _, window, cx| this.show_update(window, cx)))
            })
            .child(icons::REFRESH.draw(14., look.fg_2))
            .child(div().min_w_0().truncate().child(text));
        Some(line.into_any_element())
    }

    /// What there is to do about it: the question when it is here, and otherwise Home.
    pub(super) fn show_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.updates.read(cx).is_ready() {
            return self.ask_to_update(window, cx);
        }
        let notice = self.updates.read(cx).notice();
        let is_known = notice.is_some_and(|(_, wrong)| !wrong);
        self.go_home(window, cx);
        if !is_known {
            self.entry
                .update(cx, |entry, cx| entry.look_for_updates(cx));
        }
    }

    /// Always one question, which also names what would be lost.
    pub(super) fn ask_to_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_asked(UPDATE, window, cx) || !self.may_leave_nicknames(cx) {
            return;
        }
        let mut lost = self.what_would_be_lost(cx);
        if !self.what_would_end().is_empty() {
            lost.push(own::UPDATE_ENDS);
        }
        lost.push(own::UPDATE_HELP);
        let title = self.updates.clone();
        let this = cx.weak_entity();
        let question = Question {
            title: (move |cx: &App| {
                let title = title.read(cx).with_version(say(own::UPDATE_TITLE, cx));
                title.into()
            })
            .into(),
            copy: (move |cx: &App| {
                let all: Vec<_> = lost.iter().map(|word| say(*word, cx)).collect();
                all.join(" ").into()
            })
            .into(),
            confirm: own::UPDATE_INSTALL.into(),
            tone: Tone::Primary,
            typed: None,
            act: Rc::new(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.install_update(window, cx));
            }),
        };
        question
            .dialog(UPDATE, window, cx)
            .otherwise(&self.home)
            .open(window, cx);
    }

    /// Nothing ends before Windows has the member's consent and the installer runs.
    fn install_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let taking = self.updates.update(cx, |updates, _| updates.take());
        let Some(taking) = taking else { return };
        cx.spawn_in(window, async move |this, cx| {
            // What waited may have been changed since. Home and the dock say so.
            let Some(waiting) = taking.await.ok().flatten() else {
                return;
            };
            let began = this.update_in(cx, |this, window, cx| {
                this.desk.install(&waiting, window, cx)
            });
            let Ok(began) = began else { return };
            let began = began.await;
            let _ = this.update_in(cx, |this, window, cx| match began {
                Began::Yes(running) => {
                    this.placement.keep(window, cx);
                    this.end(cx);
                    this.close(window, cx);
                    let arrivals = this.surroundings.take().map(around::Hearing::hand_over);
                    let desk = this.desk.clone();
                    update::replace(desk, waiting.version, running, arrivals, window, cx);
                }
                Began::Refused => this.updates.read(cx).not_installed(false),
                Began::Failed => {
                    this.updates.read(cx).not_installed(true);
                    // The dock has no room to say why.
                    this.go_home(window, cx);
                }
            });
        })
        .detach();
    }
}
