//! Fields, and what opens over the page: menus, popovers and dialogs. Everything here can
//! be tried out.

use std::{rc::Rc, time::Duration};

use gpui::{AnyElement, App, Context, Entity, FocusHandle, Task, Window, div, prelude::*, px};

use super::{DIALOGS, FIELDS, Gallery, LONG_NAME, MENUS, SERVER, WHO, nothing, row};
use crate::{
    look::Look,
    parts::{
        buttons::{Button, IconButton, Tone},
        dialogs::{Question, Rename, Titled},
        field::{Field, Kind},
        layers::{self, Layer, Weight},
        menu::{Item, Menu, Row},
        place::Place,
        unsaved::{Saving, Unsaved, UnsavedBar},
    },
    settings::{Said, look, say},
    web::{icons, look::ROLE_COLOURS, words},
    words::{Word, fill},
};

pub struct Over {
    fields: [Entity<Field>; 4],
    /// Which Roles the person has, and what they are called.
    held: [bool; 2],
    /// How loud the person is.
    volume: u32,
    name: String,
    channel: String,
    menu: Place,
    popover: Place,
    /// The buttons of both.
    openers: [FocusHandle; 2],
    /// Edited in the popover.
    nickname: Entity<Field>,
    unsaved: Entity<Unsaved>,
    refused: Entity<Unsaved>,
}

fn who(word: Word) -> Said {
    Said::from(move |cx: &App| fill(say(word, cx), "nickname", WHO).into())
}

