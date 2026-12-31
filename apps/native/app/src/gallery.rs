//! Every part in every state, to be compared with the web client. For development only.
//!
//!   cargo run -p voxly-app -- --gallery
//!
//! `lab/gallery.mjs` puts the web client's own parts in the same places, and pictures of
//! both beside each other. A new part or state belongs in both.

use std::{rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FontWeight, SharedString, Window, WindowBounds,
    WindowOptions, div, point, prelude::*, px, relative, size,
};
use tokio::runtime::Handle;

use crate::{
    lab,
    look::{Colour, Look, surfaces},
    parts::{
        buttons::{Button, IconButton, Segments, State, Tone},
        cards::{self, CardRow, Lead},
        layers, loading, marks,
        marks::Pill,
        notices::{self, Notice, Notices},
        people::{self, Avatar, Label, Presence, Whose},
        place::Place,
        scrollbar::Scrollbar,
        scrolled::Scrolled,
        slider::Slider,
        switches::Toggle,
        tip::Tip,
    },
    settings::{self, Choices, Theme, fonts, look, say},
    update,
    web::{icons, look::ROLE_COLOURS, words},
    words::Language,
};

mod over;

const FIELDS: &str = "text field";
const MENUS: &str = "menu, popover";
const DIALOGS: &str = "dialog";
const WHO: &str = "Şule";
const LONG_NAME: &str = "Iğdır'lı Şule 👩🏽‍🚀";
const SERVER: &str = "Voxly";

/// For a control whose press shows nothing here.
fn nothing<T>(_: &T, _: &mut Window, _: &mut App) {}

pub struct Gallery {
    on: bool,
    level: u32,
    segment: usize,
    notices: [Entity<Notices>; 2],
    /// The web client has none.
    updates: [Entity<update::Card>; 4],
    area: Scrolled,
    over: over::Over,
}

pub fn open(lab: Option<Handle>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1180.), px(860.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        settings::follow(window, cx);
        cx.new(|cx| {
            if let Some(runtime) = lab {
                Gallery::follow_lab(&runtime, window, cx);
            }
            Gallery::new(window, cx)
        })
    })
    .detach();
    cx.activate(true);
}

