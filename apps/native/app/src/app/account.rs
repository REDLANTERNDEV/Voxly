//! The member's own chip in the dock, and the card it opens: their Status, and what they can
//! do with their Account.

use gpui::{
    AnyElement, App, ClipboardItem, Context, FocusHandle, FontWeight, Role, SharedString,
    WeakEntity, Window, div, prelude::*, px,
};
use voxly_client::ClientCommand;
use voxly_contract::people::{PresenceChoice, PresenceChoiceRequest, PresenceDuration, UserRole};

use super::Voxly;
use crate::{
    dates,
    parts::{
        Control, Focus,
        cards::{CardRow, Copied, Lead, section},
        layers::{self, Layer},
        marks,
        menu::{Item, Menu, Row},
        people::{self, Avatar, Presence, Whose, presence_word},
        place::Place,
    },
    settings::{language, look, say},
    web::{icons, words},
    words::{self as own, Word, fill},
};

pub(super) const ACCOUNT: &str = "account";
const STATUS: &str = "status";

/// How long a Status can be picked for, in minutes. Without any it stays.
const LASTS: [(Option<u32>, Word); 6] = [
    (Some(15), words::PRESENCE_FOR15M),
    (Some(60), words::PRESENCE_FOR1H),
    (Some(480), words::PRESENCE_FOR8H),
    (Some(1440), words::PRESENCE_FOR24H),
    (Some(4320), words::PRESENCE_FOR3D),
    (None, words::PRESENCE_FOREVER),
];

/// What opens over the page about the member themselves.
pub(super) struct Account {
    pub chip: FocusHandle,
    place: Place,
}

impl Account {
    pub fn new(cx: &mut App) -> Self {
        Self {
            chip: cx.focus_handle(),
            place: Place::default(),
        }
    }
}

impl Voxly {
    /// The member's name in the open Server, or else that of their Account.
    pub(super) fn own_name(&self) -> SharedString {
        let account = self.workspace.account();
        let here = self.workspace.person(&account.id);
        let name = here.map_or(account.nickname.clone(), |me| me.user.nickname.clone());
        name.into()
    }

    /// Who the member is, and how others see them.
    pub(super) fn chip(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let name = self.own_name();
        let presence = self.workspace.presence();
        let status = say(presence_word(presence), cx);
        let open = layers::is_open(&ACCOUNT.into(), window, cx);
        let avatar = Avatar {
            whose: Whose::Account {
                id: &self.workspace.account().id,
                name: &name,
            },
            size: 30.,
            speaking: false,
            presence: Some(presence),
            behind: look.rail_bg,
        };
        Control {
            look,
            id: "account-chip".into(),
            role: Role::Button,
            name: fill(say(words::SHELL_ACCOUNT_MENU, cx), "nickname", &name).into(),
            radius: 10.,
            border: 0.,
            disabled: false,
            focus: Focus::Outline,
            handle: Some(self.account.chip.clone()),
        }
        .build(window, cx)
        .aria_description(status)
        .aria_expanded(open)
        .flex_1()
        .min_w_0()
        .pl(px(4.))
        .pr(px(8.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(8.))
        .when(open, |chip| chip.bg(look.surface_2))
        .hover(|style| style.bg(look.surface_2))
        .child(
            // As wide as the dock, which the card lies over.
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(-9.))
                .right(px(-9.))
                .child(self.account.place.mark()),
        )
        .child(avatar.draw(look, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(17.5))
                        .font_weight(FontWeight(600.))
                        .truncate()
                        .child(name),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(look.muted)
                        .truncate()
                        .child(status),
                ),
        )
        .on_click(cx.listener(|this, _, window, cx| this.open_account(window, cx)))
        .into_any_element()
    }

    fn open_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let voxly = cx.weak_entity();
        let card = cx.new(|_| AccountCard {
            voxly: voxly.clone(),
            status: Place::default(),
            copied: Copied::default(),
        });
        let name = move |cx: &App| {
            let name = voxly.upgrade().map(|voxly| voxly.read(cx).own_name());
            let name = name.unwrap_or_default();
            fill(say(words::SHELL_ACCOUNT_MENU, cx), "nickname", &name).into()
        };
        Layer::popover(ACCOUNT, name, &self.account.place, card, cx)
            .back_to(&self.account.chip)
            .open(window, cx);
    }

    /// What only the web can do so far, at the Installation that is open.
    fn open_in_browser(&self, path: &str, cx: &App) {
        if let Some(address) = &self.open {
            cx.open_url(&format!("{}{path}", address.origin()));
        }
    }
}

