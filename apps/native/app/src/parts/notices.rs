//! Notifications inside the window. An id names one condition: when it happens again its
//! card is counted up and moves to the top, instead of a second one appearing.

use std::{rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt, App, Context, ElementId, FocusHandle, FontWeight, Role, Task, Window,
    div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};

use super::{Control, Focus};
use crate::{
    look::{Colour, Icon, Look},
    settings::{fonts, look, say},
    web::{icons, words},
    words::{Word, fill},
};

const LEAVING: Duration = Duration::from_millis(180);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Danger,
    Warning,
    Success,
    Neutral,
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
pub struct Notice {
    pub id: &'static str,
    pub tone: Tone,
    pub title: Word,
    pub message: Word,
    /// Without it the card stays until the member closes it.
    pub lasts: Option<Duration>,
    pub action: Option<(Word, Act)>,
}

struct Card {
    notice: Notice,
    times: u32,
    /// Another number each time its clock starts, so the line at the bottom starts too.
    run: usize,
    left: Duration,
    clock: Option<Clock>,
    leaving: bool,
    hovered: bool,
    focus: FocusHandle,
}

struct Clock {
    started: std::time::Instant,
    _end: Task<()>,
}

/// The newest first.
#[derive(Default)]
pub struct Notices {
    cards: Vec<Card>,
}

impl Notices {
    pub fn push(&mut self, notice: Notice, cx: &mut Context<Self>) {
        let known = self.find(notice.id).map(|index| self.cards.remove(index));
        let mut card = Card {
            left: notice.lasts.unwrap_or_default(),
            notice,
            times: known.as_ref().map_or(1, |card| card.times + 1),
            run: known.as_ref().map_or(0, |card| card.run + 1),
            clock: None,
            leaving: false,
            hovered: known.as_ref().is_some_and(|card| card.hovered),
            focus: known.map_or_else(|| cx.focus_handle(), |card| card.focus),
        };
        if !card.hovered {
            card.start(cx);
        }
        self.cards.insert(0, card);
        cx.notify();
    }

    /// Lets the card go, unless it has happened again by the time it is gone.
    pub fn dismiss(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let Some(card) = self.card(id).filter(|card| !card.leaving) else {
            return;
        };
        card.stop(cx);
        card.leaving = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LEAVING).await;
            let _ = this.update(cx, |this, cx| {
                this.cards
                    .retain(|card| card.notice.id != id || !card.leaving);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn find(&self, id: &str) -> Option<usize> {
        self.cards.iter().position(|card| card.notice.id == id)
    }

    fn card(&mut self, id: &str) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.notice.id == id)
    }
}

impl Card {
    fn start(&mut self, cx: &mut Context<Notices>) {
        if self.notice.lasts.is_none() || self.leaving || self.clock.is_some() {
            return;
        }
        let (id, left) = (self.notice.id, self.left);
        self.run += 1;
        self.clock = Some(Clock {
            started: cx.background_executor().now(),
            _end: cx.spawn(async move |this, cx| {
                cx.background_executor().timer(left).await;
                let _ = this.update(cx, |this, cx| this.dismiss(id, cx));
            }),
        });
    }

    /// Someone reading it, or on its button, is not hurried.
    fn stop(&mut self, cx: &App) {
        if let Some(clock) = self.clock.take() {
            let ran = cx.background_executor().now() - clock.started;
            self.left = self.left.saturating_sub(ran);
        }
    }
}

impl Render for Notices {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for card in &mut self.cards {
            if card.hovered || card.focus.contains_focused(window, cx) {
                card.stop(cx);
            } else {
                card.start(cx);
            }
        }
        let look = look(cx);
        let cards: Vec<_> = (self.cards.iter())
            .map(|card| card.draw(look, window, cx))
            .collect();
        div()
            .id("notices")
            .role(Role::Region)
            .aria_label(say(words::NOTIFICATION_REGION, cx))
            .w(px(380.))
            .flex()
            .flex_col()
            .gap(px(9.))
            .children(cards)
    }
}

