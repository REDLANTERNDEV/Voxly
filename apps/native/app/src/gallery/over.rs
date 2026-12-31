//! Fields, and what opens over the page: menus, popovers and dialogs. Everything here can
//! be tried out.

use std::{rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Role, Task, Window, div, prelude::*, px,
};

use super::{DIALOGS, FIELDS, Gallery, LONG_NAME, MENUS, SERVER, WHO, nothing, row};
use crate::{
    look::Look,
    parts::{
        Control, Focus,
        buttons::{Button, IconButton, Tone},
        cards::{self, CardRow, Lead},
        dialogs::{Question, Rename, Titled},
        field::{Field, Kind},
        layers::{self, Layer, Weight},
        menu::{Item, Menu, Row},
        pages::{SECTION, card, heading, quiet},
        people::Presence,
        picker::Picker,
        place::Place,
        unsaved::{Saving, Unsaved, UnsavedBar},
    },
    settings::{Said, look, say},
    web::{icons, look::ROLE_COLOURS, words},
    words::{Word, fill},
};

pub struct Over {
    fields: [Entity<Field>; 4],
    /// Without their label: the small one of a search, and one with a button in it.
    bare: [Entity<Field>; 2],
    /// Which Roles the person has, and what they are called.
    held: [bool; 2],
    /// How loud the person is.
    volume: u32,
    name: String,
    channel: String,
    menu: Place,
    popover: Place,
    status: Place,
    choices: Place,
    aside: Place,
    /// The buttons of the first two.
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
        let bare = |label, window: &mut Window, cx: &mut Context<Field>| {
            Field::new(Kind::Line, label, window, cx)
                .hint_with(label)
                .bare()
        };
        let bare = [
            cx.new(|cx| bare(words::MEMBER_SEARCH, window, cx).small()),
            cx.new(|cx| {
                let mut field = bare(words::MEMBER_NICKNAME_LABEL, window, cx).keep_free(29.);
                field.set_saved(&[LONG_NAME; 2].join(" "), cx);
                field
            }),
        ];
        let refused = cx.new(|_| Unsaved::default());
        Unsaved::may_leave(&refused, true, cx);
        Self {
            fields,
            bare,
            held: [true, false],
            volume: 130,
            name: WHO.into(),
            channel: "genel".into(),
            menu: Place::default(),
            popover: Place::default(),
            status: Place::default(),
            choices: Place::default(),
            aside: Place::default(),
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
        let shown =
            ["member", "card", "statuses"].map(|key| layers::is_open(&key.into(), window, cx));
        let clear = Control {
            look,
            id: "clear".into(),
            role: Role::Button,
            name: say(words::COMMON_CLOSE, cx).into(),
            radius: 6.,
            border: 0.,
            disabled: false,
            focus: Focus::Inside,
            handle: None,
        };
        let clear = clear
            .build(window, cx)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .child(icons::CLOSE.draw(15., look.muted));
        let clear = div().absolute().right(px(6.)).top(px(7.5)).child(clear);
        let picked = words::AUDIO_MICROPHONE;
        let choices = Picker {
            key: "choices",
            name: picked,
            picked: say(picked, cx).into(),
            value: None,
            place: self.choices.clone(),
        };
        // The web leaves the list itself to the browser.
        let rows = move |cx: &App| {
            let sounds = words::AUDIO_NOTIFICATION_SOUNDS;
            let choice = |label: Word| {
                let row = Row::act(label.en, say(label, cx), |_, _| ());
                row.picked(label.en == picked.en).into()
            };
            [picked, words::AUDIO_OUTPUT, sounds].map(choice).into()
        };
        let choices = choices.draw(look, rows, window, cx);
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
        let status = {
            let this = this.clone();
            let label = say(words::PRESENCE_DND, cx);
            let lead = Lead::Presence(Presence::DoNotDisturb);
            let status = CardRow::new(look, "status", lead, label, move |_, window, cx| {
                Self::status(&this, window, cx)
            });
            let status = status.opens(shown[2], &self.status);
            div().w(px(264.)).child(cards::section(look, [status]))
        };
        let with_place = |button: Button, place: &Place| {
            let place = place.mark();
            div()
                .relative()
                .child(button)
                .child(place)
                .into_any_element()
        };
        let aside = opener("aside", words::MEMBER_NICKNAME_LABEL, Self::aside);
        let [search, kept] = self.bare.clone();
        let bare = [
            div().w(px(220.)).child(search),
            div().relative().w(px(220.)).child(kept).child(clear),
        ];
        let copy = say(words::SERVER_DELETE_COPY, cx);
        let title = say(words::PROFILE_SERVER_NICKNAMES, cx);
        let page = [
            heading("page", say(words::PROFILE_TITLE, cx), 2, 18., cx).into_any_element(),
            div()
                .w(px(360.))
                .child(heading("section", title, SECTION, 15., cx))
                .child(quiet(look, copy).mt(px(4.)))
                .into_any_element(),
            card(look)
                .w(px(360.))
                .child(quiet(look, copy))
                .into_any_element(),
        ];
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
            row(look, "field, bare", bare),
            row(look, "page", page),
            row(
                look,
                MENUS,
                [
                    person.into_any_element(),
                    with_place(popover, &self.popover),
                    status.into_any_element(),
                    div().w(px(200.)).child(choices).into_any_element(),
                    with_place(aside, &self.aside),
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
                    opener("wide", words::PROFILE_TITLE, |_, window, cx| {
                        let close = cx.focus_handle();
                        let page = cx.new(|_| Wide(close.clone()));
                        Layer::dialog("wide", words::PROFILE_TITLE, Weight::Wide, page, cx)
                            .first(&close)
                            .open(window, cx);
                    }),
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

    /// To the side of a row, each with a mark, and the one that holds now.
    fn status(this: &Entity<Gallery>, window: &mut Window, cx: &mut App) {
        let place = this.read(cx).over.status.clone();
        let rows = |cx: &App| {
            let lasting = |id: &'static str, presence, label, detail: Option<Word>| {
                let hour = say(words::PRESENCE_FOR1H, cx);
                let rows = vec![Row::act("hour", hour, |_, _| ()).into()];
                let row = Row::more(id, say(label, cx), rows)
                    .presence(presence)
                    .picked(id == "dnd");
                match detail {
                    Some(detail) => row.detail(say(detail, cx)).into(),
                    None => row.into(),
                }
            };
            let online = say(words::PRESENCE_ONLINE, cx);
            let dnd = Some(words::PRESENCE_DND_DESCRIPTION);
            let invisible = Some(words::PRESENCE_INVISIBLE_DESCRIPTION);
            vec![
                Row::act("online", online, |_, _| ())
                    .presence(Presence::Online)
                    .picked(false)
                    .into(),
                lasting("idle", Presence::Idle, words::PRESENCE_IDLE, None),
                lasting("dnd", Presence::DoNotDisturb, words::PRESENCE_DND, dnd),
                lasting(
                    "invisible",
                    Presence::Invisible,
                    words::PRESENCE_INVISIBLE,
                    invisible,
                ),
            ]
        };
        let name = words::PRESENCE_STATUS_MENU;
        Menu::open_aside("statuses", name, place, rows, window, cx);
    }

    fn aside(this: &Entity<Gallery>, window: &mut Window, cx: &mut App) {
        let place = this.read(cx).over.aside.clone();
        let card = cx.new(|_| Beside);
        Layer::popover("beside", words::MEMBER_NICKNAME_LABEL, &place, card, cx)
            .aside()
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

struct Beside;

impl Render for Beside {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(240.))
            .p(px(14.))
            .child(say(words::SERVER_DELETE_COPY, cx))
    }
}

/// Its title and its button to close, which such a dialog draws itself.
struct Wide(FocusHandle);

impl Render for Wide {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let title = say(words::PROFILE_TITLE, cx);
        let label = say(words::COMMON_CLOSE, cx);
        let close = IconButton::new(look, "close", label, icons::CLOSE, |_, window, cx| {
            layers::leave(window, cx);
        });
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .pl(px(24.))
            .pr(px(16.))
            .pt(px(14.))
            .pb(px(12.))
            .child(heading("title", title, 2, 18., cx))
            .child(close.focus(&self.0));
        let copy = quiet(look, say(words::SERVER_DELETE_COPY, cx));
        div()
            .size_full()
            .child(head)
            .child(div().px(px(24.)).child(copy))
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
