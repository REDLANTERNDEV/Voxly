//! Who somebody is, beside their name or avatar (ADR-0047). What the window knows already is
//! there at once. The rest is asked for one person at a time, as the card opens.

use gpui::{
    AnyElement, App, ClipboardItem, Context, ElementId, FocusHandle, FontWeight, Role,
    SharedString, Task, WeakEntity, Window, div, prelude::*, px,
};
use tokio::sync::oneshot;
use voxly_client::{ClientCommand, Profiled, roster::Person};
use voxly_contract::people::{MemberProfile, MutualServer};

use super::{Voxly, rail::named};
use crate::{
    dates,
    look::Look,
    parts::{
        Control, Focus,
        buttons::{Button, Tone},
        cards::{Copied, face, fact},
        layers::{self, Layer},
        people::{self, presence_word},
        place::Place,
    },
    settings::{fonts, language, look, say},
    web::{icons, words},
    words::fill,
};

/// The rest of what there is to know.
enum Asked {
    Waiting,
    Here(MemberProfile),
    Failed,
    /// They left between the press and the answer.
    Former,
}

pub(super) struct ProfileCard {
    voxly: WeakEntity<Voxly>,
    key: ElementId,
    /// In which Server, since the same person has another name in another one.
    server: String,
    user: String,
    /// What they were called where the card was opened, for once they have left.
    name: SharedString,
    asked: Asked,
    asking: Option<Task<()>>,
    copied: Copied,
    focus: FocusHandle,
}

/// The card that is open, and about whom.
pub(super) struct Open {
    key: ElementId,
    user: String,
}

impl Voxly {
    pub(super) fn open_profile(
        &mut self,
        key: ElementId,
        user: &str,
        name: SharedString,
        place: &Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(server) = self.workspace.server() else {
            return;
        };
        let key = ElementId::NamedChild(std::sync::Arc::new(key), "profile".into());
        let is_former = self.workspace.has_left(user);
        let card = ProfileCard {
            voxly: cx.weak_entity(),
            key: key.clone(),
            server: server.id.clone(),
            user: user.into(),
            name: name.clone(),
            asked: if is_former {
                Asked::Former
            } else {
                Asked::Waiting
            },
            asking: None,
            copied: Copied::default(),
            focus: cx.focus_handle(),
        };
        let card = cx.new(|_| card);
        let now = card.downgrade();
        let title = move |cx: &App| {
            let card = now.upgrade();
            card.map_or(name.clone(), |card| card.read(cx).name(cx))
        };
        let layer = Layer::popover(key.clone(), title, place, card.clone(), cx)
            .aside()
            .otherwise(&self.account.chip);
        card.update(cx, |card, _| card.focus = layer.handle());
        layer.open(window, cx);
        // Another press on the same name has closed it, and asks nothing.
        if layers::is_open(&key, window, cx) {
            self.profile = Some(Open {
                key,
                user: user.into(),
            });
            if !is_former {
                // It reads what the window holds, which is busy with this press.
                window.defer(cx, move |_, cx| card.update(cx, ProfileCard::ask));
            }
        }
        cx.notify();
    }

    pub(super) fn close_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.profile.take() {
            layers::close(&open.key, window, cx);
        }
    }

    /// Not even a name stays of an Account that was deleted.
    pub(super) fn close_profile_of_nobody(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.profile.as_ref();
        if open.is_some_and(|open| self.workspace.is_deleted(&open.user)) {
            self.close_profile(window, cx);
        }
    }
}

impl ProfileCard {
    fn name(&self, cx: &App) -> SharedString {
        let voxly = self.voxly.upgrade();
        let here = voxly.as_ref().and_then(|voxly| self.person(voxly.read(cx)));
        here.map_or(self.name.clone(), |person| {
            person.user.nickname.clone().into()
        })
    }