impl Card {
    fn draw(
        &self,
        look: &'static Look,
        window: &mut Window,
        cx: &mut Context<Notices>,
    ) -> impl IntoElement + use<> {
        let notice = &self.notice;
        let id = notice.id;
        let (tone, mark, mark_border, icon) = tone(look, notice.tone);
        let (title, message) = (say(notice.title, cx), say(notice.message, cx));
        let role = match notice.tone {
            Tone::Danger => Role::Alert,
            _ => Role::Status,
        };
        let close = Control {
            look,
            id: format!("{id}-close").into(),
            role: Role::Button,
            name: say(words::NOTIFICATION_DISMISS, cx).into(),
            radius: 8.,
            border: 0.,
            disabled: false,
            focus: Focus::Outline,
            handle: None,
        }
        .build(window, cx)
        .group("close")
        .size(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .hover(|style| style.bg(look.notice_close_hover))
        .on_click(cx.listener(move |this, _, _, cx| this.dismiss(id, cx)))
        .child(
            (icons::CLOSE.draw(16., look.notice_close)).group_hover("close", |style| {
                style.text_color(look.notice_close_hover_text)
            }),
        );
        let action = notice.action.clone().map(|(word, act)| {
            Control {
                look,
                id: format!("{id}-action").into(),
                role: Role::Button,
                name: say(word, cx).into(),
                radius: 2.,
                border: 0.,
                disabled: false,
                focus: Focus::Outline,
                handle: None,
            }
            .build(window, cx)
            .self_start()
            .mt(px(5.))
            .text_size(px(11.))
            .font_weight(FontWeight::BOLD)
            .text_color(tone)
            .on_click(cx.listener(move |this, _, window, cx| {
                act(window, cx);
                this.dismiss(id, cx);
            }))
            .child(say(word, cx))
        });
        let times = (self.times > 1).then(|| {
            div()
                .id("times")
                .role(Role::Label)
                .aria_label(fill(
                    say(words::NOTIFICATION_OCCURRENCES, cx),
                    "count",
                    &self.times.to_string(),
                ))
                .flex_none()
                .min_w(px(25.))
                .px(px(7.))
                .py(px(2.))
                .flex()
                .justify_center()
                .rounded_full()
                .bg(tone)
                .font_family(fonts(cx).code.clone())
                .font_weight(FontWeight(800.))
                .text_size(px(10.))
                .line_height(px(15.))
                .text_color(look.notice_count_text)
                .child(format!("×{}", self.times))
        });
        let card = div()
            .id(id)
            .role(role)
            .aria_label(format!("{title}. {message}"))
            .track_focus(&self.focus)
            .relative()
            .flex()
            .gap(px(10.))
            .pl(px(12.))
            .pr(px(11.))
            .py(px(12.))
            .rounded(px(7.))
            .border_1()
            .border_color(look.notice_border)
            .bg(linear_gradient(
                160.,
                linear_color_stop(look.surface_warm, 0.),
                linear_color_stop(look.surface, 1.),
            ))
            .shadow(vec![look.shadow.into()])
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if let Some(card) = this.card(id) {
                    card.hovered = *hovered;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(10.))
                    .bottom(px(10.))
                    .w(px(3.))
                    .rounded_full()
                    .bg(tone),
            )
            .child(
                div()
                    .flex_none()
                    .size(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(mark_border)
                    .bg(mark)
                    .child(icon.draw(16., tone)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pt(px(1.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .text_size(px(13.))
                            .line_height(px(19.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(look.fg)
                            .child(title)
                            .children(times),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.8))
                            .text_color(look.notice_message)
                            .child(message),
                    )
                    .children(action),
            )
            .child(close)
            .children(self.time_left(tone));
        self.moving(card)
    }

    /// The line along the bottom that runs out with the time.
    fn time_left(&self, tone: Colour) -> Option<gpui::AnyElement> {
        let whole = self.notice.lasts?;
        let part = self.left.as_secs_f32() / whole.as_secs_f32().max(0.001);
        let line = div().absolute().left_0().bottom_0().h(px(2.)).bg(tone);
        Some(if self.clock.is_some() {
            let run = Animation::new(self.left).with_max_fps(30.);
            line.with_animation(("time", self.run), run, move |line, time| {
                line.w(relative(part * (1. - time)))
            })
            .into_any_element()
        } else {
            line.w(relative(part)).into_any_element()
        })
    }

    /// Comes in from the right, goes out the same way, and shakes when counted up.
    fn moving(&self, card: gpui::Stateful<gpui::Div>) -> impl IntoElement + use<> {
        let (what, long): (_, _) = match (self.leaving, self.times) {
            (true, _) => ("leave", LEAVING),
            (_, 1) => ("enter", Duration::from_millis(340)),
            _ => ("again", Duration::from_millis(190)),
        };
        let id = ElementId::from((what, self.times as usize));
        let run = Animation::new(long).with_easing(gpui::ease_out_quint());
        card.with_animation(id, run, move |card, time| match what {
            "leave" => card.left(px(20. * time)).opacity(1. - time),
            "enter" => card
                .left(px(16. * (1. - time)))
                .top(px(-8. * (1. - time)))
                .opacity(time),
            _ => card.left(px(-5. * (time * std::f32::consts::PI).sin())),
        })
    }
}

/// The colour, the mark's fill and border, and the mark.
fn tone(look: &Look, tone: Tone) -> (Colour, Colour, Colour, Icon) {
    match tone {
        Tone::Danger => (
            look.notice_danger,
            look.notice_danger_mark,
            look.notice_danger_mark_border,
            icons::NOTICE_DANGER,
        ),
        Tone::Warning => (
            look.notice_warning,
            look.notice_warning_mark,
            look.notice_warning_mark_border,
            icons::NOTICE_WARNING,
        ),
        Tone::Success => (
            look.notice_success,
            look.notice_success_mark,
            look.notice_success_mark_border,
            icons::NOTICE_SUCCESS,
        ),
        Tone::Neutral => (
            look.notice_neutral,
            look.notice_neutral_mark,
            look.notice_neutral_mark_border,
            icons::NOTICE_NEUTRAL,
        ),
    }
}
