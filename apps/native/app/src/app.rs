//! The window: sign in, choose a voice channel, talk, watch, and share from Voxly's own picker.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, FocusHandle, FontWeight, ObjectFit,
    RenderImage, Role, SharedString, Task, Window, div, img, prelude::*, px, relative,
};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
};
use voxly_client::{
    Client, ClientCommand, ClientEvent, address::Address, installations::Installations, keep::Keep,
};
use voxly_contract::{
    rooms::RoomSummary,
    signal::MediaKind,
    voice::{VoiceMediaState, VoiceMemberState, VoiceModerationState},
};
use voxly_media::{
    audio::Devices,
    stats::PeerStats,
    video::{Shown, Watching, preview},
};
use voxly_platform::capture::{self, Source, SourceKind};

use crate::{
    entry::{Current, Entered, Entry, Outcome, said},
    lab,
    look::{Colour, Icon, Look},
    parts::{
        buttons::{Button, IconButton, State, Tone},
        dialogs::Question,
        layers, marks,
        people::{Avatar, Whose},
        switches::Toggle,
    },
    settings::{self, Said, fonts, look, say},
    web::{icons, look::SCENE, words},
    words::{self as own, Word, fill},
};

type Viewed = (String, MediaKind);

struct Screen {
    video: Arc<Watching>,
    picture: Option<Arc<RenderImage>>,
}

struct Choice {
    source: Source,
    picture: Option<Arc<RenderImage>>,
}

/// The question before it.
const SIGN_OUT: &str = "sign-out-question";

/// Where the window goes first, and what this computer remembers.
pub struct Start {
    pub address: Option<String>,
    /// A `voxly:` link that started the program.
    pub link: Option<String>,
    pub keep: Arc<Keep>,
    pub saved: Installations,
}

impl Start {
    /// A script neither finds nor leaves anything on this computer.
    pub fn new(lab: bool) -> Self {
        let (keep, saved) = if lab {
            (Keep::nowhere(), Installations::default())
        } else {
            let folder = voxly_platform::data_folder();
            let file = folder.map(|folder| folder.join("installations.json"));
            (Keep::here(), Installations::read(file))
        };
        Self {
            address: None,
            link: None,
            keep,
            saved,
        }
    }
}

pub struct Voxly {
    runtime: Handle,
    devices: Devices,
    entry: Entity<Entry>,
    /// The entry is shown. The call goes on meanwhile.
    looking_around: bool,
    home: FocusHandle,
    /// The Installation that is open.
    open: Option<Address>,
    own: String,
    /// The member's own nickname. A browser may have been signed in as somebody else than
    /// they thought, so the window says who it is.
    nickname: SharedString,
    commands: Option<mpsc::UnboundedSender<ClientCommand>>,
    hearing: Option<Task<()>>,
    rooms: Vec<RoomSummary>,
    members: HashMap<String, Vec<VoiceMemberState>>,
    joined: Option<String>,
    offline: bool,
    muted: bool,
    deafened: bool,
    sharing: Option<String>,
    with_sound: bool,
    screens: HashMap<Viewed, Screen>,
    picker: Option<Vec<Choice>>,
    scan: Option<Task<()>>,
    stats: Option<Vec<PeerStats>>,
    /// What went wrong, or else what happened.
    said: Option<(Said, bool)>,
    /// The server has been asked to, and has not answered.
    signing_out: bool,
    /// How many times the window was drawn, for the lab.
    #[cfg(feature = "lab")]
    drawn: u32,
}

fn to_image(shown: Shown) -> Option<Arc<RenderImage>> {
    // GPUI wants the bytes blue first, which is how they already are.
    let pixels = image::RgbaImage::from_raw(shown.width, shown.height, shown.pixels)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
}