impl Gallery {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let notices = [(); 2].map(|()| cx.new(|_| Notices::default()));
        let stays = |id, tone, title, message| Notice {
            id,
            tone,
            title,
            message,
            lasts: None,
            action: None,
        };
        // Long enough that the line at the bottom is still whole in a picture.
        let hour = Some(Duration::from_secs(3600));
        notices[0].update(cx, |notices, cx| {
            notices.push(
                stays(
                    "neutral",
                    notices::Tone::Neutral,
                    words::NOTIFICATION_VOICE_NOTICE_TITLE,
                    words::VOICE_NOTICE_JOINED_ANOTHER_DEVICE,
                ),
                cx,
            );
            let danger = Notice {
                lasts: hour,
                action: Some((words::SETTINGS_AUDIO, Rc::new(|_, _| ()))),
                ..stays(
                    "danger",
                    notices::Tone::Danger,
                    words::NOTIFICATION_VOICE_ERROR_TITLE,
                    words::VOICE_ERROR_MICROPHONE_MISSING,
                )
            };
            notices.push(danger.clone(), cx);
            notices.push(danger, cx);
        });
        notices[1].update(cx, |notices, cx| {
            notices.push(
                stays(
                    "success",
                    notices::Tone::Success,
                    words::NOTIFICATION_VOICE_NOTICE_TITLE,
                    words::MEMBER_NICKNAME_UPDATED,
                ),
                cx,
            );
            notices.push(
                Notice {
                    lasts: hour,
                    ..stays(
                        "warning",
                        notices::Tone::Warning,
                        words::NOTIFICATION_SETTINGS_ERROR_TITLE,
                        words::DEVICES_SIGN_OUT_FAILED,
                    )
                },
                cx,
            );
        });
        Self {
            on: true,
            level: 80,
            segment: 0,
            notices,
            updates: update::Card::all(cx),
            area: Scrolled::default(),
            over: over::Over::new(window, cx),
        }
    }

    /// `theme dark`, `language tr`, `still`, `key tab`, `blur`, `point 40 80`, `scroll 600`,
    /// `picture <file>` and `quit`.
    fn follow_lab(runtime: &Handle, window: &mut Window, cx: &mut Context<Self>) {
        let mut lines = lab::lines(runtime);
        cx.spawn_in(window, async move |this, cx| {
            while let Some(line) = lines.recv().await {
                let command: Vec<&str> = line.split_whitespace().collect();
                let number = |text: &str| px(text.parse().unwrap_or_default());
                let done = this.update_in(cx, |this, _, cx| match command.as_slice() {
                    ["theme", name] => {
                        let theme = Theme::of(name).unwrap_or_default();
                        let choices = settings::choices(cx);
                        settings::choose(Choices { theme, ..choices }, cx);
                    }
                    ["language", name] => {
                        let language = Some(Language::of([*name]));
                        let choices = settings::choices(cx);
                        settings::choose(
                            Choices {
                                language,
                                ..choices
                            },
                            cx,
                        );
                    }
                    ["still"] => cx.set_reduce_motion(true),
                    ["scroll", y] => {
                        this.area.handle.set_offset(point(px(0.), -number(y)));
                        cx.notify();
                    }
                    ["quit"] => cx.quit(),
                    _ => {}
                });
                let _ = cx.update(|window, cx| match command.as_slice() {
                    ["blur"] => window.blur(cx),
                    _ => {
                        lab::act(&line, window, cx);
                        // The script waits for this.
                        if let ["picture", path] = command.as_slice() {
                            println!("{path}");
                        }
                    }
                });
                if done.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn controls(&self, look: &'static Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let word = |word| say(word, cx);
        let tones = [
            ("primary", words::COMMON_START_SCREEN_SHARE, Tone::Primary),
            ("ghost", words::COMMON_CANCEL, Tone::Ghost),
            ("danger", words::COMMON_LEAVE, Tone::Danger),
        ];
        let buttons = [false, true].into_iter().flat_map(|disabled| {
            tones.map(|(id, label, tone)| {
                let id = SharedString::from(format!("{id}-{disabled}"));
                Button::new(look, id, word(label), tone, nothing).disabled(disabled)
            })
        });
        let with_icon = Button::new(
            look,
            "with-icon",
            word(words::COMMON_COPY),
            Tone::Ghost,
            nothing,
        )
        .icon(icons::COPY);
        // Too long for where it is.
        let cut = Button::new(
            look,
            "cut",
            word(words::DESKTOP_SETTINGS_STARTUP),
            Tone::Ghost,
            nothing,
        );
        let cut = div().w(px(150.)).child(cut);
        let buttons = buttons
            .chain([with_icon])
            .map(IntoElement::into_any_element)
            .chain([cut.into_any_element()]);
        let states = [
            ("plain", State::Plain, icons::GEAR),
            ("on", State::On, icons::MIC),
            ("off", State::Off, icons::SCREEN),
            (
                "silenced",
                State::Silenced { pressed: false },
                icons::MIC_OFF,
            ),
            (
                "enforced",
                State::Enforced { pressed: false },
                icons::MIC_OFF,
            ),
            ("leave", State::Leave, icons::LEAVE),
        ];
        let icon_buttons = |large: bool| {
            let mut all: Vec<_> = states
                .map(|(id, state, icon)| {
                    let id = SharedString::from(format!("{id}-{large}"));
                    IconButton::new(look, id, word(words::COMMON_MUTE_MIC), icon, nothing)
                        .state(state)
                })
                .into();
            let id = SharedString::from(format!("disabled-{large}"));
            all.push(
                IconButton::new(look, id, word(words::COMMON_MUTE_MIC), icons::MIC, nothing)
                    .state(State::On)
                    .disabled(true),
            );
            // As the member it was done to sees it: they cannot press it.
            let id = SharedString::from(format!("locked-{large}"));
            let label = word(words::MEMBER_OWNER_MUTED);
            all.push(
                IconButton::new(look, id, label, icons::MIC_OFF, nothing)
                    .state(State::Enforced { pressed: true })
                    .disabled(true),
            );
            // The web has the gear only beside small ones, and Leave only among large ones.
            all.remove(if large { 0 } else { 5 });
            all.into_iter()
                .map(move |button| if large { button.large() } else { button })
        };
        // The two rows of the dock that are only there during a call.
        let wide = [
            ("camera", State::Off, icons::CAMERA_OFF, true),
            ("share", State::Off, icons::SCREEN, false),
        ];
        let wide = wide.map(|(id, state, icon, disabled)| {
            let id = SharedString::from(format!("{id}-wide"));
            let button = IconButton::new(look, id, word(words::COMMON_START_CAMERA), icon, nothing)
                .state(state)
                .disabled(disabled)
                .wide();
            div().flex().w(px(85.)).child(button).into_any_element()
        });
        let leave = IconButton::new(
            look,
            "leave-flat",
            word(words::COMMON_LEAVE),
            icons::HANG_UP,
            nothing,
        );
        let in_a_call = wide
            .into_iter()
            .chain([leave.state(State::Leave).flat().into_any_element()]);
        let sound = word(words::AUDIO_NOTIFICATION_SOUNDS);
        // The first two can be tried out. The others stay in their state.
        let toggles = [
            (self.on, false),
            (false, false),
            (true, true),
            (false, true),
        ];
        let toggles: Vec<_> = toggles
            .into_iter()
            .enumerate()
            .flat_map(|(index, (on, disabled))| {
                let turn = || {
                    cx.listener(move |this, on: &bool, _, cx| {
                        if index == 0 {
                            this.on = *on;
                            cx.notify();
                        }
                    })
                };
                [
                    Toggle::switch(look, ("switch", index), sound, on, turn()),
                    Toggle::checkbox(look, ("checkbox", index), sound, on, turn()),
                ]
                .map(|toggle| toggle.disabled(disabled))
            })
            .collect();
        let level = say(words::AUDIO_OUTPUT_VOLUME, cx);
        let sliders = [
            Slider::new(look, "level", level, self.level, 200, {
                let this = cx.weak_entity();
                move |level, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.level = level;
                        cx.notify();
                    });
                }
            }),
            Slider::new(look, "full", level, 200, 200, |_, _, _| ()),
            Slider::new(look, "level-off", level, 80, 200, |_, _, _| ()).disabled(true),
            Slider::new(look, "delay", level, 20, 200, |_, _, _| ()).milliseconds(10),
        ];
        let now = settings::language(cx);
        let segments = [words::COMMON_AUTO, words::COMMON_LIGHT, words::COMMON_DARK]
            .map(|word| say(word, cx).into());
        let segments = Segments::new(
            look,
            "segments",
            say(words::COMMON_APPEARANCE, cx),
            segments
                .into_iter()
                .enumerate()
                .map(|(index, label)| (index, label, now)),
            self.segment,
            {
                let this = cx.weak_entity();
                move |segment, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.segment = segment;
                        cx.notify();
                    });
                }
            },
        );
        vec![
            row(look, "button", buttons),
            row(look, "icon button", icon_buttons(false)),
            row(look, "in the dock", icon_buttons(true)),
            row(look, "in a call", in_a_call),
            row(look, "switch, checkbox", toggles),
            row(
                look,
                "slider",
                sliders.map(|slider| div().w(px(240.)).child(slider)),
            ),
            row(
                look,
                "segments",
                [div().w(px(300.)).child(segments).into_any_element()],
            ),
        ]
    }

    fn marks(&self, look: &'static Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let in_cards = in_cards(look, cx);
        let word = |word| say(word, cx);
        let badges = [
            marks::count(look, "12"),
            marks::unread(look, "3", false),
            marks::unread(look, "3", true),
            marks::tag(look, word(words::COMMON_OWNER)),
            marks::live(look, word(words::COMMON_LIVE)),
            marks::pill(look, word(words::PRESENCE_ONLINE), Pill::Online),
            marks::pill(look, word(words::COMMON_LIVE), Pill::Live),
            marks::pill(look, word(words::COMMON_CHECKING), Pill::Warn),
            marks::pill(look, word(words::COMMON_MUTED), Pill::Danger),
            marks::bot(
                look,
                settings::language(cx).capitals(word(words::COMMON_BOT)),
            ),
        ];
        let presences = [
            None,
            Some(Presence::Online),
            Some(Presence::Idle),
            Some(Presence::DoNotDisturb),
            Some(Presence::Offline),
            Some(Presence::Invisible),
        ];
        let people = ["ada", "Şule", "a", "b", "🙂", "nameless"];
        let mut avatars: Vec<Div> = people
            .into_iter()
            .zip(presences)
            .map(|(id, presence)| {
                let avatar = Avatar {
                    whose: Whose::Account {
                        id,
                        name: if id == "nameless" { "" } else { id },
                    },
                    size: 30.,
                    speaking: false,
                    presence,
                    behind: look.surface,
                };
                avatar.draw(look, cx)
            })
            .collect();
        avatars.push(
            Avatar {
                whose: Whose::Deleted,
                size: 30.,
                speaking: false,
                presence: None,
                behind: look.surface,
            }
            .draw(look, cx),
        );
        avatars.push(
            Avatar {
                whose: Whose::Account {
                    id: "ada",
                    name: "ada",
                },
                size: 20.,
                speaking: true,
                presence: None,
                behind: look.surface,
            }
            .draw(look, cx),
        );
        let labels = ROLE_COLOURS
            .iter()
            .map(|(colour, _)| Label {
                name: word(words::ROLE_ADMIN).into(),
                colour: Some((*colour).into()),
            })
            .chain([Label {
                name: word(words::ROLE_EVERYONE).into(),
                colour: None,
            }])
            .collect();
        let names = |surface: (&'static str, Colour)| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .w(px(860.))
                .h(px(26.))
                .px(px(8.))
                .bg(surface.1)
                .text_size(px(13.))
                .line_height(px(15.6))
                .font_weight(FontWeight(590.))
                .children(
                    ROLE_COLOURS
                        .iter()
                        .map(|(colour, _)| people::tinted(look, "Şule Ada", Some(colour))),
                )
                .child(people::tinted(look, surface.0, None))
        };
        let names = div()
            .flex()
            .flex_col()
            .bg(look.bg)
            .children(surfaces(look).map(names));
        let small = |element: Div| element.text_size(px(14.)).line_height(px(21.));
        vec![
            row(look, "badge", badges),
            row(look, "avatar", avatars),
            row(
                look,
                "Role label",
                [div()
                    .w(px(900.))
                    .child(people::role_labels(look, labels, cx))],
            ),
            row(look, "in a card", in_cards),
            row(look, "Role colours", [names]),
            row(
                look,
                "brand, Inviter",
                [
                    people::brand(look, "Voxly".into(), Some("chat.example.com".into()), cx),
                    small(people::inviter(
                        Some(("Şule".into(), Some("4821".into()))),
                        cx,
                    )),
                    small(people::inviter(None, cx)),
                ],
            ),
            row(
                look,
                "tooltip",
                [Tip::draw(
                    look,
                    word(words::VOICE_SCREEN_CONNECTION_WARNING).into(),
                    cx,
                )],
            ),
            row(look, "notification", self.notices.clone()),
            row(
                look,
                "loading",
                [div().w(px(380.)).child(loading::messages(
                    look,
                    word(words::ROOM_LOADING_MESSAGES),
                    cx,
                ))],
            ),
        ]
    }
}

