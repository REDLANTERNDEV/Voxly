//! Below the rails: the call, how the connection is, and who is signed in.

use gpui::{
    AnyElement, Context, FontWeight, Role, SharedString, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px, relative,
};
use voxly_client::{CallTrouble, ClientCommand, health::Socket};
use voxly_media::recovery::Link;

use super::Voxly;
use crate::{
    look::{Colour, Icon, Look},
    parts::{
        Control, Focus,
        buttons::{IconButton, State},
        tip::Tip,
    },
    settings::{look, say},
    web::{icons, look::SIDEBAR, words},
    words::Word,
};

impl Voxly {
    pub(super) fn dock(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let in_call = self.workspace.joined().is_some();
        let status = (self.is_lost() && !in_call).then(|| {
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
        let update = self.update_notice(window, cx);
        let above = status.is_some() || call.is_some() || update.is_some();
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
            .children(update)
            .child(self.who(above, window, cx))
            .into_any_element()
    }

    fn is_lost(&self) -> bool {
        let socket = self.workspace.connection().socket;
        matches!(socket, Socket::Lost | Socket::Silent)
    }

    /// Who the member is here, and the way out.
    fn who(
        &self,
        below_something: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = look(cx);
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .when(below_something, |row| {
                row.pt(px(8.)).border_t_1().border_color(look.rail_border)
            })
            .child(self.chip(window, cx))
            .when(self.workspace.joined().is_some(), |row| {
                row.child(self.toggles(cx))
            })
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
            .into_any_element()
    }

    /// The member's own call, whatever is open above: how it is, where it is, and Leave.
    fn call(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let joined = self.workspace.joined()?.to_owned();
        let look = look(cx);
        let (word, colour) = self.signal(look);
        let text = say(word, cx);
        // Moved into a channel that no list has yet, it has no name here.
        let room = self.workspace.any_room(&joined);
        let room = room.map(|room| SharedString::from(room.name.clone()));
        let name = match &room {
            Some(room) => format!("{text}, {room}").into(),
            None => SharedString::from(text),
        };
        let signal = Control {
            look,
            id: "call-channel".into(),
            role: Role::Button,
            name: name.clone(),
            radius: 7.,
            border: 0.,
            disabled: false,
            focus: Focus::Outline,
            handle: None,
        };
        let signal = signal
            .build(window, cx)
            .tooltip(Tip::on_hover(look, name))
            .flex_1()
            .min_w_0()
            .px(px(6.))
            .py(px(2.))
            .flex()
            .items_center()
            .gap(px(10.))
            .text_color(colour)
            .hover(|style| style.bg(look.surface_2))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.workspace.open_room(&joined);
                cx.notify();
            }))
            .child(bars(colour))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .line_height(relative(1.2))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight(700.))
                            .text_size(px(14.))
                            .child(text),
                    )
                    .children(room.map(|room| {
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(look.rail_muted)
                            .child(room)
                    })),
            );
        let leave = IconButton::new(
            look,
            "leave",
            say(words::COMMON_LEAVE, cx),
            icons::HANG_UP,
            cx.listener(|this, _, _, _| this.send(ClientCommand::Leave)),
        );
        let connection = div()
            .flex()
            .items_center()
            .gap(px(8.))
            // Read out as it changes, which a button is not.
            .child(
                div()
                    .id("call-state")
                    .role(Role::Status)
                    .aria_label(text)
                    .absolute()
                    .size_0(),
            )
            .child(signal)
            .child(leave.state(State::Leave).flat());
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(connection)
                .child(self.visuals(cx))
                .into_any_element(),
        )
    }

    /// How the call is. Without the server its buttons do nothing, which is worth more than
    /// how well the members still hear each other.
    fn signal(&self, look: &Look) -> (Word, Colour) {
        if self.is_lost() {
            return (words::CONNECTION_RECONNECTING, look.danger);
        }
        if self.troubles.contains(&CallTrouble::NotBack) {
            return (words::VOICE_QUALITY_RECOVERING, look.warn);
        }
        match self.workspace.call_link() {
            Link::Connected => (words::VOICE_QUALITY_CONNECTED, look.success),
            Link::Connecting => (words::CONNECTION_CONNECTING, look.rail_muted),
            Link::Reconnecting => (words::VOICE_QUALITY_RECOVERING, look.warn),
        }
    }

    /// Camera, share and Music. The camera and Music have their places, and nothing yet.
    fn visuals(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx);
        let nothing_yet = |id: &'static str, word: Word, icon: Icon| {
            IconButton::new(look, id, say(word, cx), icon, |_, _, _| ())
                .state(State::Off)
                .disabled(true)
                .wide()
        };
        let camera = nothing_yet("camera", words::COMMON_START_CAMERA, icons::CAMERA_OFF);
        let music = nothing_yet("music", words::MUSIC_TITLE, icons::MUSIC);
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
        div()
            .flex()
            .gap(px(8.))
            .child(camera)
            .child(share.disabled(!self.workspace.is_live()).wide())
            .child(music)
    }

    /// Microphone and headset, beside the member's name through the whole call. What an
    /// owner or the AFK channel did is red and cannot be pressed.
    fn toggles(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx);
        let voice = self.voice;
        // A test of the microphone deafens, and takes that back itself.
        let can_change = self.workspace.is_live() && !self.sound.is_testing();
        let enforced = |id: &'static str, word: Word, icon: Icon| {
            IconButton::new(look, id, say(word, cx), icon, |_, _, _| ())
                .state(State::Enforced { pressed: true })
                .disabled(true)
                .large()
        };
        let mic = if voice.locked {
            enforced("mute", words::ROOM_AFK_MUTED, icons::MIC_OFF)
        } else if voice.owner_muted {
            enforced("mute", words::MEMBER_OWNER_MUTED, icons::MIC_OFF)
        } else {
            let (icon, word, state) = if voice.heard {
                (icons::MIC, words::COMMON_MUTE_MIC, State::On)
            } else {
                let state = State::Silenced { pressed: false };
                (icons::MIC_OFF, words::COMMON_UNMUTE_MIC, state)
            };
            let press = cx.listener(|this, _, _, _| {
                this.send(ClientCommand::Mute(this.voice.heard));
            });
            IconButton::new(look, "mute", say(word, cx), icon, press)
                .state(state)
                .disabled(!can_change)
                .large()
        };
        let headset = if voice.owner_deafened {
            enforced("deafen", words::MEMBER_OWNER_DEAFENED, icons::HEADSET_OFF)
        } else {
            let (icon, word, state) = if voice.deafened {
                let state = State::Silenced { pressed: true };
                (icons::HEADSET_OFF, words::COMMON_UNDEAFEN, state)
            } else {
                (icons::HEADSET, words::COMMON_DEAFEN, State::Off)
            };
            let press = cx.listener(|this, _, _, _| {
                this.send(ClientCommand::Deafen(!this.voice.deafened));
            });
            IconButton::new(look, "deafen", say(word, cx), icon, press)
                .state(state)
                .disabled(!can_change)
                .large()
        };
        div()
            .id("toggles")
            .role(Role::Group)
            .aria_label(say(words::VOICE_MICROPHONE_AND_HEADSET, cx))
            .flex_none()
            .flex()
            .gap(px(4.))
            .child(mic)
            .child(headset)
    }
}

/// Four bars, as beside the connection on the web.
fn bars(colour: Colour) -> impl IntoElement {
    let bars = [4., 7., 11., 14.].map(|height| {
        let bar = div().w(px(3.)).h(px(height));
        bar.rounded(px(1.)).bg(colour)
    });
    div()
        .flex_none()
        .w(px(20.))
        .h(px(16.))
        .px(px(1.))
        .pb(px(1.))
        .flex()
        .items_end()
        .gap(px(2.))
        .children(bars)
}