impl Voxly {
    pub fn new(
        start: Start,
        devices: Devices,
        lab: bool,
        runtime: Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        settings::follow(window, cx);
        cx.observe_window_activation(window, |_, window, cx| settings::came_back(window, cx))
            .detach();
        let entry = cx.new(|cx| {
            let mut entry = Entry::new(runtime.clone(), lab, start.keep, start.saved, window, cx);
            entry.start(start.address.as_deref(), start.link.as_deref(), window, cx);
            entry
        });
        cx.subscribe_in(
            &entry,
            window,
            |this, _, outcome: &Outcome, window, cx| match outcome {
                Outcome::Entered(entered) => this.enter(entered, window, cx),
                Outcome::Back => this.go_back(window, cx),
            },
        )
        .detach();
        if lab {
            Self::follow_lab(&runtime, window, cx);
        }
        Self {
            runtime,
            devices,
            entry,
            looking_around: true,
            home: cx.focus_handle(),
            open: None,
            own: String::new(),
            nickname: SharedString::default(),
            commands: None,
            hearing: None,
            rooms: Vec::new(),
            members: HashMap::new(),
            joined: None,
            offline: false,
            muted: false,
            deafened: false,
            sharing: None,
            with_sound: true,
            screens: HashMap::new(),
            picker: None,
            scan: None,
            stats: None,
            said: None,
            signing_out: false,
            #[cfg(feature = "lab")]
            drawn: 0,
        }
    }

