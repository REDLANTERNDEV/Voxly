//! How the member is called in each of their Servers. What they have written is kept until
//! they save or reset it, whatever way out they try.

use futures_util::future::join_all;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, FontWeight, Role, SharedString, Task,
    WeakEntity, Window, div, prelude::*, px,
};
use tokio::sync::oneshot;
use voxly_client::ClientCommand;
use voxly_contract::{people::UserRole, rooms::JoinedServer};

use super::{Voxly, rail::named};
use crate::{
    look::{Look, initial},
    parts::{
        Control, Focus,
        buttons::{Button, IconButton, Tone},
        cards::face,
        field::{Field, Kind, Submitted},
        layers::{self, Layer, Weight},
        marks,
        people::{presence_mark, presence_word},
        scrollbar::Scrollbar,
        scrolled::Scrolled,
        unsaved::{Saving, Unsaved, UnsavedBar},
    },
    settings::{fonts, language, look, say},
    web::{icons, words},
    words::fill,
};

pub(super) const NICKNAMES: &str = "nicknames";

/// In UTF-16 units, as the server counts them.
const LENGTH: std::ops::RangeInclusive<usize> = 2..=32;

struct Row {
    server: JoinedServer,
    field: Entity<Field>,
    /// The server did not take what is written.
    failed: bool,
    /// The window has this Server too. One that then goes, goes here as well.
    is_known: bool,
    /// What the server was last asked to take.
    sent: Option<String>,
}

impl Row {
    /// Nothing written means the account nickname.
    fn wanted(&self, cx: &App) -> Option<String> {
        let text = self.field.read(cx).trimmed();
        (!text.is_empty()).then(|| text.to_owned())
    }

    fn is_changed(&self, cx: &App) -> bool {
        self.wanted(cx) != self.server.nickname
    }

    fn fits(&self, cx: &App) -> bool {
        let wanted = self.wanted(cx);
        wanted.is_none_or(|text| LENGTH.contains(&text.encode_utf16().count()))
    }
}

enum Rows {
    Waiting,
    Failed,
    Here(Vec<Row>),
}

pub(super) struct Nicknames {
    voxly: WeakEntity<Voxly>,
    rows: Rows,
    /// The Server whose name the preview shows.
    previewed: String,
    unsaved: Entity<Unsaved>,
    saving: Option<Task<()>>,
    asking: Option<Task<()>>,
    scrolled: Scrolled,
    close: FocusHandle,
}

impl Voxly {
    /// The dialog again if there is something unsaved in it, and else a new one.
    pub(super) fn open_nicknames(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kept = self.nicknames.clone();
        let nicknames = kept.unwrap_or_else(|| {
            let server = self.workspace.server();
            let previewed = server.map(|server| server.id.clone()).unwrap_or_default();
            let voxly = cx.entity();
            let new = cx.new(|cx| {
                let watched = cx.observe(&voxly, |this: &mut Nicknames, voxly, cx| {
                    this.forget_lost(&voxly, cx);
                });
                watched.detach();
                Nicknames {
                    voxly: voxly.downgrade(),
                    rows: Rows::Waiting,
                    previewed,
                    unsaved: cx.new(|_| Unsaved::default()),
                    saving: None,
                    asking: None,
                    scrolled: Scrolled::default(),
                    close: cx.focus_handle(),
                }
            });
            let asks = new.clone();
            // It needs this window's client, which is busy with the press.
            window.defer(cx, move |window, cx| {
                asks.update(cx, |this, cx| this.ask(window, cx));
            });
            new
        });
        self.nicknames = Some(nicknames.clone());
        let first = nicknames.read(cx).close.clone();
        let voxly = cx.weak_entity();
        Layer::dialog(
            NICKNAMES,
            words::PROFILE_TITLE,
            Weight::Wide,
            nicknames.clone(),
            cx,
        )
        .first(&first)
        .otherwise(&self.account.chip)
        .guarded(move |_, cx| {
            let may = nicknames.update(cx, |this, cx| this.may_leave(cx));
            if may {
                let _ = voxly.update(cx, |voxly, _| voxly.nicknames = None);
            }
            may
        })
        .open(window, cx);
    }