impl Over {
    pub fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut field = |kind, label, text: &str| {
            cx.new(|cx| {
                let hint = |cx: &App| say(words::ROOM_CHAT_PLACEHOLDER, cx).into();
                let mut field = Field::new(kind, label, window, cx).hint_with(hint);
                field.set_saved(text, cx);
                field
            })
        };
        let long = words::SERVER_DELETE_COPY.tr;
        let fields = [
            field(Kind::Line, words::CHANNEL_NAME, ""),
            field(Kind::Line, words::MEMBER_NICKNAME_LABEL, LONG_NAME),
            field(Kind::Secret, words::SERVER_SETTINGS_ACCESS_LINKS, "ışık"),
            field(Kind::Lines, words::COMMON_TYPE_TO_CONFIRM, long),
        ];
        let nickname = field(Kind::Line, words::MEMBER_NICKNAME_LABEL, WHO);
        let refused = cx.new(|_| Unsaved::default());
        Unsaved::may_leave(&refused, true, cx);
        Self {
            fields,
            held: [true, false],
            volume: 130,
            name: WHO.into(),
            channel: "genel".into(),
            menu: Place::default(),
            popover: Place::default(),
            openers: [cx.focus_handle(), cx.focus_handle()],
            nickname,
            unsaved: cx.new(|_| Unsaved::default()),
            refused,
        }
    }

    pub fn rows(
        &self,
        look: &'static Look,
        window: &mut Window,
        cx: &mut Context<Gallery>,
    ) -> Vec<AnyElement> {
        let this = cx.entity();
        let shown = ["member", "card"].map(|key| layers::is_open(&key.into(), window, cx));
        let opener =
            |id: &'static str, label: Word, open: fn(&Entity<Gallery>, &mut Window, &mut App)| {
                let this = this.clone();
                Button::new(
                    look,
                    id,
                    say(label, cx),
                    Tone::Ghost,
                    move |_, window, cx| {
                        open(&this, window, cx);
                    },
                )
            };
        let menu = IconButton::new(
            look,
            "menu",
            who(words::MEMBER_ACTIONS_FOR).now(cx),
            icons::MORE,
            {
                let this = this.clone();
                move |_, window, cx| Self::menu(&this, None, window, cx)
            },
        )
        .opens(shown[0])
        .focus(&self.openers[0]);
        let popover = opener("popover", words::PROFILE_CARD_OPEN, Self::popover)
            .opens(shown[1])
            .focus(&self.openers[1]);
        // Its other mouse button and menu key open the same menu.
        let person = {
            let (by_mouse, by_key) = (this.clone(), this.clone());
            div()
                .relative()
                .on_mouse_down(gpui::MouseButton::Right, move |event, window, cx| {
                    Self::menu(&by_mouse, Some(Place::at(event.position)), window, cx);
                })
                .on_key_down(move |event, window, cx| {
                    if layers::is_menu_key(event) {
                        Self::menu(&by_key, None, window, cx);
                    }
                })
                .child(menu)
                .child(self.menu.mark())
        };
        let widths = [180., 180., 180., 260.];
        let fields = self.fields.iter().zip(widths);
        let bars = [
            ("asks", &self.unsaved, false),
            ("refused", &self.refused, false),
            ("saving", &self.unsaved, true),
        ];
        let bars = bars.map(|(id, unsaved, now)| {
            let saving = Saving { now, can: true };
            let why = words::PROFILE_UNSAVED_BLOCKED;
            let bar = UnsavedBar::new(look, unsaved.read(cx), why, saving, nothing, nothing);
            div().id(id).w(px(320.)).child(bar).into_any_element()
        });
        vec![
            row(
                look,
                FIELDS,
                fields.map(|(field, width)| div().w(px(width)).child(field.clone())),
            ),
            row(
                look,
                MENUS,
                [
                    person.into_any_element(),
                    div()
                        .relative()
                        .child(popover)
                        .child(self.popover.mark())
                        .into_any_element(),
                ],
            ),
            row(
                look,
                DIALOGS,
                [
                    opener("nickname", words::MEMBER_CHANGE_NICKNAME, Self::nickname),
                    opener("channel", words::CHANNEL_RENAME, Self::channel),
                    opener("question", words::MEMBER_KICK, Self::kick),
                    opener("typed", words::SERVER_DELETE, Self::delete),
                    opener("titled", words::MUSIC_TITLE, |_, window, cx| {
                        let text = cx.new(|_| Text(words::SERVER_DELETE_COPY));
                        Titled::dialog("music", words::MUSIC_TITLE, text, cx).open(window, cx);
                    }),
                    opener(
                        "blocking",
                        words::CONNECTION_RECONNECTING,
                        |_, window, cx| {
                            let (key, title) = ("blocking", words::CONNECTION_RECONNECTING);
                            let text = cx.new(|_| Text(words::SERVER_DELETE_COPY));
                            Layer::dialog(key, title, Weight::Blocking, text, cx).open(window, cx);
                        },
                    ),
                ],
            ),
            row(look, "unsaved", bars),
        ]
    }

    fn menu(this: &Entity<Gallery>, at: Option<Place>, window: &mut Window, cx: &mut App) {
        let place = at.unwrap_or_else(|| this.read(cx).over.menu.clone());
        let name = who(words::MEMBER_ACTIONS_FOR);
        let this = this.clone();
        let items = move |cx: &App| Self::items(&this, cx);
        Menu::open("member", name, place, items, window, cx);
    }

    fn items(this: &Entity<Gallery>, cx: &App) -> Vec<Item> {
        let over = &this.read(cx).over;
        let role = |index: usize, name: Word| {
            let this = this.clone();
            let turn = move |on, _: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| {
                    this.over.held[index] = on;
                    cx.notify();
                });
            };
            Row::check(name.en, say(name, cx), over.held[index], turn)
                .dot(Some(ROLE_COLOURS[index * 3].1))
        };
        let fixed = |id: &'static str, name: Word, on, why| {
            Row::check(id, say(name, cx), on, |_, _, _| ())
                .dot(None)
                .locked(Some(say(why, cx)))
        };
        let roles = vec![
            role(0, words::ROLE_RECRUITER).into(),
            role(1, words::AUDIO_NOTIFICATION_SOUNDS).into(),
            fixed(
                "admin",
                words::ROLE_ADMIN,
                false,
                words::ROLE_LOCK_OWNER_ONLY,
            )
            .into(),
            Item::Separator,
            fixed(
                "everyone",
                words::ROLE_EVERYONE,
                true,
                words::ROLE_LOCK_EVERYONE,
            )
            .into(),
        ];
        let open =
            |id: &'static str, label: Word, open: fn(&Entity<Gallery>, &mut Window, &mut App)| {
                let this = this.clone();
                Row::act(id, say(label, cx), move |window, cx| {
                    open(&this, window, cx)
                })
            };
        let volume = fill(say(words::VOICE_MEMBER_VOLUME, cx), "nickname", WHO);
        let this = this.clone();
        let volume = Row::level("volume", volume, (over.volume, 200), move |to, _, cx| {
            this.update(cx, |this, cx| {
                this.over.volume = to;
                cx.notify();
            });
        });
        vec![
            open("profile", words::PROFILE_CARD_OPEN, Self::popover)
                .icon(icons::PROFILE)
                .into(),
            Item::Separator,
            volume.icon(icons::VOLUME).into(),
            Item::Separator,
            open("nickname", words::MEMBER_CHANGE_NICKNAME, Self::nickname)
                .icon(icons::EDIT)
                .into(),
            Item::Separator,
            Row::more("roles", say(words::MEMBER_ROLES, cx), roles)
                .detail(say(words::ROLE_RECRUITER, cx))
                .into(),
            Row::act("disconnect", say(words::MEMBER_DISCONNECT, cx), |_, _| ())
                .disabled(true)
                .into(),
            Item::Separator,
            open("kick", words::MEMBER_KICK, Self::kick)
                .icon(icons::TRASH)
                .danger()
                .into(),
        ]
    }

    fn popover(this: &Entity<Gallery>, window: &mut Window, cx: &mut App) {
        let over = &this.read(cx).over;
        let (place, nickname) = (over.popover.clone(), over.nickname.clone());
        let (first, back) = (nickname.read(cx).handle(), over.openers[1].clone());
        let unsaved = cx.new(|_| Unsaved::default());
        let card = cx.new(|cx| {
            cx.observe(&nickname, |_, _, cx| cx.notify()).detach();
            cx.observe(&unsaved, |_, _, cx| cx.notify()).detach();
            Card {
                nickname: nickname.clone(),
                unsaved: unsaved.clone(),
            }
        });
        Layer::popover("card", words::PROFILE_CARD_OPEN, &place, card, cx)
            .guarded(move |_, cx| {
                let edited = nickname.read(cx).edited();
                Unsaved::may_leave(&unsaved, edited, cx)
            })
            .first(&first)
            // It hangs from there, also when the menu opened it.
            .back_to(&back)
            .open(window, cx);
    }

    /// As if a server took a moment.
    fn answered(cx: &mut App) -> Task<bool> {
        let moment = cx.background_executor().timer(Duration::from_millis(600));
        cx.background_spawn(async move {
            moment.await;
            true
        })
    }

    fn nickname(this: &Entity<Gallery>, window: &mut Window, cx: &mut App) {
        let (now, this) = (this.read(cx).over.name.clone(), this.clone());
        Rename {
            title: words::MEMBER_CHANGE_NICKNAME,
            label: words::MEMBER_NICKNAME_LABEL,
            confirm: words::MEMBER_CHANGE_NICKNAME,
            length: (2, 32),
            wrong_length: words::MEMBER_NICKNAME_LENGTH,
            hint: true,
            failed: words::MEMBER_NICKNAME_UPDATE_FAILED,
            save: Rc::new(move |name, _, cx| {
                this.update(cx, |this, _| this.over.name = name);
                Self::answered(cx)
            }),
        }
        .dialog("nickname", &now, window, cx)
        .open(window, cx);
    }

    fn channel(this: &Entity<Gallery>, window: &mut Window, cx: &mut App) {
        let (now, this) = (this.read(cx).over.channel.clone(), this.clone());
        Rename {
            title: words::CHANNEL_RENAME,
            label: words::CHANNEL_NAME,
            confirm: words::COMMON_SAVE,
            length: (2, 64),
            wrong_length: words::CHANNEL_NAME_LENGTH,
            hint: false,
            failed: words::CHANNEL_RENAME_FAILED,
            save: Rc::new(move |name, _, cx| {
                this.update(cx, |this, _| this.over.channel = name);
                Self::answered(cx)
            }),
        }
        .dialog("channel", &now, window, cx)
        .open(window, cx);
    }

    fn kick(this: &Entity<Gallery>, window: &mut Window, cx: &mut App) {
        let person = this.read(cx).over.openers[0].clone();
        Question {
            title: who(words::MEMBER_KICK_TITLE),
            copy: words::MEMBER_KICK_COPY.into(),
            confirm: words::MEMBER_KICK.into(),
            tone: Tone::Danger,
            typed: None,
            act: Rc::new(|_, _| ()),
        }
        .dialog("kick", window, cx)
        // What asked may go with the person.
        .otherwise(&person)
        .open(window, cx);
    }

    fn delete(_: &Entity<Gallery>, window: &mut Window, cx: &mut App) {
        let server = SERVER;
        Question {
            title: Said::from(move |cx: &App| {
                fill(say(words::SERVER_DELETE_TITLE, cx), "server", server).into()
            }),
            copy: words::SERVER_DELETE_COPY.into(),
            confirm: words::SERVER_DELETE.into(),
            tone: Tone::Danger,
            typed: Some(server.into()),
            act: Rc::new(|_, _| ()),
        }
        .dialog("delete", window, cx)
        .open(window, cx);
    }
}