    fn send(&self, command: ClientCommand) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }

    /// Only now does the Installation that was open before give way.
    fn enter(&mut self, entered: &Entered, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        let (session, user) = (entered.session.clone(), entered.user.clone());
        self.own = user.id.clone();
        self.nickname = user.nickname.clone().into();
        self.open = Some(session.address().clone());
        self.said = entered.said.map(|word| (word.into(), false));
        let _runtime = self.runtime.enter();
        let (commands, mut events) = Client::start(session, user, self.devices);
        self.commands = Some(commands);
        self.hearing = Some(cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events.recv().await {
                if this
                    .update_in(cx, |this, window, cx| this.event(event, window, cx))
                    .is_err()
                {
                    return;
                }
            }
        }));
        self.go_back(window, cx);
    }

    /// Ends the call with it. Without anyone to command it, the client leaves by itself.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commands = None;
        self.hearing = None;
        self.open = None;
        self.rooms.clear();
        self.members.clear();
        self.joined = None;
        self.offline = false;
        self.sharing = None;
        self.stats = None;
        self.said = None;
        self.signing_out = false;
        layers::close(&SIGN_OUT.into(), window, cx);
        self.close_picker(window, cx);
        let viewed: Vec<_> = self.screens.keys().cloned().collect();
        for viewed in viewed {
            self.close_screen(&viewed, window);
        }
        cx.notify();
    }

    /// The open Installation has ended by itself. `tell` says why to the entry, and
    /// whether the member was looking around there already.
    fn is_over(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        tell: impl FnOnce(&mut Entry, Address, bool, &mut Window, &mut Context<Entry>),
    ) {
        let looking_around = std::mem::replace(&mut self.looking_around, true);
        if let Some(address) = self.open.clone() {
            self.close(window, cx);
            self.entry.update(cx, |entry, cx| {
                tell(entry, address, looking_around, window, cx);
            });
        }
    }

    fn current(&self) -> Option<Current> {
        Some(Current {
            address: self.open.clone()?,
            in_call: self.joined.is_some(),
        })
    }

    fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_picker(window, cx);
        self.looking_around = true;
        let current = self.current();
        self.entry.update(cx, |entry, cx| {
            entry.set_current(current, cx);
            entry.show_home(window, cx);
        });
        cx.notify();
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.looking_around = false;
        window.focus(&self.home, cx);
        cx.notify();
    }

    fn ask_sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(address) = self.open.clone() else {
            return;
        };
        let (this, entry) = (cx.weak_entity(), self.entry.clone());
        let nickname = self.nickname.clone();
        let question = Question {
            title: words::AUTH_SIGN_OUT_TITLE.into(),
            copy: (move |cx: &App| {
                let entry = entry.read(cx);
                // The nickname last, since anything may be in one.
                let help = say(own::SIGN_OUT_HELP, cx);
                let help = fill(help, "name", &entry.title_of(&address));
                let help = fill(&help, "nickname", &nickname);
                if entry.remembers(&address) {
                    format!("{help} {}", say(own::ADDRESS_STAYS, cx)).into()
                } else {
                    help.into()
                }
            })
            .into(),
            confirm: words::COMMON_LOGOUT.into(),
            tone: Tone::Danger,
            typed: None,
            act: std::rc::Rc::new(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.signing_out = true;
                    this.send(ClientCommand::SignOut);
                    cx.notify();
                });
            }),
        };
        question
            .dialog(SIGN_OUT, window, cx)
            .otherwise(&self.home)
            .open(window, cx);
    }

    fn event(&mut self, event: ClientEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ClientEvent::Rooms(rooms) => {
                self.rooms = rooms;
                self.offline = false;
            }
            ClientEvent::Members { room, members } => {
                if self.joined.as_ref() == Some(&room) {
                    // Cameras open by themselves; a share waits to be watched.
                    for member in members
                        .iter()
                        .filter(|member| member.media.camera && member.user.user_id != self.own)
                    {
                        self.send(ClientCommand::Watch {
                            user: member.user.user_id.clone(),
                            kind: MediaKind::Camera,
                            on: true,
                        });
                    }
                }
                self.members.insert(room, members);
            }
            ClientEvent::Joined {
                room,
                muted,
                deafened,
            } => {
                self.joined = Some(room);
                self.muted = muted;
                self.deafened = deafened;
                self.said = None;
                self.tell_entry(cx);
            }
            ClientEvent::Left(reason) => {
                self.joined = None;
                self.stats = None;
                self.picker = None;
                self.said = reason.map(|reason| {
                    let said = move |cx: &App| {
                        let said = say(words::VOICE_NOTICE_OWNER_DISCONNECT, cx);
                        format!("{said} {reason}").into()
                    };
                    (said.into(), true)
                });
                self.tell_entry(cx);
            }
            ClientEvent::PeerState { state, .. } => {
                log::info!("a connection is now {state:?}")
            }
            ClientEvent::Video { user, kind, video } => {
                self.close_screen(&(user.clone(), kind), window);
                self.screens.insert(
                    (user, kind),
                    Screen {
                        video,
                        picture: None,
                    },
                );
            }
            ClientEvent::VideoGone { user, kind } => self.close_screen(&(user, kind), window),
            ClientEvent::Picture { user, kind } => {
                let Some(screen) = self.screens.get_mut(&(user, kind)) else {
                    return;
                };
                let Some(picture) = screen.video.take().and_then(to_image) else {
                    return;
                };
                if let Some(old) = screen.picture.replace(picture) {
                    let _ = window.drop_image(old);
                }
            }
            ClientEvent::Sharing(name) => self.sharing = name,
            ClientEvent::Offline => self.offline = true,
            ClientEvent::Outdated(which) => {
                self.is_over(window, cx, |entry, address, looking_around, window, cx| {
                    entry.outdated(address, which, looking_around, window, cx);
                });
            }
            ClientEvent::SignedOut(why) => {
                self.is_over(window, cx, |entry, address, looking_around, window, cx| {
                    entry.signed_out(address, why, looking_around, window, cx);
                });
            }
            ClientEvent::SignOutFailed => {
                self.signing_out = false;
                self.said = Some((own::SIGN_OUT_FAILED.into(), true));
            }
            ClientEvent::Problem(text) => {
                log::warn!("{text}");
                self.said = Some(((move |_: &App| text.clone().into()).into(), true));
            }
        }
        cx.notify();
    }

    #[cfg(all(test, debug_assertions))]
    pub fn pretend_to_be_in_a_call(&mut self) {
        self.joined = Some(String::new());
    }

    /// Leaving for another Installation asks first while there is a call.
    fn tell_entry(&mut self, cx: &mut Context<Self>) {
        let current = self.current();
        self.entry
            .update(cx, |entry, cx| entry.set_current(current, cx));
    }

    fn close_screen(&mut self, viewed: &Viewed, window: &mut Window) {
        if let Some(picture) = self
            .screens
            .remove(viewed)
            .and_then(|screen| screen.picture)
        {
            let _ = window.drop_image(picture);
        }
    }

    fn open_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (found, mut choices) = mpsc::unbounded_channel();
        self.runtime.spawn_blocking(move || {
            let sources = capture::sources();
            let _ = found.send((None, sources.clone()));
            let visible = sources
                .iter()
                .enumerate()
                .filter(|(_, source)| !source.minimized);
            for (index, source) in visible.take(24) {
                if let Some(picture) = preview(source)
                    && found.send((Some((index, picture)), Vec::new())).is_err()
                {
                    return;
                }
            }
        });
        self.picker = Some(Vec::new());
        // Replacing the scan ends the last one, whose pictures belong to another list.
        self.scan = Some(cx.spawn_in(window, async move |this, cx| {
            while let Some((picture, sources)) = choices.recv().await {
                let kept = this.update(cx, |this, cx| {
                    let Some(picker) = &mut this.picker else {
                        return false;
                    };
                    match picture {
                        None => {
                            *picker = sources
                                .into_iter()
                                .map(|source| Choice {
                                    source,
                                    picture: None,
                                })
                                .collect();
                        }
                        Some((index, shown)) => {
                            if let Some(choice) = picker.get_mut(index) {
                                choice.picture = to_image(shown);
                            }
                        }
                    }
                    cx.notify();
                    true
                });
                if !kept.unwrap_or(false) {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for picture in self
            .picker
            .take()
            .into_iter()
            .flatten()
            .filter_map(|choice| choice.picture)
        {
            let _ = window.drop_image(picture);
        }
        cx.notify();
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let source = self
            .picker
            .as_ref()
            .and_then(|choices| choices.get(index))
            .map(|choice| choice.source.clone());
        self.close_picker(window, cx);
        if let Some(source) = source {
            self.send(ClientCommand::Share {
                source,
                sound: self.with_sound,
            });
        }
    }

    /// Once a second while the numbers are open, and not at all otherwise.
    fn toggle_stats(&mut self, cx: &mut Context<Self>) {
        if self.stats.take().is_some() {
            cx.notify();
            return;
        }
        self.stats = Some(Vec::new());
        cx.spawn(async move |this, cx| {
            loop {
                let (answer, stats) = oneshot::channel();
                let asked = this.update(cx, |this, _| {
                    this.send(ClientCommand::Stats(answer));
                    this.stats.is_some()
                });
                if !asked.unwrap_or(false) {
                    return;
                }
                let Ok(stats) = stats.await else { return };
                let kept = this.update(cx, |this, cx| {
                    if this.stats.is_some() {
                        this.stats = Some(stats);
                        cx.notify();
                    }
                });
                if kept.is_err() {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        })
        .detach();
        cx.notify();
    }

    fn follow_lab(runtime: &Handle, window: &mut Window, cx: &mut Context<Self>) {
        let mut lines = lab::lines(runtime);
        cx.spawn_in(window, async move |this, cx| {
            while let Some(line) = lines.recv().await {
                if let Some(path) = line.strip_prefix("picture ") {
                    let _ = cx.update(|window, cx| lab::picture(path, window, cx));
                    continue;
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    let words: Vec<&str> = line.split_whitespace().collect();
                    match words.as_slice() {
                        ["code", code] => this.entry.update(cx, |entry, cx| {
                            entry.use_code((*code).into(), window, cx);
                        }),
                        ["home"] => this.go_home(window, cx),
                        ["back"] => this.go_back(window, cx),
                        ["join"] => {
                            if let Some(room) = this.rooms.first() {
                                this.send(ClientCommand::Join(room.id.clone()));
                            }
                        }
                        ["picker"] => this.open_picker(window, cx),
                        ["choose", index] => this.choose(index.parse().unwrap_or(0), window, cx),
                        [verb @ ("watch" | "unwatch"), user] => this.send(ClientCommand::Watch {
                            user: (*user).into(),
                            kind: MediaKind::Screen,
                            on: *verb == "watch",
                        }),
                        ["stats"] => this.toggle_stats(cx),
                        #[cfg(feature = "lab")]
                        ["drawn"] => println!("{}", this.drawn),
                        ["quit"] => cx.quit(),
                        _ => {}
                    }
                });
            }
        })
        .detach();
    }

    fn line(&self, look: &Look, cx: &App) -> Option<AnyElement> {
        let (text, wrong) = self.said.as_ref()?;
        Some(said(look, text.now(cx), *wrong))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let rooms = self.rooms.iter().enumerate().map(|(index, room)| {
            let id = room.id.clone();
            let here = self.joined.as_ref() == Some(&room.id);
            let members = self.members.get(&room.id).into_iter().flatten();
            let people = members.map(|member| {
                let avatar = Avatar {
                    whose: Whose::Account {
                        id: &member.user.user_id,
                        name: &member.user.nickname,
                    },
                    size: 20.,
                    speaking: member.media.speaking,
                    presence: None,
                    behind: look.rail_bg,
                };
                div()
                    .pl(px(24.))
                    .py(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(avatar.draw(look, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(member.user.nickname.clone())),
                    )
                    .when(member.media.screen, |row| {
                        row.child(marks::live(look, say(words::COMMON_LIVE, cx)))
                    })
            });
            let people: Vec<_> = people.collect();
            let label = SharedString::from(room.name.clone());
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id(("room", index))
                        .role(Role::Button)
                        .aria_label(label.clone())
                        .tab_index(0)
                        .min_h(px(34.))
                        .px(px(9.))
                        .py(px(5.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(Colour::NONE)
                        .cursor_pointer()
                        .when(here, |row| {
                            row.bg(look.selected_fill)
                                .border_color(look.selected_border)
                        })
                        .hover(|style| style.bg(look.member_row_hover))
                        .focus_visible(|style| style.border_color(look.accent))
                        .on_click(cx.listener(move |this, _, _, _| {
                            if this.joined.as_ref() != Some(&id) {
                                this.send(ClientCommand::Join(id.clone()));
                            }
                        }))
                        .child(icons::VOLUME.draw(15., look.rail_muted))
                        .child(div().flex_1().min_w_0().truncate().child(label)),
                )
                .children(people)
        });
        let rooms: Vec<_> = rooms.collect();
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
        let who = div()
            .id("who")
            .role(Role::Label)
            .aria_label(SharedString::from(who))
            .px(px(9.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(avatar.draw(look, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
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
            );
        let account = div()
            .pt(px(10.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(who)
            .child(
                Button::new(
                    look,
                    "home",
                    say(words::DESKTOP_SETTINGS_HOME, cx),
                    Tone::Ghost,
                    cx.listener(|this, _, window, cx| this.go_home(window, cx)),
                )
                .icon(icons::HOME)
                .focus(&self.home),
            )
            .child(
                Button::new(
                    look,
                    "sign-out",
                    say(words::COMMON_LOGOUT, cx),
                    Tone::Ghost,
                    cx.listener(|this, _, window, cx| this.ask_sign_out(window, cx)),
                )
                .icon(icons::LEAVE)
                .disabled(self.signing_out),
            );
        div()
            .id("rooms")
            .w(px(crate::web::look::SIDEBAR))
            .flex_none()
            .h_full()
            .px(px(9.))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .overflow_y_scroll()
            .bg(look.rail_bg)
            .border_r_1()
            .border_color(look.rail_border)
            .text_color(look.rail_fg)
            .child(
                div()
                    .px(px(9.))
                    .py(px(6.))
                    .text_size(px(12.))
                    .font_weight(FontWeight(590.))
                    .text_color(look.rail_muted)
                    .child(say(words::ROOM_VOICE_ROOMS, cx)),
            )
            .children(rooms)
            .child(div().flex_1())
            .child(account)
            .into_any_element()
    }

    fn stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(room) = &self.joined else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(look(cx).muted)
                .child(say(own::CHOOSE_CHANNEL, cx))
                .into_any_element();
        };
        let members = self
            .members
            .get(room)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let shares: Vec<_> = self
            .screens
            .iter()
            .filter(|((_, kind), _)| *kind == MediaKind::Screen)
            .collect();
        let tiles: Vec<_> = members
            .iter()
            .enumerate()
            .map(|(index, member)| self.member_tile(index, member, !shares.is_empty(), cx))
            .collect();
        div()
            .flex_1()
            .min_h_0()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .bg(SCENE.scene)
            .text_color(SCENE.on_scene)
            .children(
                shares
                    .iter()
                    .enumerate()
                    .map(|(index, ((user, _), screen))| {
                        let name = members
                            .iter()
                            .find(|member| member.user.user_id == *user)
                            .map(|member| member.user.nickname.as_str())
                            .unwrap_or_default();
                        let live = fill(say(words::VOICE_LIVE_READY, cx), "nickname", name);
                        let user = user.clone();
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .rounded(px(12.))
                            .overflow_hidden()
                            .bg(SCENE.black)
                            .child(picture(screen.picture.as_ref(), ObjectFit::Contain))
                            .child(
                                name_pill()
                                    .left(px(12.))
                                    .bottom(px(12.))
                                    .child(SharedString::from(live)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right(px(12.))
                                    .bottom(px(12.))
                                    .rounded(px(6.))
                                    .bg(SCENE.tile_pill)
                                    .child(Button::new(
                                        &SCENE,
                                        ("stop-watching", index),
                                        say(words::VOICE_UNWATCH_STREAM, cx),
                                        Tone::Ghost,
                                        cx.listener(move |this, _, _, _| {
                                            this.send(ClientCommand::Watch {
                                                user: user.clone(),
                                                kind: MediaKind::Screen,
                                                on: false,
                                            });
                                        }),
                                    )),
                            )
                    }),
            )
            .child(
                div()
                    .when(shares.is_empty(), |row| row.flex_1())
                    .min_h_0()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .content_center()
                    .gap(px(16.))
                    .children(tiles),
            )
            .into_any_element()
    }

    fn member_tile(
        &self,
        index: usize,
        member: &VoiceMemberState,
        small: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let user = member.user.user_id.clone();
        let camera = self.screens.get(&(user.clone(), MediaKind::Camera));
        let watching = self
            .screens
            .contains_key(&(user.clone(), MediaKind::Screen));
        let (width, height) = if small { (200., 112.) } else { (340., 192.) };
        let state = silenced(&member.moderation, &member.media);
        let avatar = Avatar {
            whose: Whose::Account {
                id: &user,
                name: &member.user.nickname,
            },
            size: 56.,
            speaking: false,
            presence: None,
            behind: SCENE.surface,
        };
        div()
            .relative()
            .w(px(width))
            .h(px(height))
            .rounded(px(12.))
            .overflow_hidden()
            .bg(SCENE.surface)
            .border_2()
            .border_color(if member.media.speaking {
                SCENE.speaking
            } else {
                SCENE.border_soft
            })
            .flex()
            .items_center()
            .justify_center()
            .child(match camera {
                Some(screen) => picture(screen.picture.as_ref(), ObjectFit::Cover),
                None => avatar.draw(&SCENE, cx).into_any_element(),
            })
            .child(
                name_pill()
                    .left(px(8.))
                    .bottom(px(8.))
                    .children(state.map(|(icon, word, colour)| {
                        div()
                            .id(("state", index))
                            .role(Role::Image)
                            .aria_label(say(word, cx))
                            .child(icon.draw(15., colour))
                    }))
                    .child(SharedString::from(member.user.nickname.clone())),
            )
            .when(
                member.media.screen && !watching && member.user.user_id != self.own,
                |tile| {
                    tile.child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .right(px(8.))
                            .child(Button::new(
                                &SCENE,
                                ("watch", index),
                                say(words::VOICE_WATCH, cx),
                                Tone::Primary,
                                cx.listener(move |this, _, _, _| {
                                    this.send(ClientCommand::Watch {
                                        user: user.clone(),
                                        kind: MediaKind::Screen,
                                        on: true,
                                    });
                                }),
                            )),
                    )
                },
            )
            .into_any_element()
    }

    fn controls(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.joined.as_ref()?;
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
        Some(
            div()
                .flex_none()
                .h(px(66.))
                .px(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .bg(look.rail_bg)
                .border_t_1()
                .border_color(look.rail_border)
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
                    .large(),
                )
                .child(share.large())
                .child(Button::new(
                    look,
                    "numbers",
                    say(own::NUMBERS, cx),
                    Tone::Ghost,
                    cx.listener(|this, _, _, cx| this.toggle_stats(cx)),
                ))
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
                )
                .into_any_element(),
        )
    }

    fn picker_dialog(&self, choices: &[Choice], cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let group = |kind: SourceKind, title: Word, cx: &mut Context<Self>| {
            let cards: Vec<_> = choices
                .iter()
                .enumerate()
                .filter(|(_, choice)| choice.source.kind == kind)
                .map(|(index, choice)| {
                    let label = SharedString::from(choice.source.name.clone());
                    let program = choice.source.program.clone().unwrap_or_default();
                    div()
                        .id(("source", index))
                        .role(Role::Button)
                        .aria_label(label.clone())
                        .tab_index(0)
                        .w(px(232.))
                        .p(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(look.border)
                        .bg(look.surface_warm)
                        .cursor_pointer()
                        .hover(|style| style.border_color(look.accent).bg(look.surface_2))
                        .focus_visible(|style| style.border_color(look.accent).bg(look.surface_2))
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.choose(index, window, cx)),
                        )
                        .child(
                            div()
                                .h(px(122.))
                                .rounded(px(7.))
                                .overflow_hidden()
                                .bg(look.scene)
                                .child(picture(choice.picture.as_ref(), ObjectFit::Contain)),
                        )
                        .child(div().truncate().child(label))
                        .child(
                            div()
                                .text_size(px(12.))
                                .truncate()
                                .text_color(look.muted)
                                .child(SharedString::from(program)),
                        )
                })
                .collect();
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(div().text_color(look.muted).child(say(title, cx)))
                .child(div().flex().flex_wrap().gap(px(12.)).children(cards))
        };
        let title = say(words::COMMON_START_SCREEN_SHARE, cx);
        let sound = say(own::SHARE_SOUND, cx);
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(look.black.faded(0.65))
            .child(
                div()
                    .id("picker")
                    .role(Role::Dialog)
                    .aria_label(title)
                    .w(px(796.))
                    .max_h(px(640.))
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .rounded(px(10.))
                    .bg(look.surface)
                    .border_1()
                    .border_color(look.border)
                    .shadow(vec![look.shadow.into()])
                    .child(
                        div()
                            .font_family(fonts(cx).heading.clone())
                            .text_size(px(20.))
                            .font_weight(FontWeight(610.))
                            .child(title),
                    )
                    .child(
                        div()
                            .id("sources")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(20.))
                            .child(group(SourceKind::Window, own::WINDOWS, cx))
                            .child(group(SourceKind::Screen, own::SCREENS, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(Toggle::switch(
                                look,
                                "sound",
                                sound,
                                self.with_sound,
                                cx.listener(|this, on: &bool, _, cx| {
                                    this.with_sound = *on;
                                    cx.notify();
                                }),
                            ))
                            .child(sound)
                            .child(div().flex_1())
                            .child(Button::new(
                                look,
                                "cancel",
                                say(words::COMMON_CANCEL, cx),
                                Tone::Ghost,
                                cx.listener(|this, _, window, cx| this.close_picker(window, cx)),
                            )),
                    ),
            )
            .into_any_element()
    }

    /// For whoever looks into a bad call. The names in it are those of WebRTC.
    fn numbers(&self, stats: &[PeerStats], cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let members = self.joined.as_ref().and_then(|room| self.members.get(room));
        let lines = stats.iter().map(|peer| {
            let member = members
                .into_iter()
                .flatten()
                .find(|member| member.user.user_id == peer.user);
            div().child(SharedString::from(format!(
                "{}  rtt {:.0} ms · in {} frames ({}) · out {} frames {}p {:.1} ms/frame ({}, {}) · {:.0} kbps free",
                member.map_or("", |member| &member.user.nickname),
                peer.rtt_ms,
                peer.video_in,
                peer.decoder,
                peer.video_out,
                peer.video_out_height,
                peer.encode_ms,
                peer.encoder,
                peer.limited_by,
                peer.available_kbps,
            )))
        });
        // Copied to be sent to someone, so nobody is named in it.
        let anonymous: Vec<PeerStats> = stats
            .iter()
            .enumerate()
            .map(|(index, peer)| PeerStats {
                user: format!("member {}", index + 1),
                ..peer.clone()
            })
            .collect();
        let copied = serde_json::to_string_pretty(&anonymous).unwrap_or_default();
        div()
            .flex_none()
            .p(px(12.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .text_size(px(12.))
            .bg(look.surface_warm)
            .child(div().flex().flex_col().gap(px(4.)).children(lines))
            .child(Button::new(
                look,
                "copy",
                say(words::COMMON_COPY, cx),
                Tone::Ghost,
                cx.listener(move |_, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                }),
            ))
            .into_any_element()
    }
}

/// What shows that a member cannot speak or hear. Red only for what a moderator did: what
/// members do themselves is neutral.
fn silenced(by: &VoiceModerationState, own: &VoiceMediaState) -> Option<(Icon, Word, Colour)> {
    if by.deafened {
        Some((
            icons::HEADSET_OFF,
            words::MEMBER_OWNER_DEAFENED,
            SCENE.danger,
        ))
    } else if by.muted {
        Some((icons::MIC_OFF, words::MEMBER_OWNER_MUTED, SCENE.danger))
    } else if own.deafened {
        Some((icons::HEADSET_OFF, words::COMMON_DEAFENED, SCENE.on_scene))
    } else if !own.mic {
        Some((icons::MIC_OFF, words::COMMON_MUTED, SCENE.on_scene))
    } else {
        None
    }
}

fn name_pill() -> Div {
    div()
        .absolute()
        .px(px(8.))
        .py(px(2.))
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(px(6.))
        .bg(SCENE.tile_pill)
}

fn picture(image: Option<&Arc<RenderImage>>, fit: ObjectFit) -> AnyElement {
    match image {
        Some(image) => img(image.clone())
            .size_full()
            .rounded(px(12.))
            .object_fit(fit)
            .into_any_element(),
        None => div().size_full().into_any_element(),
    }
}

impl Render for Voxly {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "lab")]
        {
            self.drawn += 1;
        }
        let look = look(cx);
        let page = if self.looking_around {
            self.entry.clone().into_any_element()
        } else {
            div()
                .size_full()
                .flex()
                .child(self.sidebar(cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .when(self.offline, |column| {
                            column.child(
                                div()
                                    .p(px(8.))
                                    .text_color(look.muted)
                                    .child(say(words::VOICE_RECONNECTING, cx)),
                            )
                        })
                        .child(self.stage(cx))
                        .children(
                            self.line(look, cx)
                                .map(|line| div().px(px(16.)).py(px(8.)).child(line)),
                        )
                        .children(self.stats.as_ref().map(|stats| self.numbers(stats, cx)))
                        .children(self.controls(cx)),
                )
                .into_any_element()
        };
        let picker = self.picker.as_ref();
        let page = div()
            .size_full()
            .relative()
            .child(page)
            .children(picker.map(|choices| self.picker_dialog(choices, cx)));
        layers::root(page.into_any_element(), window, cx)
            .bg(look.bg)
            .text_color(look.fg)
            .font_family(fonts(cx).text.clone())
            .text_size(px(14.))
            .line_height(relative(1.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_moderator_did_is_red() {
        let heard = VoiceMediaState {
            mic: true,
            ..Default::default()
        };
        let by = |muted, deafened| VoiceModerationState { muted, deafened };
        let muted = VoiceMediaState::default();
        let shown = |by, own| silenced(&by, own).map(|(_, word, colour)| (word, colour));
        assert_eq!(shown(by(false, false), &heard), None);
        assert_eq!(
            shown(by(false, false), &muted),
            Some((words::COMMON_MUTED, SCENE.on_scene))
        );
        assert_eq!(
            shown(by(true, false), &muted),
            Some((words::MEMBER_OWNER_MUTED, SCENE.danger))
        );
        assert_eq!(
            shown(by(true, true), &muted),
            Some((words::MEMBER_OWNER_DEAFENED, SCENE.danger))
        );
    }
}
