//! The two rails: the member's Servers, and the channels of the one that is open. They show
//! what `Workspace` holds and nothing else, so what the member may no longer see is gone
//! with the next frame.

use std::{
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Context, Div, ElementId, FontFeatures, FontWeight, Pixels, Point, Role,
    SharedString, Stateful, Window, accesskit::AriaCurrent, div, img, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use voxly_client::{known::Group, workspace::Activity};
use voxly_contract::{
    rooms::{CategorySummary, JoinedServer, RoomKind, RoomSummary},
    voice::VoiceMemberState,
};

use super::Voxly;
use crate::{
    look::{Colour, Icon, Look, initial},
    parts::{
        Control, Focus,
        buttons::Tone,
        dialogs::Question,
        layers, marks,
        people::{self, Avatar, Whose},
        scrollbar::Scrollbar,
        tip::Tip,
    },
    settings::{fonts, language, look, say},
    web::{icons, look::SIDEBAR, words},
    words::{Word, fill},
};

const MOVE: &str = "move";

/// As wide as the web's.
pub const WORKSPACES: f32 = 52.;

/// By what it is about, never by its place, which changes under the member's hands.
pub(super) fn named(what: &str, id: &str) -> ElementId {
    ElementId::Name(format!("{what}-{id}").into())
}

/// `4:07` under an hour and `1:04:07` from one.
fn digits(ran: Duration) -> String {
    let seconds = ran.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// In whole minutes, so that a screen reader does not hear a new name every second.
fn spoken(ran: Duration, cx: &App) -> String {
    match ran.as_secs() / 60 {
        0 => say(words::VOICE_CALL_UNDER_MINUTE, cx).into(),
        1 => say(words::VOICE_CALL_ONE_MINUTE, cx).into(),
        minutes => fill(
            say(words::VOICE_CALL_MINUTES, cx),
            "count",
            &minutes.to_string(),
        ),
    }
}

/// Until the next whole second of the Call that has it first.
pub fn next_second(starts: impl Iterator<Item = Instant>) -> Option<Duration> {
    let left = starts.map(|start| {
        let part = start.elapsed().subsec_nanos();
        Duration::from_nanos(u64::from(1_000_000_000 - part))
    });
    left.min()
}

/// What a member's voice row says beside the name. A moderator's part comes first and is red.
/// What members do themselves is neutral, and is left out where the moderator's says it.
pub(super) fn statuses(member: &VoiceMemberState) -> Vec<(Icon, Word, bool)> {
    let (by, own) = (&member.moderation, &member.media);
    let all = [
        (
            by.deafened,
            (icons::HEADSET_OFF, words::MEMBER_OWNER_DEAFENED, true),
        ),
        (by.muted, (icons::MIC_OFF, words::MEMBER_OWNER_MUTED, true)),
        (
            !by.deafened && !by.muted && (!own.mic || own.deafened),
            (icons::MIC_OFF, words::COMMON_MUTED, false),
        ),
        (
            !by.deafened && own.deafened,
            (icons::HEADSET_OFF, words::COMMON_DEAFENED, false),
        ),
        (own.camera, (icons::CAMERA, words::STATUS_CAMERA_ON, false)),
    ];
    let said = all.into_iter().filter(|(is_so, _)| *is_so);
    said.map(|(_, status)| status).collect()
}

/// Whether that member speaks and can be heard. Only those in the call may know.
pub(super) fn is_heard(member: &VoiceMemberState) -> bool {
    let media = &member.media;
    media.speaking && media.mic && !media.deafened && !member.moderation.muted
}

/// Says that this one is open. GPUI has no call for it.
fn current(row: Stateful<Div>, open: bool) -> Stateful<Div> {
    row.a11y_synthetic_children(move |builder| {
        if open {
            builder.parent_node().set_aria_current(AriaCurrent::Page);
        }
    })
}

fn heading(look: &Look, id: ElementId, text: &str, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_label(SharedString::from(text.to_owned()))
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight(650.))
        .text_color(look.rail_muted)
        .child(language(cx).capitals(text))
}

impl Voxly {
    pub(super) fn workspace_rail(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let servers: Vec<_> = self
            .workspace
            .servers()
            .iter()
            .map(|server| self.server(server, window, cx))
            .collect();
        div()
            .id("workspaces")
            .role(Role::Navigation)
            .aria_label(say(words::SERVER_SWITCHER, cx))
            .flex_none()
            .w(px(WORKSPACES))
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .px(px(4.))
            .py(px(8.))
            .gap(px(8.))
            .rounded(px(10.))
            .border_1()
            .border_color(look.rail_border)
            .bg(linear_gradient(
                165.,
                linear_color_stop(look.rail_surface, 0.),
                linear_color_stop(look.rail_bg, 0.35),
            ))
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .h(px(48.))
                    .mb(px(3.))
                    .pb(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_b_1()
                    .border_color(look.rail_border)
                    .child(img(people::mark(look).path()).size(px(36.))),
            )
            .child(
                div()
                    .id("servers")
                    .flex_1()
                    .min_h_0()
                    // What marks a Server reaches over the edge of its button.
                    .w(px(WORKSPACES))
                    .overflow_y_scroll()
                    .track_scroll(&self.servers.handle)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .pt(px(8.))
                    .pb(px(14.))
                    .children(servers)
                    .child(self.servers.follow()),
            )
            .into_any_element()
    }

    /// A Server's mark, and whether anyone is in voice there.
    fn server(
        &self,
        server: &JoinedServer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = look(cx);
        let open = self.workspace.server().is_some_and(|it| it.id == server.id);
        let voice = self.workspace.activity(&server.id).map(|who| match who {
            Activity::Own => (
                words::SERVER_VOICE_SELF,
                look.server_voice_own,
                look.server_voice_own_icon,
            ),
            Activity::Occupied => (
                words::SERVER_VOICE_OCCUPIED,
                look.server_voice_others,
                look.server_voice_others_icon,
            ),
        });
        let name = match voice {
            Some((word, ..)) => format!("{}, {}", server.name, say(word, cx)),
            None => server.name.clone(),
        };
        let first = language(cx).capitals(&initial(&server.name));
        let id = server.id.clone();
        let button = Control {
            look,
            id: named("server", &server.id),
            role: Role::Button,
            name: name.clone().into(),
            radius: if open { 12. } else { 20. },
            border: 1.,
            disabled: false,
            focus: Focus::Outline,
            handle: None,
        }
        .build(window, cx);
        let button = current(button, open)
            .tooltip(Tip::on_hover(look, name))
            .size(px(40.))
            .flex()
            .items_center()
            .justify_center()
            .font_family(fonts(cx).text.clone())
            .text_size(px(16.))
            .font_weight(FontWeight(600.))
            .text_color(look.rail_fg)
            .map(|button| {
                if open {
                    button.border_color(look.selected_border)
                } else {
                    button.border_color(look.border).bg(look.surface_2)
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_server(&id, window, cx);
            }))
            .child(SharedString::from(first));
        // Beside the button, whose border would be drawn over them.
        div()
            .relative()
            .flex_none()
            .child(button)
            .when(open, |server| {
                server.child(
                    div()
                        .absolute()
                        .left(px(-6.))
                        .top(px(11.))
                        .w(px(3.))
                        .h(px(18.))
                        .rounded_full()
                        .bg(look.fg),
                )
            })
            .children(voice.map(|(_, fill, icon)| {
                div()
                    .absolute()
                    .top(px(-3.))
                    .right(px(-4.))
                    .size(px(20.))
                    .rounded_full()
                    .border_2()
                    .border_color(look.rail_bg)
                    .bg(fill)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icons::SPEAKER.draw(11., icon))
            }))
            .into_any_element()
    }

    pub(super) fn channel_rail(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let title = self.workspace.server().map(|server| &*server.name);
        let title = SharedString::from(title.unwrap_or_default().to_owned());
        let groups = self.workspace.channels().map(|channels| channels.groups());
        let groups = groups.into_iter().flatten();
        let groups: Vec<_> = groups.map(|group| self.group(&group, window, cx)).collect();
        let scrolled = self.channels.clone();
        div()
            .relative()
            .flex_none()
            .w(px(SIDEBAR))
            .min_h_0()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .overflow_hidden()
            .border_1()
            .border_color(look.panel_separator)
            .bg(linear_gradient(
                160.,
                linear_color_stop(look.rail_surface, 0.),
                linear_color_stop(look.rail_bg, 0.24),
            ))
            .text_color(look.rail_fg)
            .child(
                div()
                    .id("channels")
                    .role(Role::Navigation)
                    .aria_label(say(words::SHELL_WORKSPACE_NAVIGATION, cx))
                    .flex_1()
                    .min_h_0()
                    .px(px(9.))
                    .py(px(12.))
                    .overflow_y_scroll()
                    .track_scroll(&scrolled.handle)
                    .on_key_down({
                        let scrolled = scrolled.clone();
                        move |event, window, cx| scrolled.key(event, window, cx)
                    })
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_none()
                            .h(px(42.))
                            .mb(px(16.))
                            .pl(px(8.))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .id("server-name")
                                    .role(Role::Heading)
                                    .aria_label(title.clone())
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(14.))
                                    .line_height(px(36.))
                                    .font_weight(FontWeight(600.))
                                    .child(title),
                            ),
                    )
                    .children(groups)
                    .child(scrolled.follow()),
            )
            .child(Scrollbar::new(look, "channels-scrollbar", &scrolled.handle))
            .into_any_element()
    }

    fn group(&self, group: &Group, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let section = div().flex().flex_col().flex_none();
        let Some(category) = group.category else {
            let mut before = None;
            let mut rows = Vec::new();
            for room in &group.rooms {
                if before.replace(&room.kind) != Some(&room.kind) {
                    let (id, word) = if room.kind == RoomKind::Text {
                        ("text-channels", words::ROOM_TEXT_ROOMS)
                    } else {
                        ("voice-channels", words::ROOM_VOICE_ROOMS)
                    };
                    let heading = heading(look, id.into(), say(word, cx), cx);
                    rows.push(heading.mt(px(16.)).mx(px(4.)).mb(px(4.)).into_any_element());
                }
                rows.push(self.channel(room, window, cx));
            }
            return section
                .pt(px(26.))
                .gap(px(4.))
                .children(rows)
                .into_any_element();
        };
        let folded = self.workspace.is_folded(&category.id);
        let head = self.category(category, folded, window, cx);
        let rooms = if folded { &[][..] } else { &group.rooms };
        let rooms: Vec<_> = rooms
            .iter()
            .map(|room| self.channel(room, window, cx))
            .collect();
        section
            .mt(px(16.))
            .gap(px(8.))
            .child(head)
            .when(!folded, |section| {
                let is_empty = rooms.is_empty();
                section.child(div().flex().flex_col().gap(px(4.)).children(rooms).when(
                    is_empty,
                    |list| {
                        list.child(
                            div()
                                .h(px(34.))
                                .rounded(px(10.))
                                .border_1()
                                .border_dashed()
                                .border_color(look.category_empty),
                        )
                    },
                ))
            })
            .into_any_element()
    }

    fn category(
        &self,
        category: &CategorySummary,
        folded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = look(cx);
        let (does, chevron) = if folded {
            (words::CATEGORY_EXPAND, icons::CHEVRON_RIGHT)
        } else {
            (words::CATEGORY_COLLAPSE, icons::CHEVRON_DOWN)
        };
        let id = category.id.clone();
        let name = fill(say(does, cx), "category", &category.name);
        let hovered = SharedString::from(format!("category-{}", category.id));
        let toggle = Control {
            look,
            id: named("category", &category.id),
            role: Role::Button,
            name: name.into(),
            radius: 7.,
            border: 0.,
            disabled: false,
            focus: Focus::Outline,
            handle: None,
        }
        .build(window, cx)
        .group(hovered.clone())
        .aria_expanded(!folded)
        .flex_1()
        .min_w_0()
        .min_h(px(28.))
        .px(px(4.))
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight(650.))
        .text_color(look.rail_muted)
        .hover(|style| style.text_color(look.rail_fg))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.workspace.fold(&id, !folded);
            cx.notify();
        }))
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(language(cx).capitals(&category.name)),
        )
        .child(
            chevron
                .draw(13., look.rail_muted)
                .group_hover(hovered, |style| style.text_color(look.rail_fg)),
        );
        div()
            .h(px(34.))
            .p(px(3.))
            .flex()
            .items_center()
            .child(toggle)
            .into_any_element()
    }

    fn channel(
        &self,
        room: &RoomSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = look(cx);
        let open = self.workspace.room().is_some_and(|it| it.id == room.id);
        let voice = room.kind == RoomKind::Voice;
        // The rail does not count a Call for whoever cannot enter it.
        let start = self.workspace.call_start(&room.id);
        let ran = start.filter(|_| room.can_enter).map(|it| it.elapsed());
        let refused = voice && !room.can_enter;
        // Who speaks is for those in the call only.
        let hears = self.workspace.joined() == Some(&room.id);
        let mut name = vec![room.name.clone()];
        if room.is_private {
            name.push(say(words::CHANNEL_PRIVATE, cx).into());
        }
        name.extend(ran.map(|ran| spoken(ran, cx)));
        if refused {
            name.push(say(words::CHANNEL_NO_ACCESS_VOICE, cx).into());
        }
        let glyph = if voice { icons::SPEAKER } else { icons::HASH };
        let text = if open { look.rail_fg } else { look.rail_muted };
        let hovered = SharedString::from(format!("channel-{}", room.id));
        let id = room.id.clone();
        let row = Control {
            look,
            id: named("channel", &room.id),
            role: Role::Button,
            name: name.join(", ").into(),
            radius: 6.,
            border: 1.,
            // The member's own call opens without a connection too.
            disabled: refused || (voice && !hears && !self.workspace.can_enter(&room.id)),
            focus: Focus::Outline,
            handle: None,
        }
        .build(window, cx)
        .group(hovered.clone())
        .w_full()
        .min_h(px(34.))
        .px(px(8.))
        .py(px(5.))
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(15.))
        .line_height(px(22.5))
        .font_weight(FontWeight(500.))
        .text_color(text)
        .map(|row| {
            if open {
                row.bg(look.selected_fill)
                    .border_color(look.selected_border)
            } else {
                row.border_color(Colour::NONE)
                    .hover(|style| style.bg(look.channel_hover).text_color(look.rail_fg))
            }
        })
        .child(if ran.is_some() {
            glyph.draw(20., look.success)
        } else {
            glyph
                .draw(20., text)
                .group_hover(hovered, |style| style.text_color(look.rail_fg))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(SharedString::from(room.name.clone())),
                )
                .when(room.is_private, |label| {
                    label.child(icons::LOCK.draw(13., look.rail_muted))
                }),
        )
        .children(ran.map(|ran| {
            div()
                .flex_none()
                .mr(px(3.))
                .text_size(px(12.))
                .font_weight(FontWeight(600.))
                .text_color(look.success)
                // The label does not shift with each second.
                .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
                .child(digits(ran))
        }));
        let row = if refused {
            row.tooltip(Tip::on_hover(look, say(words::CHANNEL_NO_ACCESS_VOICE, cx)))
        } else {
            current(row, open).on_click(cx.listener(move |this, _, window, cx| {
                this.open_channel(&id, window, cx);
            }))
        };
        let people = self.workspace.people(&room.id);
        if !voice || people.is_empty() {
            return row.into_any_element();
        }
        let people = people
            .iter()
            .map(|member| self.person(room, member, hears, window, cx));
        // The control in it is a button, and the list wants its own.
        let people = people.zip(self.workspace.people(&room.id));
        let people: Vec<_> = people
            .map(|(person, member)| {
                div()
                    .id(named("in-voice", &member.user.user_id))
                    .role(Role::ListItem)
                    .child(person)
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(row)
            .child(
                div()
                    .id(named("people", &room.id))
                    .role(Role::List)
                    .aria_label(SharedString::from(room.name.clone()))
                    .pl(px(34.))
                    .pr(px(8.))
                    .pt(px(2.))
                    .pb(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(people),
            )
            .into_any_element()
    }

    fn person(
        &self,
        room: &RoomSummary,
        member: &VoiceMemberState,
        hears: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = look(cx);
        let user = &member.user;
        let media = &member.media;
        let avatar = Avatar {
            whose: Whose::Account {
                id: &user.user_id,
                name: &user.nickname,
            },
            size: 20.,
            speaking: hears && is_heard(member),
            presence: None,
            behind: look.rail_bg,
        };
        // Watching is entering, so a Listed channel does not offer it.
        let live = media.screen && room.can_enter;
        let statuses = statuses(member);
        let mut name = vec![user.nickname.as_str()];
        name.extend(live.then(|| say(words::COMMON_LIVE, cx)));
        name.extend(statuses.iter().map(|(_, word, _)| say(*word, cx)));
        let whose = Whose::Account {
            id: &user.user_id,
            name: &user.nickname,
        };
        let spoken = SharedString::from(name.join(", "));
        let place = format!("person-{}", room.id);
        self.opens_profile(look, &place, whose, spoken, window, cx)
            .min_h(px(30.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(14.))
            .text_color(look.rail_muted)
            .child(avatar.draw(look, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(user.nickname.clone())),
                    )
                    .when(live, |name| {
                        name.child(
                            marks::mark(say(words::COMMON_LIVE, cx), look.rail_live_text)
                                .px(px(6.))
                                .py(px(3.))
                                .rounded(px(6.))
                                .bg(look.rail_live)
                                .font_family(fonts(cx).code.clone())
                                .text_size(px(10.))
                                .line_height(px(15.))
                                .font_weight(FontWeight(720.)),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .children(statuses.into_iter().map(|(icon, _, enforced)| {
                        icon.draw(15., if enforced { look.danger } else { look.muted })
                    })),
            )
            .into_any_element()
    }

    /// From memory, so it is there with the next frame.
    pub(super) fn open_server(
        &mut self,
        server: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(refresh) = self.workspace.open_server(server) {
            self.send(refresh);
            self.channels.handle.set_offset(Point::<Pixels>::default());
        }
        window.refresh();
        cx.notify();
    }

    /// Reads a text channel, and enters a voice channel. Another call is not left unasked.
    pub(super) fn open_channel(&mut self, room: &str, window: &mut Window, cx: &mut Context<Self>) {
        let known = self.workspace.any_room(room);
        if known.is_some_and(|room| room.kind == RoomKind::Text) {
            self.workspace.open_room(room);
        } else if self.workspace.joined().is_some_and(|joined| joined != room)
            && self.workspace.can_enter(room)
        {
            self.ask_to_move(room.into(), window, cx);
        } else {
            self.enter_channel(room);
        }
        window.refresh();
        cx.notify();
    }

    fn enter_channel(&mut self, room: &str) {
        if let Some(join) = self.workspace.enter(room) {
            self.send(join);
        }
    }

    fn ask_to_move(&mut self, target: String, window: &mut Window, cx: &mut Context<Self>) {
        self.moving = Some(target.clone());
        let (this, asked) = (cx.weak_entity(), target.clone());
        let voxly = this.clone();
        Question {
            title: words::VOICE_MOVE_TITLE.into(),
            copy: (move |cx: &App| {
                let name = |id: Option<&str>| {
                    let voxly = voxly.upgrade()?;
                    let room = voxly.read(cx).workspace.any_room(id?)?;
                    Some(room.name.clone())
                };
                let joined = voxly.upgrade();
                let joined =
                    joined.and_then(|it| it.read(cx).workspace.joined().map(str::to_owned));
                let current = name(joined.as_deref()).unwrap_or_default();
                let target = name(Some(&asked)).unwrap_or_default();
                // The last one is put in last, since anything may be in a name.
                let copy = say(words::VOICE_MOVE_COPY, cx).split_once("{target}");
                let (before, after) = copy.unwrap_or_default();
                format!("{}{target}{after}", fill(before, "current", &current)).into()
            })
            .into(),
            confirm: words::VOICE_MOVE_CONFIRM.into(),
            tone: Tone::Primary,
            typed: None,
            act: Rc::new(move |_, cx| {
                let _ = this.update(cx, |this, _| this.enter_channel(&target));
            }),
        }
        .dialog(MOVE, window, cx)
        .otherwise(&self.home)
        .open(window, cx);
    }

    /// The question goes with the channel it names, and with the call.
    pub(super) fn check_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let still = |target: &String| {
            let known = self.workspace.any_room(target);
            self.workspace.joined().is_some() && known.is_some_and(|room| room.can_enter)
        };
        if self.moving.as_ref().is_some_and(|target| !still(target)) {
            self.close_move(window, cx);
        }
    }

    pub(super) fn close_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.moving.take().is_some() {
            layers::close(&MOVE.into(), window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voxly_contract::{
        people::PresenceUser,
        voice::{VoiceMediaState, VoiceModerationState},
    };

    #[test]
    fn a_call_is_counted_as_on_the_web() {
        for (seconds, text) in [
            (0, "0:00"),
            (247, "4:07"),
            (3847, "1:04:07"),
            (90_000, "25:00:00"),
        ] {
            assert_eq!(digits(Duration::from_secs(seconds)), text);
        }
    }

    #[test]
    fn nobody_speaks_who_cannot_be_heard() {
        let is_heard = |mic, own_deafened, muted| {
            is_heard(&VoiceMemberState {
                user: serde_json::from_value(serde_json::json!({
                    "userId": "ada", "nickname": "Ada", "role": "member",
                }))
                .unwrap(),
                media: VoiceMediaState {
                    mic,
                    deafened: own_deafened,
                    speaking: true,
                    ..Default::default()
                },
                moderation: VoiceModerationState {
                    muted,
                    ..Default::default()
                },
                media_instance_id: None,
            })
        };
        assert!(is_heard(true, false, false));
        assert!(!is_heard(false, false, false));
        assert!(!is_heard(true, true, false));
        assert!(!is_heard(true, false, true));
    }

    #[test]
    fn a_moderators_part_is_red_and_says_what_it_covers() {
        let shown = |muted, deafened, mic, own_deafened, camera| {
            let user: PresenceUser = serde_json::from_value(serde_json::json!({
                "userId": "u", "nickname": "U", "role": "member"
            }))
            .unwrap();
            let member = VoiceMemberState {
                user,
                media: VoiceMediaState {
                    mic,
                    camera,
                    deafened: own_deafened,
                    ..Default::default()
                },
                moderation: VoiceModerationState { muted, deafened },
                media_instance_id: None,
            };
            let said = statuses(&member).into_iter();
            said.map(|(_, word, red)| (word, red)).collect::<Vec<_>>()
        };
        assert_eq!(shown(false, false, true, false, false), []);
        let silent = [(words::COMMON_MUTED, false)];
        assert_eq!(shown(false, false, false, false, false), silent);
        let own = [
            (words::COMMON_MUTED, false),
            (words::COMMON_DEAFENED, false),
        ];
        assert_eq!(shown(false, false, true, true, false), own);
        let both = [
            (words::MEMBER_OWNER_DEAFENED, true),
            (words::MEMBER_OWNER_MUTED, true),
        ];
        assert_eq!(shown(true, true, false, true, false), both);
        let muted = [
            (words::MEMBER_OWNER_MUTED, true),
            (words::COMMON_DEAFENED, false),
            (words::STATUS_CAMERA_ON, false),
        ];
        assert_eq!(shown(true, false, false, true, true), muted);
    }
}
