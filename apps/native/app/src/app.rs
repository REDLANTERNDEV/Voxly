//! The window: sign in, choose a voice channel, talk, watch, and share from Voxly's own picker.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, FontWeight, ObjectFit, RenderImage, Role,
    SharedString, Task, Window, div, img, prelude::*, px, relative,
};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
    task::AbortHandle,
};
use voxly_client::{Client, ClientCommand, ClientEvent, session::Session};
use voxly_contract::{
    people::PublicUser,
    rooms::RoomSummary,
    signal::MediaKind,
    version::Outdated,
    voice::{VoiceMediaState, VoiceMemberState, VoiceModerationState},
};
use voxly_media::{
    audio::Devices,
    stats::PeerStats,
    video::{Shown, Watching, preview},
};
use voxly_platform::{
    capture::{self, Source, SourceKind},
    links::Listening,
};

use crate::{
    lab,
    look::{Colour, Icon, Look},
    parts::{
        buttons::{Button, IconButton, Segments, State, Tone},
        field::{Field, Kind, Submitted},
        layers, marks,
        people::{Avatar, Whose},
        switches::Toggle,
    },
    settings::{self, Choices, Theme, fonts, look, say},
    web::{icons, look::SCENE, words},
    words::{self as own, Language, Word, fill, outdated},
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

enum Page {
    SignIn(Step),
    /// This app and the Installation cannot work together.
    Outdated(Outdated),
    Rooms,
}

enum Step {
    Form,
    Checking,
    /// The browser was opened, and has not opened this program back yet.
    Browser,
    /// The number both sides show.
    Compare(String),
}

pub struct Voxly {
    runtime: Handle,
    devices: Devices,
    address: Entity<Field>,
    code: Entity<Field>,
    page: Page,
    signing: Option<AbortHandle>,
    own: String,
    commands: Option<mpsc::UnboundedSender<ClientCommand>>,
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
    problem: Option<SharedString>,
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
        address: String,
        devices: Devices,
        lab: bool,
        runtime: Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        settings::follow(window, cx);
        cx.observe_window_activation(window, |_, window, cx| settings::came_back(window, cx))
            .detach();
        let address = cx.new(|cx| {
            let example = |_: &App| "chat.example.com".into();
            let mut field = Field::new(Kind::Line, own::ADDRESS, window, cx).hint_with(example);
            field.set(&address, cx);
            field
        });
        let code = cx.new(|cx| {
            let from = |cx: &App| {
                let place = say(words::SETTINGS_ACCOUNT, cx);
                fill(say(own::CODE_HINT, cx), "place", place).into()
            };
            Field::new(Kind::Line, words::LINK_CODE_LABEL, window, cx).hint_with(from)
        });
        cx.subscribe_in(&address, window, |this, _, _: &Submitted, window, cx| {
            this.code.update(cx, |code, cx| code.focus(window, cx));
        })
        .detach();
        cx.subscribe_in(&code, window, |this, _, _: &Submitted, window, cx| {
            this.sign_in(window, cx)
        })
        .detach();
        code.update(cx, |code, cx| code.focus(window, cx));
        if lab {
            Self::follow_lab(&runtime, window, cx);
        }
        Self {
            runtime,
            devices,
            address,
            code,
            page: Page::SignIn(Step::Form),
            signing: None,
            own: String::new(),
            commands: None,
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
            problem: None,
            #[cfg(feature = "lab")]
            drawn: 0,
        }
    }

    fn send(&self, command: ClientCommand) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }

    fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.code.read(cx).trimmed().to_string();
        self.sign_in_with(async move { Ok(code) }, None, window, cx);
    }

    /// For a server that wants a browser's proof before it takes a Link code.
    fn sign_in_by_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = match Session::new(self.address.read(cx).trimmed()) {
            Ok(session) => session,
            Err(error) => {
                self.problem = Some(format!("{error:#}").into());
                return cx.notify();
            }
        };
        let page = format!("{}/desktop/sign-in", session.origin());
        let (ready, opening) = oneshot::channel();
        let link = async move {
            // Before the browser asks for an approval that could not be used.
            session.check_version().await?;
            let listening = Listening::start()?;
            let _ = ready.send(page);
            listening.link().await
        };
        self.sign_in_with(link, Some(opening), window, cx);
    }

    fn sign_in_with(
        &mut self,
        code: impl Future<Output = anyhow::Result<String>> + Send + 'static,
        opening: Option<oneshot::Receiver<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.page, Page::SignIn(Step::Form)) {
            return;
        }
        let address = self.address.read(cx).trimmed().to_string();
        self.problem = None;
        self.page = Page::SignIn(Step::Checking);
        cx.notify();

        let (claimed, number) = oneshot::channel::<String>();
        let signing = self.runtime.spawn(async move {
            let session = Session::new(&address)?;
            let claim = session.claim(&code.await?).await?;
            let _ = claimed.send(claim.confirmation.clone());
            let user = session.collect(claim).await?;
            anyhow::Ok((session, user))
        });
        self.signing = Some(signing.abort_handle());
        cx.spawn_in(window, async move |this, cx| {
            if let Some(opening) = opening
                && let Ok(page) = opening.await
            {
                let _ = this.update(cx, |this, cx| {
                    cx.open_url(&page);
                    this.page = Page::SignIn(Step::Browser);
                    cx.notify();
                });
            }
            if let Ok(number) = number.await {
                let _ = this.update(cx, |this, cx| {
                    this.page = Page::SignIn(Step::Compare(number));
                    cx.notify();
                });
            }
            let result = signing.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.signing = None;
                let failed = match result {
                    Ok(Ok((session, user))) => return this.enter(session, user, window, cx),
                    Ok(Err(error)) => {
                        if let Some(which) = error.downcast_ref::<Outdated>() {
                            this.page = Page::Outdated(*which);
                            return cx.notify();
                        }
                        Some(format!("{error:#}").into())
                    }
                    Err(error) if error.is_cancelled() => None,
                    Err(error) => Some(error.to_string().into()),
                };
                this.problem = failed;
                this.page = Page::SignIn(Step::Form);
                cx.notify();
            });
        })
        .detach();
    }

    fn enter(
        &mut self,
        session: Session,
        user: PublicUser,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.own = user.id.clone();
        self.code.update(cx, |code, cx| code.set("", cx));
        let _runtime = self.runtime.enter();
        let (commands, mut events) = Client::start(session, user, self.devices);
        self.commands = Some(commands);
        self.page = Page::Rooms;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events.recv().await {
                if this
                    .update_in(cx, |this, window, cx| this.event(event, window, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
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
            }
            ClientEvent::Left(reason) => {
                self.joined = None;
                self.stats = None;
                self.picker = None;
                self.problem = reason.map(|reason| {
                    let said = say(words::VOICE_NOTICE_OWNER_DISCONNECT, cx);
                    format!("{said} {reason}").into()
                });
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
                self.commands = None;
                self.problem = None;
                self.page = Page::Outdated(which);
            }
            ClientEvent::SignedOut => {
                self.commands = None;
                self.problem = Some(say(own::SIGNED_OUT, cx).into());
                self.page = Page::SignIn(Step::Form);
            }
            ClientEvent::Problem(text) => {
                log::warn!("{text}");
                self.problem = Some(text.into());
            }
        }
        cx.notify();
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
                        ["code", code] => {
                            this.code.update(cx, |field, cx| field.set(code, cx));
                            this.sign_in(window, cx);
                        }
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

    fn sign_in_page(&self, step: &Step, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let waiting = |word: Word, cx: &App| div().text_color(look.muted).child(say(word, cx));
        let cancel = Button::new(
            look,
            "cancel-sign-in",
            say(words::COMMON_CANCEL, cx),
            Tone::Ghost,
            cx.listener(|this, _, _, _| {
                if let Some(signing) = &this.signing {
                    signing.abort();
                }
            }),
        );
        let card = card(look).child(heading(words::DESKTOP_SIGN_IN_START_TITLE, cx));
        let card = match step {
            Step::Compare(number) => card
                .child(say(words::LINK_CONFIRMATION_HINT, cx))
                .child(
                    div()
                        .py(px(16.))
                        .flex()
                        .justify_center()
                        .text_size(px(30.))
                        .font_family(fonts(cx).code.clone())
                        .font_weight(FontWeight::BOLD)
                        .child(SharedString::from(number.clone())),
                )
                .child(waiting(words::LINK_WAITING_TITLE, cx))
                .child(cancel),
            Step::Browser => {
                let button = say(words::DESKTOP_OPEN, cx);
                card.child(fill(say(own::ALLOW_BROWSER, cx), "button", button))
                    .child(waiting(words::DESKTOP_SIGN_IN_WAITING, cx))
                    .child(cancel)
            }
            Step::Form | Step::Checking => {
                let checking = matches!(step, Step::Checking);
                card.child(self.address.clone())
                    // Only Windows can hand the browser's link back to this program.
                    .children(cfg!(windows).then(|| {
                        Button::new(
                            look,
                            "browser",
                            say(words::DESKTOP_SIGN_IN_TITLE, cx),
                            Tone::Primary,
                            cx.listener(|this, _, window, cx| this.sign_in_by_browser(window, cx)),
                        )
                        .disabled(checking)
                    }))
                    .child(self.code.clone())
                    .child(
                        Button::new(
                            look,
                            "sign-in",
                            say(
                                match step {
                                    Step::Checking => words::COMMON_CHECKING,
                                    _ if cfg!(windows) => words::DESKTOP_SIGN_IN_USE_CODE,
                                    _ => words::LINK_CONTINUE,
                                },
                                cx,
                            ),
                            if cfg!(windows) {
                                Tone::Ghost
                            } else {
                                Tone::Primary
                            },
                            cx.listener(|this, _, window, cx| this.sign_in(window, cx)),
                        )
                        .disabled(checking),
                    )
            }
        };
        centered()
            .child(card)
            .children(self.problem_line(look))
            .child(appearance(look, cx))
            .into_any_element()
    }

    fn outdated_page(&self, which: Outdated, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let (title, help) = outdated(which);
        let card = card(look)
            .id("outdated")
            .role(Role::Alert)
            .aria_label(format!("{}. {}", say(title, cx), say(help, cx)))
            .child(heading(title, cx))
            .child(say(help, cx))
            .child(Button::new(
                look,
                "use-browser",
                say(own::OPEN_BROWSER, cx),
                Tone::Primary,
                cx.listener(|this, _, _, cx| {
                    if let Ok(session) = Session::new(this.address.read(cx).trimmed()) {
                        cx.open_url(&session.origin());
                    }
                }),
            ))
            .child(Button::new(
                look,
                "back",
                say(words::INVITE_BACK, cx),
                Tone::Ghost,
                cx.listener(|this, _, _, cx| {
                    this.page = Page::SignIn(Step::Form);
                    cx.notify();
                }),
            ));
        centered().child(card).into_any_element()
    }

    fn problem_line(&self, look: &Look) -> Option<AnyElement> {
        let text = self.problem.clone()?;
        Some(
            div()
                .id("problem")
                .role(Role::Alert)
                .aria_label(text.clone())
                .text_color(look.danger)
                .child(text)
                .into_any_element(),
        )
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

/// The language and theme. They move to the settings when there are some.
fn appearance(look: &'static Look, cx: &App) -> impl IntoElement + use<> {
    let choices = settings::choices(cx);
    let now = settings::language(cx);
    let themes = Theme::ALL.map(|theme| (theme, say(theme.word(), cx).into(), now));
    let languages = Language::ALL.map(|language| {
        // Each by its own name, so it can be found by someone who reads no other.
        (
            Some(language),
            words::LANGUAGE_NAMES.to(language).into(),
            language,
        )
    });
    let auto = (None, say(words::COMMON_AUTO, cx).into(), now);
    div()
        .w(px(420.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(Segments::new(
            look,
            "language",
            say(words::COMMON_LANGUAGE, cx),
            [auto].into_iter().chain(languages),
            choices.language,
            move |language, _, cx| {
                settings::choose(
                    Choices {
                        language,
                        ..choices
                    },
                    cx,
                )
            },
        ))
        .child(Segments::new(
            look,
            "theme",
            say(words::COMMON_APPEARANCE, cx),
            themes,
            choices.theme,
            move |theme, _, cx| settings::choose(Choices { theme, ..choices }, cx),
        ))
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

fn centered() -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(16.))
}

fn card(look: &Look) -> Div {
    div()
        .w(px(420.))
        .p(px(22.))
        .flex()
        .flex_col()
        .gap(px(18.))
        .rounded(px(10.))
        .bg(look.surface)
        .border_1()
        .border_color(look.border)
}

fn heading(title: Word, cx: &App) -> impl IntoElement + use<> {
    div()
        .id("title")
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(say(title, cx))
        .font_family(fonts(cx).heading.clone())
        .text_size(px(20.))
        .line_height(relative(1.2))
        .font_weight(FontWeight(610.))
        .child(say(title, cx))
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
        let page = match &self.page {
            Page::SignIn(step) => self.sign_in_page(step, cx),
            Page::Outdated(which) => self.outdated_page(*which, cx),
            Page::Rooms => div()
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
                            self.problem_line(look)
                                .map(|line| div().px(px(16.)).py(px(8.)).child(line)),
                        )
                        .children(self.stats.as_ref().map(|stats| self.numbers(stats, cx)))
                        .children(self.controls(cx)),
                )
                .into_any_element(),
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