    /// On the way Home, which is always open: what is unsaved waits for the way back.
    pub(super) fn put_nicknames_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        layers::close(&NICKNAMES.into(), window, cx);
        let edited = |it: &Entity<Nicknames>| it.read(cx).is_edited(cx);
        self.nicknames = self.nicknames.take().filter(edited);
    }

    /// They were saved after all, on Home.
    fn nicknames_are_settled(&mut self, cx: &mut Context<Self>) {
        self.nicknames = None;
        self.tell_entry(cx);
    }

    /// Whether the window may close: not with nicknames in it that are nowhere else. Where the
    /// member cannot see them, they are asked.
    pub(super) fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(nicknames) = self.nicknames.clone() else {
            return true;
        };
        let covered = self.workspace.connection().blocked;
        if !self.looking_around && !covered {
            return nicknames.update(cx, |this, cx| this.may_leave(cx));
        }
        if !nicknames.read(cx).is_edited(cx) {
            return true;
        }
        if !self.looking_around {
            self.go_home(window, cx);
        }
        self.entry.update(cx, |entry, cx| {
            entry.ask_about_unsaved(|_, window, _| window.remove_window(), window, cx);
        });
        false
    }
}

impl Nicknames {
    fn rows(&self) -> &[Row] {
        match &self.rows {
            Rows::Here(rows) => rows,
            _ => &[],
        }
    }

    fn is_edited(&self, cx: &App) -> bool {
        self.rows().iter().any(|row| row.is_changed(cx))
    }

    fn may_leave(&mut self, cx: &mut Context<Self>) -> bool {
        let unsaved = self.unsaved.clone();
        Unsaved::may_leave(&unsaved, self.saving.is_some() || self.is_edited(cx), cx)
    }