/// Avatars of three sizes, and what the member's own card offers.
fn in_cards(look: &'static Look, cx: &App) -> Vec<AnyElement> {
    let word = |word| say(word, cx);
    let avatars = [
        (52., Presence::Idle),
        (84., Presence::DoNotDisturb),
        (92., Presence::Invisible),
    ];
    let avatars = avatars.map(|(size, presence)| {
        let avatar = Avatar {
            whose: Whose::Account {
                id: "ada",
                name: "ada",
            },
            size,
            speaking: false,
            presence: Some(presence),
            behind: look.surface,
        };
        avatar.draw(look, cx).into_any_element()
    });
    let place = Place::default();
    let rows = [
        CardRow::new(
            look,
            "card-status",
            Lead::Presence(Presence::DoNotDisturb),
            word(words::PRESENCE_DND),
            nothing,
        )
        .detail(Some(word(words::PRESENCE_FOR1H).into()))
        .opens(false, &place),
        CardRow::new(
            look,
            "card-code",
            Lead::Icon(icons::COPY),
            word(words::SHELL_COPY_MENTION_CODE),
            nothing,
        )
        .note(Some(word(words::SHELL_MENTION_CODE_COPIED))),
        CardRow::new(
            look,
            "card-sign-out",
            Lead::Icon(icons::LEAVE),
            word(words::COMMON_LOGOUT),
            nothing,
        )
        .danger(),
        CardRow::new(
            look,
            "card-disabled",
            Lead::Icon(icons::LEAVE),
            word(words::COMMON_LOGOUT),
            nothing,
        )
        .danger()
        .disabled(true),
    ];
    let rows = div().w(px(264.)).child(cards::section(look, rows));
    // Somebody who is not there, and the top of a Profile card.
    let away = Avatar {
        whose: Whose::Account {
            id: "ada",
            name: "ada",
        },
        size: 30.,
        speaking: false,
        presence: Some(Presence::Offline),
        behind: look.surface,
    };
    let away = away.draw_away(look, cx).into_any_element();
    let presence = Some(Presence::Online);
    let since = word(words::PROFILE_CARD_MEMBER_SINCE);
    let profile = div()
        .w(px(264.))
        .child(cards::face(
            look,
            ("ada", "ada"),
            presence,
            84.,
            look.surface,
            cx,
        ))
        .child(
            div()
                .flex()
                .gap(px(5.))
                .child("Ada")
                .children(people::standing(look, true, true, cx)),
        )
        .child(cards::fact(look, "card-since", since, "—"));
    let cards = [rows.into_any_element(), away, profile.into_any_element()];
    avatars.into_iter().chain(cards).collect()
}

fn update_card(card: Entity<update::Card>) -> Div {
    div().w(px(300.)).h(px(340.)).child(card)
}

fn row(
    look: &Look,
    caption: &'static str,
    parts: impl IntoIterator<Item = impl IntoElement>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .child(
            div()
                .flex_none()
                .w(px(130.))
                .text_size(px(12.))
                .text_color(look.muted)
                .child(caption),
        )
        .child(div().flex().items_center().gap(px(14.)).children(parts))
        .into_any_element()
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        let page = div()
            .size_full()
            .relative()
            .child(
                div()
                    .id("gallery")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.area.handle)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .children(self.controls(look, cx))
                    .children(self.marks(look, cx))
                    .children(self.over.rows(look, window, cx))
                    .children(self.updates.chunks(3).map(|cards| {
                        row(look, "update card", cards.iter().cloned().map(update_card))
                    }))
                    .child(self.area.follow()),
            )
            .child(Scrollbar::new(look, "scrollbar", &self.area.handle));
        layers::root(page.into_any_element(), window, cx)
            .bg(look.surface)
            .text_color(look.fg)
            .font_family(fonts(cx).text.clone())
            .text_size(px(14.))
            .line_height(relative(1.5))
    }
}