struct AccountCard {
    voxly: WeakEntity<Voxly>,
    /// The row that opens the menu.
    status: Place,
    copied: Copied,
}

impl AccountCard {
    /// Something that has a place of its own: the card goes first, and the chip gets the
    /// focus back.
    fn instead(
        &self,
        act: impl Fn(&mut Voxly, &mut Window, &mut Context<Voxly>) + 'static,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
        let voxly = self.voxly.clone();
        move |_, window, cx| {
            layers::close(&ACCOUNT.into(), window, cx);
            let _ = voxly.update(cx, |voxly, cx| act(voxly, window, cx));
        }
    }

    fn open_status(&self, window: &mut Window, cx: &mut Context<Self>) {
        let voxly = self.voxly.clone();
        let rows = move |cx: &App| {
            let now = voxly.upgrade();
            let now = now.map(|voxly| voxly.read(cx).workspace.status().status.clone());
            statuses(&voxly, now.as_ref(), cx)
        };
        let place = self.status.clone();
        Menu::open_aside(STATUS, words::PRESENCE_STATUS_MENU, place, rows, window, cx);
    }
}

fn statuses(voxly: &WeakEntity<Voxly>, now: Option<&PresenceChoice>, cx: &App) -> Vec<Item> {
    let pick = |request: PresenceChoiceRequest| {
        let voxly = voxly.clone();
        move |window: &mut Window, cx: &mut App| {
            layers::close(&ACCOUNT.into(), window, cx);
            let _ = voxly.update(cx, |voxly, _| {
                voxly.send(ClientCommand::SetStatus(request.clone()));
            });
        }
    };
    type Lasting = fn(PresenceDuration) -> PresenceChoiceRequest;
    let lasting = |id: &'static str, presence, is: PresenceChoice, request: Lasting| {
        let rows = LASTS.map(|(minutes, word)| {
            let duration = match minutes {
                Some(duration_minutes) => PresenceDuration::Timed { duration_minutes },
                None => PresenceDuration::Indefinite,
            };
            Row::act(word.en, say(word, cx), pick(request(duration))).into()
        });
        Row::more(id, say(presence_word(presence), cx), rows.into())
            .presence(presence)
            .picked(now == Some(&is))
    };
    let online = say(presence_word(Presence::Online), cx);
    vec![
        Row::act("online", online, pick(PresenceChoiceRequest::Online))
            .presence(Presence::Online)
            .picked(now == Some(&PresenceChoice::Online))
            .into(),
        lasting("idle", Presence::Idle, PresenceChoice::Idle, |duration| {
            PresenceChoiceRequest::Idle { duration }
        })
        .into(),
        lasting(
            "dnd",
            Presence::DoNotDisturb,
            PresenceChoice::Dnd,
            |duration| PresenceChoiceRequest::Dnd { duration },
        )
        .detail(say(words::PRESENCE_DND_DESCRIPTION, cx))
        .into(),
        lasting(
            "invisible",
            Presence::Invisible,
            PresenceChoice::Invisible,
            |duration| PresenceChoiceRequest::Invisible { duration },
        )
        .detail(say(words::PRESENCE_INVISIBLE_DESCRIPTION, cx))
        .into(),
    ]
}