    /// Asked of the server and not of the window, which knows only how the member is called
    /// in the end, and not whether they chose that name there.
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rows = Rows::Waiting;
        let (answer, told) = oneshot::channel();
        let _ = self
            .voxly
            .update(cx, |voxly, _| voxly.send(ClientCommand::AskServers(answer)));
        self.asking = Some(cx.spawn_in(window, async move |this, cx| {
            let servers = told.await.ok().flatten();
            let _ = this.update_in(cx, |this, window, cx| {
                this.rows = match servers {
                    None => Rows::Failed,
                    Some(servers) => {
                        let rows = servers.into_iter();
                        Rows::Here(rows.map(|server| Self::row(server, window, cx)).collect())
                    }
                };
                if let Some(voxly) = this.voxly.upgrade() {
                    this.forget_lost(&voxly, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn row(server: JoinedServer, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let name = server.name.clone();
        let label = move |cx: &App| {
            let label = say(words::PROFILE_NICKNAME_FOR, cx);
            SharedString::from(fill(label, "server", &name))
        };
        let this = cx.weak_entity();
        let account = move |cx: &App| {
            let voxly = this
                .upgrade()
                .and_then(|this| this.read(cx).voxly.upgrade());
            let voxly = voxly.map(|voxly| voxly.read(cx).workspace.account().nickname.clone());
            SharedString::from(voxly.unwrap_or_default())
        };
        let field = cx.new(|cx| {
            let field = Field::new(Kind::Line, label, window, cx);
            let mut field = field.hint_with(account).bare().keep_free(29.);
            field.set(server.nickname.as_deref().unwrap_or_default(), cx);
            field
        });
        let handle = field.read(cx).handle();
        let id = server.id.clone();
        cx.on_focus(&handle, window, move |this, _, cx| {
            this.previewed.clone_from(&id);
            cx.notify();
        })
        .detach();
        let id = server.id.clone();
        cx.observe(&field, move |this, field, cx| {
            // What did not get through is no longer what is written.
            if let Rows::Here(rows) = &mut this.rows
                && let Some(row) = rows.iter_mut().find(|row| row.server.id == id)
                && row.failed
                && this.saving.is_none()
                && row.sent.as_deref() != Some(field.read(cx).trimmed())
            {
                row.failed = false;
            }
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&field, window, |this, _, _: &Submitted, window, cx| {
            this.save(window, cx);
        })
        .detach();
        Row {
            server,
            field,
            failed: false,
            is_known: false,
            sent: None,
        }
    }

    /// Nothing names a Server that the member is no longer in.
    fn forget_lost(&mut self, voxly: &Entity<Voxly>, cx: &mut Context<Self>) {
        if let Rows::Here(rows) = &mut self.rows {
            let known = voxly.read(cx).workspace.servers();
            rows.retain_mut(|row| {
                let is_there = known.iter().any(|server| server.id == row.server.id);
                let is_lost = row.is_known && !is_there;
                row.is_known = is_there;
                !is_lost
            });
        }
        cx.notify();
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Rows::Here(rows) = &mut self.rows {
            for row in rows {
                row.failed = false;
                row.field.update(cx, |field, cx| field.reset(cx));
            }
        }
        self.settled(window, cx);
    }

    /// The bar goes, and its buttons with it.
    fn settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.unsaved.update(cx, |unsaved, cx| unsaved.settle(cx));
        let rows = self.rows().iter();
        let mut rows = rows.filter(|row| row.server.id == self.previewed);
        let previewed = rows.next().map(|row| row.field.read(cx).handle());
        if layers::is_open(&NICKNAMES.into(), window, cx) {
            window.focus(&previewed.unwrap_or(self.close.clone()), cx);
        } else {
            let _ = self.voxly.update(cx, Voxly::nicknames_are_settled);
        }
        cx.notify();
    }

    /// Every change by itself: what one Server does not take is left to try again.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.rows().iter().filter(|row| row.is_changed(cx));
        let changed: Vec<_> = changed.collect();
        if self.saving.is_some() || changed.is_empty() || !changed.iter().all(|row| row.fits(cx)) {
            return;
        }
        let asked = changed.into_iter().map(|row| {
            let (answer, told) = oneshot::channel();
            let (server, nickname) = (row.server.id.clone(), row.wanted(cx));
            let command = ClientCommand::SetNickname {
                server: server.clone(),
                nickname: nickname.clone(),
                answer,
            };
            (command, async move {
                (server, nickname, told.await.unwrap_or(false))
            })
        });
        let (commands, answers): (Vec<_>, Vec<_>) = asked.unzip();
        let _ = self.voxly.update(cx, |voxly, _| {
            for command in commands {
                voxly.send(command);
            }
        });
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            let answers = join_all(answers).await;
            let _ = this.update_in(cx, |this, window, cx| this.saved(answers, window, cx));
        }));
        cx.notify();
    }

    fn saved(
        &mut self,
        answers: Vec<(String, Option<String>, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = None;
        if let Rows::Here(rows) = &mut self.rows {
            for (server, nickname, is_saved) in answers {
                let Some(row) = rows.iter_mut().find(|row| row.server.id == server) else {
                    continue;
                };
                row.failed = !is_saved;
                row.sent = Some(nickname.clone().unwrap_or_default());
                if is_saved {
                    // What was written meanwhile stays, and is unsaved.
                    let as_sent = row.wanted(cx) == nickname;
                    let text = nickname.clone().unwrap_or_default();
                    row.server.nickname = nickname;
                    row.field.update(cx, |field, cx| {
                        if as_sent {
                            field.set(&text, cx);
                        } else {
                            field.set_saved(&text, cx);
                        }
                    });
                }
            }
        }
        if self.is_edited(cx) {
            cx.notify();
        } else {
            self.settled(window, cx);
        }
    }
}

impl Render for Nicknames {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let title = say(words::PROFILE_TITLE, cx);
        let close = IconButton::new(
            look,
            "close",
            say(words::COMMON_CLOSE, cx),
            icons::CLOSE,
            |_, window, cx| {
                layers::leave(window, cx);
            },
        )
        .focus(&self.close);
        let head = div()
            .flex_none()
            .pl(px(24.))
            .pr(px(16.))
            .pt(px(14.))
            .pb(px(12.))
            .flex()
            .items_center()
            .justify_between()
            .child(heading(title, "title", 18., 2, cx))
            .child(close);
        let body = div()
            .flex_1()
            .min_h_0()
            .px(px(24.))
            .pb(px(16.))
            .flex()
            .gap(px(24.))
            .child(self.preview(look, cx))
            .child(self.servers(look, window, cx));
        let bar = (self.saving.is_some() || self.is_edited(cx)).then(|| {
            let saving = Saving {
                now: self.saving.is_some(),
                can: self
                    .rows()
                    .iter()
                    .all(|row| !row.is_changed(cx) || row.fits(cx)),
            };
            let bar = UnsavedBar::new(
                look,
                self.unsaved.read(cx),
                words::PROFILE_UNSAVED_BLOCKED,
                saving,
                cx.listener(|this, _, window, cx| this.reset(window, cx)),
                cx.listener(|this, _, window, cx| this.save(window, cx)),
            );
            div().flex_none().px(px(16.)).pb(px(16.)).child(bar)
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(body)
            .children(bar)
    }
}

fn heading(
    text: &'static str,
    id: &'static str,
    size: f32,
    level: usize,
    cx: &App,
) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(text)
        .font_family(fonts(cx).heading.clone())
        .text_size(px(size))
        .line_height(px(size * 1.5))
        .font_weight(FontWeight(610.))
        .child(text)
}

impl Nicknames {
    /// The member as those in one Server see them, with what is being written.
    fn preview(&self, look: &'static Look, cx: &mut Context<Self>) -> AnyElement {
        let Some(voxly) = self.voxly.upgrade() else {
            return div().into_any_element();
        };
        let workspace = &voxly.read(cx).workspace;
        let account = workspace.account();
        let presence = workspace.presence();
        let mut rows = self.rows().iter();
        let row = rows.find(|row| row.server.id == self.previewed);
        let row = row.or(self.rows().first());
        let name = row.and_then(|row| row.wanted(cx));
        let name = SharedString::from(name.unwrap_or(account.nickname.clone()));
        let status = say(presence_word(presence), cx);
        let code = row.and_then(|row| row.server.mention_code.clone());
        let is_owner = row.is_some_and(|row| row.server.role == UserRole::Owner);
        let family = fonts(cx).code.clone();
        let fact = |title, value: SharedString| {
            let title = language(cx).capitals(say(title, cx));
            div()
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(16.5))
                        .font_weight(FontWeight(650.))
                        .text_color(look.muted)
                        .child(title),
                )
                .child(div().mt(px(3.)).child(value))
        };
        let previewing = row.map(|row| {
            let server = row.server.name.clone();
            fact(words::PROFILE_PREVIEWING, server.into())
        });
        let hint = say(words::PROFILE_ACCOUNT_NICKNAME_HINT, cx);
        let own = fact(
            words::PROFILE_ACCOUNT_NICKNAME,
            account.nickname.clone().into(),
        );
        let own = own.child(
            div()
                .mt(px(3.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(look.muted)
                .child(hint),
        );
        let said = [say(words::PROFILE_PREVIEW_LABEL, cx), &name, status];
        div()
            .id("preview")
            .role(Role::Group)
            .aria_label(SharedString::from(said.join(", ")))
            .flex_none()
            .w(px(360.))
            .self_start()
            .rounded(px(12.))
            .overflow_hidden()
            .border_1()
            .border_color(look.border)
            .bg(look.bg)
            .child(face(
                look,
                (&account.id, &name),
                Some(presence),
                92.,
                look.bg,
                cx,
            ))
            .child(
                div()
                    .px(px(18.))
                    .pb(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .mt(px(8.))
                            .text_size(px(22.))
                            .line_height(px(33.))
                            .font_weight(FontWeight::BOLD)
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .min_h(px(20.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .children(
                                code.map(|code| {
                                    div().font_family(family).child(format!("#{code}"))
                                }),
                            )
                            .when(is_owner, |line| {
                                line.child(marks::tag(look, say(words::COMMON_OWNER, cx)))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(13.))
                            .text_color(look.muted)
                            .child(presence_mark(look, presence, 11., 2., look.bg))
                            .child(status),
                    ),
            )
            .child(
                div()
                    .px(px(18.))
                    .pt(px(14.))
                    .pb(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(look.border)
                    .children(previewing)
                    .child(own),
            )
            .into_any_element()
    }

    fn servers(
        &self,
        look: &'static Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let voxly = self.voxly.upgrade();
        let account = voxly.map(|voxly| voxly.read(cx).workspace.account().nickname.clone());
        let hint = say(words::PROFILE_SERVER_NICKNAMES_HINT, cx);
        let hint = SharedString::from(fill(hint, "nickname", &account.unwrap_or_default()));
        let head = div()
            .flex_none()
            .child(heading(
                say(words::PROFILE_SERVER_NICKNAMES, cx),
                "servers-title",
                15.,
                3,
                cx,
            ))
            .child(
                div()
                    .id("servers-hint")
                    .role(Role::Label)
                    .aria_label(hint.clone())
                    .mt(px(4.))
                    .mb(px(12.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(look.muted)
                    .child(hint),
            );
        let line = |word, role, colour| {
            let text = say(word, cx);
            div()
                .id("servers-state")
                .role(role)
                .aria_label(text)
                .text_size(px(12.))
                .text_color(colour)
                .child(text)
        };
        let list = match &self.rows {
            Rows::Waiting => {
                line(words::COMMON_LOADING, Role::Status, look.muted).into_any_element()
            }
            Rows::Failed => {
                let failed = line(words::PROFILE_LOAD_FAILED, Role::Alert, look.danger);
                let retry = Button::new(
                    look,
                    "retry",
                    say(words::PROFILE_RETRY, cx),
                    Tone::Ghost,
                    cx.listener(|this, _, window, cx| {
                        // The button goes while it waits.
                        window.focus(&this.close, cx);
                        this.ask(window, cx);
                    }),
                );
                let retry = div().flex().child(retry);
                let state = div().flex().flex_col().gap(px(10.));
                state.child(failed).child(retry).into_any_element()
            }
            Rows::Here(rows) if rows.is_empty() => {
                line(words::PROFILE_NO_SERVERS, Role::Status, look.muted).into_any_element()
            }
            Rows::Here(rows) => {
                let previewed = rows.iter().find(|row| row.server.id == self.previewed);
                let previewed = previewed.or(rows.first()).map(|row| &row.server.id);
                let rows = rows.iter().map(|row| {
                    let is_previewed = previewed == Some(&row.server.id);
                    self.draw_row(look, row, is_previewed, window, cx)
                });
                let rows: Vec<_> = rows.collect();
                let (scrolled, handle) = (self.scrolled.clone(), &self.scrolled.handle);
                let keys = scrolled.clone();
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .flex()
                    .flex_col()
                    .on_key_down(move |event, window, cx| keys.key(event, window, cx))
                    .child(
                        div()
                            .id("server-list")
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(handle)
                            .pr(px(4.))
                            .pb(px(4.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .children(rows)
                            .child(scrolled.follow()),
                    )
                    .child(Scrollbar::new(look, "servers-scrollbar", handle))
                    .into_any_element()
            }
        };
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(list)
            .into_any_element()
    }

    fn draw_row(
        &self,
        look: &'static Look,
        row: &Row,
        is_previewed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let server = &row.server;
        let border = match (is_previewed, row.is_changed(cx)) {
            (true, _) => look.selected_border,
            (_, true) => look.nickname_changed,
            _ => look.border,
        };
        let wrong = match (row.fits(cx), row.failed) {
            (false, _) => Some(words::MEMBER_NICKNAME_LENGTH),
            (_, true) => Some(words::MEMBER_NICKNAME_UPDATE_FAILED),
            _ => None,
        };
        let wrong = wrong.map(|word| {
            let text = say(word, cx);
            div()
                .id(named("wrong", &server.id))
                .role(Role::Alert)
                .aria_label(text)
                .mt(px(4.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(look.danger)
                .child(text)
        });
        let name = SharedString::from(server.name.clone());
        let can_clear = !row.field.read(cx).text().is_empty() && self.saving.is_none();
        let clear = can_clear.then(|| {
            let field = row.field.clone();
            let label = fill(say(words::PROFILE_CLEAR_NICKNAME, cx), "server", &name);
            Control {
                look,
                id: named("clear", &server.id),
                role: Role::Button,
                name: label.into(),
                radius: 6.,
                border: 0.,
                disabled: false,
                focus: Focus::Inside,
                handle: None,
            }
            .build(window, cx)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .hover(|style| style.bg(look.surface_2))
            .child(icons::CLOSE.draw(15., look.muted))
            .on_click(move |_, window, cx| {
                field.update(cx, |field, cx| {
                    field.clear(cx);
                    field.focus(window, cx);
                });
            })
        });
        let field = div()
            .relative()
            .child(row.field.clone())
            .children(clear.map(|clear| {
                let place = div().absolute().right(px(6.)).top(px(7.5));
                place.child(clear)
            }));
        div()
            .id(named("nickname", &server.id))
            .role(Role::Group)
            .aria_label(name.clone())
            .flex_none()
            .px(px(12.))
            .py(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(border)
            .bg(look.bg)
            .child(
                div()
                    .flex_none()
                    .size(px(40.))
                    .rounded(px(12.))
                    .bg(look.surface_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_weight(FontWeight(650.))
                    .child(initial(&server.name)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight(600.))
                            .child(name),
                    )
                    .when(server.role == UserRole::Owner, |line| {
                        line.child(marks::tag(look, say(words::COMMON_OWNER, cx)))
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .w(gpui::relative(0.48))
                    .child(field)
                    .children(wrong),
            )
            .into_any_element()
    }
}