    fn person<'a>(&self, voxly: &'a Voxly) -> Option<Person<'a>> {
        let here = voxly.workspace.server()?;
        let person = (here.id == self.server).then(|| voxly.workspace.person(&self.user))??;
        (!matches!(self.asked, Asked::Former)).then_some(person)
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        self.asked = Asked::Waiting;
        let (answer, told) = oneshot::channel();
        let _ = self.voxly.update(cx, |voxly, _| {
            voxly.send(ClientCommand::AskProfile {
                server: self.server.clone(),
                user: self.user.clone(),
                answer,
            });
        });
        self.asking = Some(cx.spawn(async move |this, cx| {
            let told = told.await.unwrap_or(Profiled::Failed);
            let _ = this.update(cx, |this, cx| {
                this.asked = match told {
                    Profiled::Here(profile) => Asked::Here(profile),
                    Profiled::Former => Asked::Former,
                    Profiled::Failed => Asked::Failed,
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button goes while it waits.
        window.focus(&self.focus, cx);
        self.ask(cx);
    }

    fn copy_code(&mut self, code: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(code.into()));
        self.copied = Copied::now(cx, |this: &mut Self| &mut this.copied);
    }

    fn since(
        &self,
        look: &'static Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = |text: SharedString| {
            div()
                .id("member-since")
                .role(Role::Label)
                .aria_label(text.clone())
                .child(text)
                .into_any_element()
        };
        match &self.asked {
            Asked::Here(profile) => {
                let day = dates::day(&profile.joined_at, language(cx));
                text(day.unwrap_or_default().into())
            }
            Asked::Failed => {
                let label = say(words::PROFILE_CARD_LOAD_FAILED, cx);
                let retry = Control {
                    look,
                    id: "retry".into(),
                    role: Role::Button,
                    name: label.into(),
                    radius: 4.,
                    border: 0.,
                    disabled: false,
                    focus: Focus::Outline,
                    handle: None,
                };
                let retry = retry.build(window, cx).text_color(look.danger).underline();
                let retry = retry.child(label);
                let retry = retry.on_click(cx.listener(|this, _, window, cx| {
                    this.retry(window, cx);
                }));
                div().flex().child(retry).into_any_element()
            }
            Asked::Waiting | Asked::Former => div()
                .id("member-since")
                .role(Role::Status)
                .aria_label(say(words::COMMON_LOADING, cx))
                .w(px(110.))
                .h(px(14.))
                .my(px(3.5))
                .rounded(px(4.))
                .bg(look.surface_2)
                .into_any_element(),
        }
    }

    /// The Servers both are in. The one that is open leads nowhere.
    fn mutual(
        &self,
        look: &'static Look,
        servers: &[MutualServer],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chips = servers.iter().map(|server| {
            let name = SharedString::from(server.name.clone());
            let id = named("mutual", &server.id);
            let is_here = server.id == self.server;
            let chip = if is_here {
                div()
                    .id(id)
                    .role(Role::Label)
                    .aria_label(name.clone())
                    .aria_selected(true)
                    .border_1()
                    .rounded(px(6.))
                    .border_color(look.surface_2)
                    .text_color(look.muted)
            } else {
                let (voxly, key, to) = (self.voxly.clone(), self.key.clone(), server.id.clone());
                let open = Control {
                    look,
                    id,
                    role: Role::Button,
                    name: name.clone(),
                    radius: 6.,
                    border: 1.,
                    disabled: false,
                    focus: Focus::Outline,
                    handle: None,
                };
                open.build(window, cx)
                    .border_color(look.surface_2)
                    .hover(|style| style.border_color(look.border_strong))
                    .on_click(move |_, window, cx| {
                        layers::close(&key, window, cx);
                        let _ = voxly.update(cx, |voxly, cx| voxly.open_server(&to, window, cx));
                    })
            };
            chip.max_w_full()
                .px(px(8.))
                .py(px(4.))
                .bg(look.surface_2)
                .text_size(px(13.))
                .line_height(px(19.5))
                .child(name)
        });
        let chips: Vec<_> = chips.collect();
        div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(chips)
            .into_any_element()
    }
}

impl Render for ProfileCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let card = div().w(px(320.));
        let Some(entity) = self.voxly.upgrade() else {
            return card;
        };
        let server = entity.read(cx).workspace.server().map(|it| it.id.clone());
        if server.as_deref() != Some(&*self.server) {
            // Another Server is open, where this person is somebody else or nobody.
            let key = self.key.clone();
            window.defer(cx, move |window, cx| layers::close(&key, window, cx));
            return card;
        }
        let voxly = entity.read(cx);
        let workspace = &voxly.workspace;
        let person = self.person(voxly);
        // Before the Server's people are known, somebody in voice is at least that.
        let is_former = matches!(self.asked, Asked::Former) || workspace.has_left(&self.user);
        let is_self = workspace.account().id == self.user;
        let name = self.name(cx);
        let presence = person.as_ref().map(|person| person.presence);
        let said = person.as_ref().map(|person| {
            let owner = person.is_owner().then_some(words::MEMBER_SERVER_OWNER);
            let bot = person.is_bot().then_some(words::COMMON_BOT);
            let marks = [Some(presence_word(person.presence)), owner, bot];
            let marks = marks.into_iter().flatten().map(|word| say(word, cx));
            SharedString::from(marks.collect::<Vec<_>>().join(", "))
        });
        let standing = person
            .as_ref()
            .map(|person| people::standing(look, person.is_owner(), person.is_bot(), cx));
        let code = person.as_ref().and_then(|it| it.user.mention_code.clone());
        let code = code.map(|code| format!("#{code}"));
        let roles = person.as_ref().map(|person| voxly.role_labels(person, cx));
        let roles = roles.unwrap_or_default();
        let (account, servers) = match &self.asked {
            Asked::Here(profile) if !is_former => (
                Some(SharedString::from(profile.account_nickname.clone())),
                // The member may have left one since.
                {
                    let ours = workspace.servers();
                    let mutual = profile.mutual_servers.iter();
                    let mutual = mutual.filter(|it| ours.iter().any(|our| our.id == it.id));
                    mutual.cloned().collect()
                },
            ),
            _ => (None, Vec::new()),
        };

        let heading = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(8.))
            .gap_y(px(4.))
            .child(
                div()
                    .id("profile-name")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(name.clone())
                    .when_some(said, |title, said| title.aria_description(said))
                    .min_w_0()
                    .font_family(fonts(cx).heading.clone())
                    .text_size(px(20.))
                    .line_height(px(25.))
                    .font_weight(FontWeight(610.))
                    .child(name.clone()),
            )
            .children(standing.into_iter().flatten());
        let family = fonts(cx).code.clone();
        let identity = div()
            .mt(px(3.))
            .min_h(px(20.))
            .flex()
            .flex_wrap()
            .gap_x(px(8.))
            .text_size(px(14.))
            .line_height(px(21.))
            .text_color(look.muted)
            .children(account.map(|account| {
                let title = say(words::PROFILE_CARD_ACCOUNT_NICKNAME, cx);
                div()
                    .id("account-nickname")
                    .role(Role::Label)
                    .aria_label(SharedString::from(format!("{title}: {account}")))
                    .child(account)
            }))
            .children(code.clone().map(|code| {
                div()
                    .id("mention-code")
                    .role(Role::Label)
                    .aria_label(SharedString::from(code.clone()))
                    .font_family(family)
                    .child(code)
            }));
        let body = div()
            .px(px(16.))
            .pt(px(8.))
            .pb(px(16.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().child(heading).child(identity));
        let top = face(look, (&self.user, &name), presence, 84., look.surface, cx);
        if is_former {
            let note = say(words::CHAT_FORMER_MEMBER, cx);
            let note = div()
                .id("former")
                .role(Role::Status)
                .aria_label(note)
                .text_color(look.muted)
                .child(note);
            return card.child(top).child(body.child(note));
        }

        let edit = is_self.then(|| {
            let (voxly, key) = (self.voxly.clone(), self.key.clone());
            let label = say(words::SHELL_EDIT_PROFILE, cx);
            Button::new(look, "edit-profile", label, Tone::Primary, {
                move |_, window, cx| {
                    layers::close(&key, window, cx);
                    let _ = voxly.update(cx, |voxly, cx| voxly.open_nicknames(window, cx));
                }
            })
            .icon(icons::EDIT)
        });
        let copy = code.map(|code| {
            let word = if self.copied.is_new() {
                words::SHELL_MENTION_CODE_COPIED
            } else {
                words::PROFILE_CARD_COPY_CODE
            };
            let press = cx.listener(move |this, _, _, cx| this.copy_code(&code, cx));
            Button::new(look, "copy-code", say(word, cx), Tone::Ghost, press).icon(icons::COPY)
        });
        let actions = edit.into_iter().chain(copy);
        let actions = actions.map(|button| div().flex_1().flex().flex_col().child(button));
        let actions: Vec<_> = actions.collect();
        let since = self.since(look, window, cx);
        let since = fact(
            look,
            "since",
            say(words::PROFILE_CARD_MEMBER_SINCE, cx),
            since,
        );
        let mutual = (!servers.is_empty()).then(|| {
            let title = say(words::PROFILE_CARD_MUTUAL_SERVERS, cx);
            let title = fill(title, "count", &servers.len().to_string());
            fact(
                look,
                "mutual",
                title,
                self.mutual(look, &servers, window, cx),
            )
        });
        let roles = (!roles.is_empty()).then(|| {
            let labels = people::role_labels(look, roles, cx);
            fact(look, "roles", say(words::MEMBER_ROLES, cx), labels)
        });
        let facts = div()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .rounded(px(10.))
            .bg(look.bg)
            .text_size(px(14.))
            .line_height(px(21.))
            .child(since)
            .children(roles)
            .children(mutual);
        let body = body
            .when(!actions.is_empty(), |body| {
                body.child(div().flex().flex_wrap().gap(px(8.)).children(actions))
            })
            .child(facts);
        card.child(top).child(body)
    }
}
