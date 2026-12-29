//! Below the rails: the call, how the connection is, and who is signed in.

use gpui::{
    AnyElement, Context, FontWeight, Role, SharedString, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use voxly_client::{ClientCommand, health::Socket};

use super::Voxly;
use crate::{
    parts::{
        Control, Focus,
        buttons::{IconButton, State},
        people::{Avatar, Whose},
        tip::Tip,
    },
    settings::{look, say},
    web::{icons, look::SIDEBAR, words},
    words::{self as own, fill},
};

impl Voxly {
    pub(super) fn dock(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let socket = self.workspace.connection().socket;
        let is_lost = matches!(socket, Socket::Lost | Socket::Silent);
        let status = is_lost.then(|| {
            let text = say(words::CONNECTION_RECONNECTING, cx);
            div()
                .id("connection")
                .role(Role::Status)
                .aria_label(text)
                .px(px(6.))
                .text_size(px(12.))
                .font_weight(FontWeight(600.))
                .text_color(look.danger)
                .child(text)
        });
        let call = self.call(window, cx);
        let above = status.is_some() || call.is_some();
        div()
            .flex_none()
            .w(px(super::rail::WORKSPACES + super::GAP + SIDEBAR))
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(10.))
            .border_1()
            .border_color(look.rail_border)
            .bg(linear_gradient(
                165.,
                linear_color_stop(look.rail_surface, 0.),
                linear_color_stop(look.rail_bg, 0.35),
            ))
            .text_color(look.rail_fg)
            .children(status)
            .children(call)
            .child(self.who(above, cx))
            .into_any_element()
    }

    /// Who the member is here, and the ways out.
    fn who(&self, below_something: bool, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let title = self.open.as_ref();
        let title = title.map(|address| self.entry.read(cx).title_of(address));
        let title = SharedString::from(title.unwrap_or_default());
        let avatar = Avatar {
            whose: Whose::Account {
                id: &self.own,
                name: &self.nickname,
            },
            size: 28.,
            speaking: false,
            presence: None,
            behind: look.rail_bg,
        };
        let who = fill(say(own::SIGNED_IN_AS, cx), "nickname", &self.nickname);
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(below_something, |row| {
                row.pt(px(8.)).border_t_1().border_color(look.rail_border)
            })
            .child(
                div()
                    .id("who")
                    .role(Role::Label)
                    .aria_label(SharedString::from(who))
                    .flex_1()
                    .min_w_0()
                    .pl(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(avatar.draw(look, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .line_height(px(17.))
                            .child(
                                div()
                                    .font_weight(FontWeight(590.))
                                    .truncate()
                                    .child(self.nickname.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(look.rail_muted)
                                    .truncate()
                                    .child(title),
                            ),
                    ),
            )
            .child(
                IconButton::new(
                    look,
                    "home",
                    say(words::DESKTOP_SETTINGS_HOME, cx),
                    icons::HOME,
                    cx.listener(|this, _, window, cx| this.go_home(window, cx)),
                )
                .focus(&self.home),
            )
            .child(
                IconButton::new(
                    look,
                    "sign-out",
                    say(words::COMMON_LOGOUT, cx),
                    icons::LEAVE,
                    cx.listener(|this, _, window, cx| this.ask_sign_out(window, cx)),
                )
                .disabled(self.signing_out),
            )
            .into_any_element()
    }

    /// The member's own call, whatever is open above.
    fn call(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let joined = self.workspace.joined()?.to_owned();
        let look = look(cx);
        let (muted, deafened) = (self.muted, self.deafened);
        let (mic, mic_does) = if muted {
            (icons::MIC_OFF, words::COMMON_UNMUTE_MIC)
        } else {
            (icons::MIC, words::COMMON_MUTE_MIC)
        };
        let (headset, headset_does) = if deafened {
            (icons::HEADSET_OFF, words::COMMON_UNDEAFEN)
        } else {
            (icons::HEADSET, words::COMMON_DEAFEN)
        };
        let is_live = self.workspace.is_live();
        // Pressed is the microphone being live, but the sound being off.
        let state = |silenced: bool, pressed: bool| match (silenced, pressed) {
            (true, pressed) => State::Silenced { pressed },
            (false, true) => State::On,
            (false, false) => State::Off,
        };
        let share = match &self.sharing {
            Some(name) => {
                let name: String = name.chars().take(32).collect();
                IconButton::new(
                    look,
                    "share",
                    format!("{}: {name}", say(words::COMMON_STOP_SCREEN_SHARE, cx)),
                    icons::SCREEN_OFF,
                    cx.listener(|this, _, _, _| this.send(ClientCommand::StopSharing)),
                )
                .state(State::On)
            }
            None => IconButton::new(
                look,
                "share",
                say(words::COMMON_START_SCREEN_SHARE, cx),
                icons::SCREEN,
                cx.listener(|this, _, window, cx| this.open_picker(window, cx)),
            )
            .state(State::Off),
        };
        // Moved into a channel that no list has yet, it has no name here.
        let room = self.workspace.any_room(&joined).map(|room| {
            let name = SharedString::from(room.name.clone());
            let row = Control {
                look,
                id: "call-channel".into(),
                role: Role::Button,
                name: name.clone(),
                radius: 6.,
                border: 0.,
                disabled: false,
                focus: Focus::Outline,
                handle: None,
            };
            row.build(window, cx)
                .tooltip(Tip::on_hover(look, name.clone()))
                .px(px(6.))
                .py(px(3.))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(14.))
                .font_weight(FontWeight(590.))
                .hover(|style| style.bg(look.channel_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace.open_room(&joined);
                    cx.notify();
                }))
                .child(icons::SPEAKER.draw(16., look.success))
                .child(div().min_w_0().truncate().child(name))
        });
        let controls = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                IconButton::new(
                    look,
                    "mute",
                    say(mic_does, cx),
                    mic,
                    cx.listener(|this, _, _, cx| {
                        this.muted = !this.muted;
                        this.send(ClientCommand::Mute(this.muted));
                        cx.notify();
                    }),
                )
                .state(state(muted, !muted))
                .disabled(!is_live)
                .large(),
            )
            .child(
                IconButton::new(
                    look,
                    "deafen",
                    say(headset_does, cx),
                    headset,
                    cx.listener(|this, _, _, cx| {
                        this.deafened = !this.deafened;
                        this.send(ClientCommand::Deafen(this.deafened));
                        cx.notify();
                    }),
                )
                .state(state(deafened, deafened))
                .disabled(!is_live)
                .large(),
            )
            .child(share.disabled(!is_live).large())
            .child(
                IconButton::new(
                    look,
                    "leave",
                    say(words::COMMON_LEAVE, cx),
                    icons::LEAVE,
                    cx.listener(|this, _, _, _| this.send(ClientCommand::Leave)),
                )
                .state(State::Leave)
                .large(),
            );
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(room)
                .child(controls)
                .into_any_element(),
        )
    }
}