impl Render for AccountCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let card = div().w(px(288.)).p(px(12.)).flex().flex_col().gap(px(10.));
        let Some(entity) = self.voxly.upgrade() else {
            return card;
        };
        let voxly = entity.read(cx);
        let workspace = &voxly.workspace;
        let account = workspace.account();
        let me = workspace.person(&account.id);
        let code = me.as_ref().and_then(|me| me.user.mention_code.clone());
        let code = code.map(|code| format!("#{code}"));
        let roles = me.as_ref().map(|me| voxly.role_labels(me, cx));
        let roles = roles.unwrap_or_default();
        let is_owner = account.role == UserRole::Owner;
        let presence = workspace.presence();
        let name = voxly.own_name();
        let place = voxly.open.as_ref();
        let place = place.map(|address| voxly.entry.read(cx).title_of(address));
        // The nickname last, since anything may be in one.
        let signed_in = say(own::SIGNED_IN_AS, cx);
        let signed_in = fill(signed_in, "name", &place.unwrap_or_default());
        let signed_in = SharedString::from(fill(&signed_in, "nickname", &account.nickname));
        let owner_page = is_owner.then(|| workspace.server()).flatten();
        let owner_page = owner_page.map(|server| format!("/app/server/{}/owner", server.id));
        let until = workspace.status().until.as_deref();
        let until = until.and_then(|until| dates::weekday_and_time(until, language(cx)));
        let until = until.map(|time| fill(say(words::PRESENCE_UNTIL, cx), "time", &time).into());
        let signing_out = voxly.signing_out;
        let updates = voxly.updates.read(cx);
        let notice = updates.notice().filter(|(_, wrong)| !wrong);
        let installing = updates.is_installing();

        let avatar = Avatar {
            whose: Whose::Account {
                id: &account.id,
                name: &name,
            },
            size: 52.,
            speaking: false,
            presence: Some(presence),
            behind: look.surface,
        };
        let head = div()
            .px(px(2.))
            .pt(px(2.))
            .pb(px(4.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(avatar.draw(look, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .id("own-name")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label(name.clone())
                            .text_size(px(16.))
                            .line_height(px(19.2))
                            .font_weight(FontWeight::BOLD)
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(look.muted)
                            .children(code.clone().map(|code| {
                                let family = crate::settings::fonts(cx).code.clone();
                                div().font_family(family).child(code)
                            }))
                            .when(is_owner, |line| {
                                line.child(marks::tag(look, say(words::COMMON_OWNER, cx)))
                            }),
                    )
                    .when(!roles.is_empty(), |head| {
                        head.child(people::role_labels(look, roles, cx))
                    }),
            );
        let who = div()
            .id("signed-in")
            .role(Role::Label)
            .aria_label(signed_in.clone())
            .px(px(2.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(look.muted)
            .child(signed_in);

        let status = CardRow::new(
            look,
            "status",
            Lead::Presence(presence),
            say(presence_word(presence), cx),
            cx.listener(|this, _, window, cx| this.open_status(window, cx)),
        )
        .detail(until)
        .opens(layers::is_open(&STATUS.into(), window, cx), &self.status);
        let icon = |glyph| Lead::Icon(glyph);
        let edit = CardRow::new(
            look,
            "edit-profile",
            icon(icons::EDIT),
            say(words::SHELL_EDIT_PROFILE, cx),
            self.instead(Voxly::open_nicknames),
        );
        let sound = CardRow::new(
            look,
            "sound",
            icon(icons::HEADSET),
            say(words::SETTINGS_AUDIO, cx),
            self.instead(Voxly::open_sound),
        );
        let shortcuts = CardRow::new(
            look,
            "shortcuts",
            icon(icons::KEYBOARD),
            say(words::SETTINGS_SHORTCUTS, cx),
            self.instead(Voxly::open_shortcuts),
        );
        let in_browser = |id: &'static str, glyph, word: Word, path: String| {
            let open = self.instead(move |voxly, _, cx| voxly.open_in_browser(&path, cx));
            CardRow::new(look, id, icon(glyph), say(word, cx), open)
                .note(Some(say(own::IN_BROWSER, cx)))
        };
        let settings = in_browser("settings", icons::GEAR, words::SETTINGS_OPEN, "/app".into());
        let owner =
            owner_page.map(|path| in_browser("owner", icons::SHIELD, words::OWNER_PANEL, path));
        let said = self.copied.is_new();
        let said = said.then(|| say(words::SHELL_MENTION_CODE_COPIED, cx));
        let copy = code.map(|code| {
            CardRow::new(
                look,
                "copy-code",
                icon(icons::COPY),
                say(words::SHELL_COPY_MENTION_CODE, cx),
                cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                    this.copied = Copied::now(cx, |this: &mut Self| &mut this.copied);
                }),
            )
            .note(said)
        });
        let sign_out = CardRow::new(
            look,
            "sign-out",
            icon(icons::LEAVE),
            say(words::COMMON_LOGOUT, cx),
            self.instead(Voxly::ask_sign_out),
        )
        .danger()
        .disabled(signing_out);
        let update = notice.map(|notice| {
            let show = self.instead(Voxly::show_update);
            let icon = icon(icons::REFRESH);
            CardRow::new(look, "update", icon, say(notice.0, cx), show).disabled(installing)
        });
        let rows = [
            Some(status),
            Some(edit),
            Some(sound),
            Some(shortcuts),
            Some(settings),
            owner,
            update,
        ];
        card.child(head)
            .child(who)
            .child(section(look, rows.into_iter().flatten()))
            .child(section(look, copy.into_iter().chain([sign_out])))
    }
}
