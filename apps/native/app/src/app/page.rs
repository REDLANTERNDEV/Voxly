//! How the window is laid out, and the area in its middle.

use gpui::{
    AnyElement, Context, FontWeight, MouseButton, NavigationDirection, Role, SharedString, Window,
    div, linear_color_stop, linear_gradient, prelude::*, px,
};
use voxly_contract::rooms::{RoomKind, RoomSummary};

use super::{GAP, Voxly, rail::next_second};
use crate::{
    parts::{
        buttons::{Button, Tone},
        loading,
    },
    settings::{fonts, look, say},
    web::{icons, look::MEMBERBAR, words},
    words::{self as own, Word},
};

impl Voxly {
    /// The web's wide layout: the two rails above the dock, the page, and the members.
    pub(super) fn shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.count_calls(cx);
        let look = look(cx);
        let in_call = self.workspace.room();
        let in_call = in_call.is_some_and(|room| self.workspace.joined() == Some(&room.id));
        let rails = div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(GAP))
            .child(self.workspace_rail(window, cx))
            .child(self.channel_rail(window, cx));
        let left = div()
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(rails)
            .child(self.dock(window, cx));
        // Who is in the Server comes here. A voice channel takes its room.
        let room = self.workspace.room();
        let is_voice = room.is_some_and(|room| room.kind != RoomKind::Text);
        let members = (!is_voice).then(|| {
            div()
                .flex_none()
                .w(px(MEMBERBAR))
                .h_full()
                .rounded(px(10.))
                .border_1()
                .border_color(look.panel_separator)
                .bg(linear_gradient(
                    160.,
                    linear_color_stop(look.surface_warm, 0.),
                    linear_color_stop(look.surface, 0.3),
                ))
        });
        let turn = |back| {
            cx.listener(move |this: &mut Self, _: &gpui::MouseDownEvent, _, cx| {
                this.turn(back, cx);
            })
        };
        div()
            .size_full()
            .p(px(10.))
            .flex()
            .gap(px(GAP))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), turn(true))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                turn(false),
            )
            .child(left)
            .child(self.page(in_call, cx))
            .children(members)
            .into_any_element()
    }

    /// A Call's length changes by itself, once a second and only while one is shown.
    fn count_calls(&mut self, cx: &mut Context<Self>) {
        if self.second.is_some() {
            return;
        }
        let rooms = self.workspace.channels();
        let rooms = rooms.into_iter().flat_map(|channels| &channels.rooms);
        let starts = rooms.filter_map(|room| self.workspace.call_start(&room.id));
        self.second = next_second(starts).map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this, cx| {
                    this.second = None;
                    cx.notify();
                });
            })
        });
    }

    fn page(&self, in_call: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let room = self.workspace.room();
        let body = if in_call {
            self.stage(cx)
        } else if let Some(room) = room {
            self.seen_from_outside(room, cx)
        } else if self.workspace.is_loaded() && self.workspace.servers().is_empty() {
            self.nothing(&[words::PROFILE_NO_SERVERS, own::NO_SERVERS_HELP], cx)
        } else if self.workspace.channels().is_some() {
            self.nothing(&[own::NO_CHANNELS], cx)
        } else if self.workspace.is_late() {
            self.nothing(&[own::LISTS_LATE], cx)
        } else {
            let label = say(words::COMMON_LOADING, cx);
            div()
                .flex_1()
                .child(loading::messages(look, label, cx))
                .into_any_element()
        };
        let line = self.line(look, cx);
        let line = line.map(|line| div().px(px(16.)).py(px(8.)).child(line));
        let stats = self.stats.as_ref();
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .overflow_hidden()
            .border_1()
            .border_color(look.panel_separator)
            .bg(linear_gradient(
                160.,
                linear_color_stop(look.surface_warm, 0.),
                linear_color_stop(look.surface, 0.22),
            ))
            .children(room.map(|room| self.header(room, in_call, cx)))
            .child(body)
            .children(line)
            .children(stats.map(|stats| self.numbers(stats, cx)))
            .into_any_element()
    }

    fn header(&self, room: &RoomSummary, in_call: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let glyph = if room.kind == RoomKind::Text {
            icons::HASH
        } else {
            icons::SPEAKER
        };
        let name = SharedString::from(room.name.clone());
        div()
            .flex_none()
            .h(px(58.))
            .px(px(18.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_b_1()
            .border_color(look.border)
            .bg(linear_gradient(
                180.,
                linear_color_stop(look.surface_warm, 0.),
                linear_color_stop(look.surface, 1.),
            ))
            .child(
                div()
                    .flex_none()
                    .size(px(34.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(look.border)
                    .bg(look.surface_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph.draw(17., look.fg)),
            )
            .child(
                div()
                    .id("channel-name")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(name.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(17.))
                    .line_height(px(25.5))
                    .font_weight(FontWeight::BOLD)
                    .child(name),
            )
            .when(in_call, |header| {
                header.child(Button::new(
                    look,
                    "numbers",
                    say(own::NUMBERS, cx),
                    Tone::Ghost,
                    cx.listener(|this, _, _, cx| this.toggle_stats(cx)),
                ))
            })
            .into_any_element()
    }

    /// A channel the member looks at from outside. Messages are not here yet.
    fn seen_from_outside(&self, room: &RoomSummary, cx: &mut Context<Self>) -> AnyElement {
        if room.kind == RoomKind::Text {
            return self.nothing(&[own::MESSAGES_LATER], cx);
        }
        let id = room.id.clone();
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .child(
                Button::new(
                    look(cx),
                    "join",
                    say(words::ROOM_JOIN_CURRENT_VOICE, cx),
                    Tone::Primary,
                    cx.listener(move |this, _, window, cx| this.open_channel(&id, window, cx)),
                )
                .disabled(!self.workspace.can_enter(&room.id))
                .icon(icons::SPEAKER),
            )
            .into_any_element()
    }

    /// Why the page is empty: a title when there is more to say.
    fn nothing(&self, lines: &[Word], cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let last = lines.len() - 1;
        div()
            .flex_1()
            .p(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .text_center()
            .children(lines.iter().enumerate().map(|(index, line)| {
                let text = say(*line, cx);
                div()
                    .id(("nothing", index))
                    .role(Role::Label)
                    .aria_label(text)
                    .max_w(px(440.))
                    .child(text)
                    .map(|line| {
                        if index < last {
                            line.font_family(fonts(cx).heading.clone())
                                .text_size(px(20.))
                                .font_weight(FontWeight(610.))
                        } else {
                            line.text_color(look.muted)
                        }
                    })
            }))
            .into_any_element()
    }
}