struct Text(Word);

impl Render for Text {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().child(say(self.0, cx))
    }
}

/// What the popover holds: something to change, which has to be saved or reset.
struct Card {
    nickname: Entity<Field>,
    unsaved: Entity<Unsaved>,
}

impl Card {
    fn settle(
        &mut self,
        act: impl FnOnce(&mut Field, &mut Context<Field>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.nickname.update(cx, act);
        self.unsaved.update(cx, |unsaved, cx| unsaved.settle(cx));
        // The bar goes, and its buttons with it.
        self.nickname
            .update(cx, |field, cx| field.focus(window, cx));
    }
}

impl Render for Card {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let edited = self.nickname.read(cx).edited();
        div()
            .w(px(320.))
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(self.nickname.clone())
            .when(edited, |card| {
                card.child(UnsavedBar::new(
                    look,
                    self.unsaved.read(cx),
                    words::PROFILE_UNSAVED_BLOCKED,
                    Saving {
                        now: false,
                        can: self.nickname.read(cx).trimmed().encode_utf16().count() >= 2,
                    },
                    cx.listener(|this, _, window, cx| {
                        this.settle(|field, cx| field.reset(cx), window, cx);
                    }),
                    cx.listener(|this, _, window, cx| {
                        let save = |field: &mut Field, cx: &mut Context<Field>| {
                            let text = field.trimmed().to_string();
                            field.set(&text, cx);
                        };
                        this.settle(save, window, cx);
                    }),
                ))
            })
    }
}
