//! The window: sign in, choose a voice channel, talk, watch, and share from Voxly's own picker.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui::{
    AnyElement, ClipboardItem, Context, Div, Entity, FontWeight, ObjectFit, RenderImage, Role,
    SharedString, Task, Window, div, img, prelude::*, px, rgb, rgba,
};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
    task::AbortHandle,
};
use voxly_client::{Client, ClientCommand, ClientEvent, session::Session};
use voxly_contract::{
    people::PublicUser, rooms::RoomSummary, signal::MediaKind, version::Outdated,
    voice::VoiceMemberState,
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
    field::{Field, Submitted},
    look::{self, Tone, button, initial},
    words::{Language, outdated},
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
        let address = cx.new(|cx| Field::new("Voxly address", "chat.example.com", address, cx));
        let code = cx.new(|cx| {
            Field::new(
                "Link code",
                "From Account & devices on a signed-in device",
                String::new(),
                cx,
            )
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
        let code = self.code.read(cx).text.clone();
        self.sign_in_with(async move { Ok(code) }, None, window, cx);
    }

    /// For a server that wants a browser's proof before it takes a Link code.
    fn sign_in_by_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = match Session::new(&self.address.read(cx).text) {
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
        let address = self.address.read(cx).text.clone();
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
        self.code.update(cx, |code, _| code.text.clear());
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
                self.problem = reason.map(|reason| format!("You left the call: {reason}").into());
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
                self.problem = Some("This device was signed out".into());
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
        use tokio::io::{AsyncBufReadExt, BufReader};
        let (sender, mut lines) = mpsc::unbounded_channel::<String>();
        runtime.spawn(async move {
            let mut input = BufReader::new(tokio::io::stdin()).lines();
            while let Ok(Some(line)) = input.next_line().await {
                let _ = sender.send(line);
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Some(line) = lines.recv().await {
                #[cfg(feature = "lab")]
                if let Some(path) = line.strip_prefix("picture ") {
                    let _ = cx.update(|window, cx| {
                        // A covered window is not drawn, so its last frame may be old.
                        window.refresh();
                        window.draw(cx).clear(cx);
                        if let Err(error) = window
                            .render_to_image()
                            .and_then(|image| Ok(image.save(path)?))
                        {
                            log::error!("no picture: {error:#}");
                        }
                    });
                    continue;
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    let words: Vec<&str> = line.split_whitespace().collect();
                    match words.as_slice() {
                        ["code", code] => {
                            this.code.update(cx, |field, _| field.text = (*code).into());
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
        let card = card().child(heading("Sign in to Voxly"));
        let waiting = |text: &'static str| div().text_color(rgb(look::MUTED)).child(text);
        let cancel = button(
            "cancel-sign-in",
            "Cancel",
            Tone::Plain,
            cx.listener(|this, _, _, _| {
                if let Some(signing) = &this.signing {
                    signing.abort();
                }
            }),
        );
        let card = match step {
            Step::Compare(number) => card
                .child("Check that the same number shows where you approve, then approve there.")
                .child(
                    div()
                        .py_4()
                        .flex()
                        .justify_center()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .child(SharedString::from(number.clone())),
                )
                .child(waiting("Waiting for approval…"))
                .child(cancel),
            Step::Browser => card
                .child("In your browser, press “Open in desktop” and allow it.")
                .child(waiting("Waiting for your browser…"))
                .child(cancel),
            Step::Form | Step::Checking => card
                .child(self.address.clone())
                // Only Windows can hand the browser's link back to this program.
                .children(cfg!(windows).then(|| {
                    button(
                        "browser",
                        "Sign in with your browser",
                        Tone::Accent,
                        cx.listener(|this, _, window, cx| this.sign_in_by_browser(window, cx)),
                    )
                }))
                .child(self.code.clone())
                .child(button(
                    "sign-in",
                    if matches!(step, Step::Checking) {
                        "Checking…"
                    } else {
                        "Continue with a Link code"
                    },
                    if cfg!(windows) {
                        Tone::Plain
                    } else {
                        Tone::Accent
                    },
                    cx.listener(|this, _, window, cx| this.sign_in(window, cx)),
                )),
        };
        centered()
            .child(card)
            .children(self.problem_line())
            .into_any_element()
    }

    fn outdated_page(&self, which: Outdated, cx: &mut Context<Self>) -> AnyElement {
        let language = Language::of(voxly_platform::language().as_deref());
        let words = outdated(which, language);
        let card = card()
            .id("outdated")
            .role(Role::Alert)
            .aria_label(format!("{}. {}", words.title, words.what_to_do))
            .child(heading(words.title))
            .child(words.what_to_do)
            .child(button(
                "use-browser",
                words.browser,
                Tone::Accent,
                cx.listener(|this, _, _, cx| {
                    if let Ok(session) = Session::new(&this.address.read(cx).text) {
                        cx.open_url(&session.origin());
                    }
                }),
            ))
            .child(button(
                "back",
                words.back,
                Tone::Plain,
                cx.listener(|this, _, _, cx| {
                    this.page = Page::SignIn(Step::Form);
                    cx.notify();
                }),
            ));
        centered().child(card).into_any_element()
    }

    fn problem_line(&self) -> Option<AnyElement> {
        let text = self.problem.clone()?;
        Some(
            div()
                .id("problem")
                .role(Role::Alert)
                .aria_label(text.clone())
                .text_sm()
                .text_color(rgb(look::DANGER))
                .child(text)
                .into_any_element(),
        )
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let rooms = self.rooms.iter().enumerate().map(|(index, room)| {
            let id = room.id.clone();
            let here = self.joined.as_ref() == Some(&room.id);
            let people = self
                .members
                .get(&room.id)
                .into_iter()
                .flatten()
                .map(|member| {
                    let ring = if member.media.speaking {
                        look::SPEAKING
                    } else {
                        look::CONTROL
                    };
                    div()
                        .pl_6()
                        .py_1()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .text_color(rgb(look::MUTED))
                        .child(div().size(px(8.)).rounded_full().bg(rgb(ring)))
                        .child(SharedString::from(member.user.nickname.clone()))
                        .when(member.media.screen, |row| {
                            row.child(div().text_xs().text_color(rgb(look::DANGER)).child("LIVE"))
                        })
                });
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
                        .px_3()
                        .py_2()
                        .rounded(px(8.))
                        .cursor_pointer()
                        .when(here, |row| row.bg(rgb(look::CONTROL)))
                        .hover(|style| style.bg(rgb(look::CONTROL_HOVER)))
                        .on_click(cx.listener(move |this, _, _, _| {
                            if this.joined.as_ref() != Some(&id) {
                                this.send(ClientCommand::Join(id.clone()));
                            }
                        }))
                        .child(label),
                )
                .children(people)
        });
        div()
            .id("rooms")
            .w(px(248.))
            .flex_none()
            .h_full()
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .overflow_y_scroll()
            .bg(rgb(look::SURFACE))
            .border_r_1()
            .border_color(rgb(look::BORDER_SOFT))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(look::MUTED))
                    .child("Voice channels"),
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
                .text_color(rgb(look::MUTED))
                .child("Choose a voice channel to join.")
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
            .p_4()
            .flex()
            .flex_col()
            .gap_4()
            .bg(rgb(look::SCENE))
            .children(shares.iter().map(|((user, _), screen)| {
                let name = members
                    .iter()
                    .find(|member| member.user.user_id == *user)
                    .map(|member| member.user.nickname.clone())
                    .unwrap_or_default();
                let user = user.clone();
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(14.))
                    .overflow_hidden()
                    .bg(rgb(0x000000))
                    .child(picture(screen.picture.as_ref(), ObjectFit::Contain))
                    .child(
                        div()
                            .absolute()
                            .left_3()
                            .bottom_3()
                            .px_2()
                            .py_1()
                            .rounded(px(6.))
                            .bg(rgba(0x0b0d10cc))
                            .text_sm()
                            .child(SharedString::from(format!("{name} is sharing"))),
                    )
                    .child(div().absolute().right_3().bottom_3().child(button(
                        "stop-watching",
                        "Stop watching",
                        Tone::Plain,
                        cx.listener(move |this, _, _, _| {
                            this.send(ClientCommand::Watch {
                                user: user.clone(),
                                kind: MediaKind::Screen,
                                on: false,
                            });
                        }),
                    )))
            }))
            .child(
                div()
                    .when(shares.is_empty(), |row| row.flex_1())
                    .min_h_0()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .content_center()
                    .gap_4()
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
        let state = match (member.media.deafened, member.media.mic) {
            (true, _) => " · deafened",
            (_, false) => " · muted",
            _ => "",
        };
        div()
            .relative()
            .w(px(width))
            .h(px(height))
            .rounded(px(14.))
            .overflow_hidden()
            .bg(rgb(look::RAISED))
            .border_2()
            .border_color(rgb(if member.media.speaking {
                look::SPEAKING
            } else {
                look::BORDER_SOFT
            }))
            .flex()
            .items_center()
            .justify_center()
            .child(match camera {
                Some(screen) => picture(screen.picture.as_ref(), ObjectFit::Cover),
                None => div()
                    .size(px(56.))
                    .rounded_full()
                    .bg(rgb(look::CONTROL_HOVER))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xl()
                    .child(SharedString::from(initial(&member.user.nickname)))
                    .into_any_element(),
            })
            .child(
                div()
                    .absolute()
                    .left_2()
                    .bottom_2()
                    .px_2()
                    .rounded(px(6.))
                    .bg(rgba(0x0b0d10cc))
                    .text_sm()
                    .child(SharedString::from(format!(
                        "{}{state}",
                        member.user.nickname
                    ))),
            )
            .when(
                member.media.screen && !watching && member.user.user_id != self.own,
                |tile| {
                    tile.child(div().absolute().top_2().right_2().child(button(
                        ("watch", index),
                        "Watch",
                        Tone::Accent,
                        cx.listener(move |this, _, _, _| {
                            this.send(ClientCommand::Watch {
                                user: user.clone(),
                                kind: MediaKind::Screen,
                                on: true,
                            });
                        }),
                    )))
                },
            )
            .into_any_element()
    }

    fn controls(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.joined.as_ref()?;
        let on_off = |on: bool| if on { Tone::Danger } else { Tone::Plain };
        let (muted, deafened) = (self.muted, self.deafened);
        let share = match &self.sharing {
            Some(name) => button(
                "share",
                format!("Stop sharing {}", name.chars().take(32).collect::<String>()),
                Tone::Danger,
                cx.listener(|this, _, _, _| this.send(ClientCommand::StopSharing)),
            ),
            None => button(
                "share",
                "Share screen",
                Tone::Plain,
                cx.listener(|this, _, window, cx| this.open_picker(window, cx)),
            ),
        };
        Some(
            div()
                .flex_none()
                .h(px(76.))
                .px_4()
                .flex()
                .items_center()
                .justify_center()
                .gap_3()
                .bg(rgb(look::SURFACE))
                .border_t_1()
                .border_color(rgb(look::BORDER_SOFT))
                .child(button(
                    "mute",
                    if muted { "Unmute" } else { "Mute" },
                    on_off(muted),
                    cx.listener(|this, _, _, cx| {
                        this.muted = !this.muted;
                        this.send(ClientCommand::Mute(this.muted));
                        cx.notify();
                    }),
                ))
                .child(button(
                    "deafen",
                    if deafened { "Undeafen" } else { "Deafen" },
                    on_off(deafened),
                    cx.listener(|this, _, _, cx| {
                        this.deafened = !this.deafened;
                        this.send(ClientCommand::Deafen(this.deafened));
                        cx.notify();
                    }),
                ))
                .child(share)
                .child(button(
                    "numbers",
                    "Numbers",
                    Tone::Plain,
                    cx.listener(|this, _, _, cx| this.toggle_stats(cx)),
                ))
                .child(button(
                    "leave",
                    "Leave",
                    Tone::Danger,
                    cx.listener(|this, _, _, _| this.send(ClientCommand::Leave)),
                ))
                .into_any_element(),
        )
    }

    fn picker_dialog(&self, choices: &[Choice], cx: &mut Context<Self>) -> AnyElement {
        let group = |kind: SourceKind, title: &'static str, cx: &mut Context<Self>| {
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
                        .p_2()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(rgb(look::BORDER))
                        .bg(rgb(look::RAISED))
                        .cursor_pointer()
                        .hover(|style| style.border_color(rgb(look::ACCENT)).bg(rgb(look::CONTROL)))
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.choose(index, window, cx)),
                        )
                        .child(
                            div()
                                .h(px(122.))
                                .rounded(px(8.))
                                .overflow_hidden()
                                .bg(rgb(look::SCENE))
                                .child(picture(choice.picture.as_ref(), ObjectFit::Contain)),
                        )
                        .child(div().text_sm().truncate().child(label))
                        .child(
                            div()
                                .text_xs()
                                .truncate()
                                .text_color(rgb(look::MUTED))
                                .child(SharedString::from(program)),
                        )
                })
                .collect();
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(div().text_sm().text_color(rgb(look::MUTED)).child(title))
                .child(div().flex().flex_wrap().gap_3().children(cards))
        };
        let sound = self.with_sound;
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x000000a6))
            .child(
                div()
                    .id("picker")
                    .role(Role::Dialog)
                    .aria_label("Share your screen")
                    .w(px(796.))
                    .max_h(px(640.))
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .rounded(px(18.))
                    .bg(rgb(look::SURFACE))
                    .border_1()
                    .border_color(rgb(look::BORDER))
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Share your screen"),
                    )
                    .child(
                        div()
                            .id("sources")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .child(group(SourceKind::Window, "Games and windows", cx))
                            .child(group(SourceKind::Screen, "Whole screens", cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(button(
                                "sound",
                                if sound { "Sound: on" } else { "Sound: off" },
                                Tone::Plain,
                                cx.listener(|this, _, _, cx| {
                                    this.with_sound = !this.with_sound;
                                    cx.notify();
                                }),
                            ))
                            .child(button(
                                "cancel",
                                "Cancel",
                                Tone::Plain,
                                cx.listener(|this, _, window, cx| this.close_picker(window, cx)),
                            )),
                    ),
            )
            .into_any_element()
    }

    fn numbers(&self, stats: &[PeerStats], cx: &mut Context<Self>) -> AnyElement {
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
            .p_3()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .text_xs()
            .bg(rgb(look::RAISED))
            .child(div().flex().flex_col().gap_1().children(lines))
            .child(button(
                "copy",
                "Copy",
                Tone::Plain,
                cx.listener(move |_, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                }),
            ))
            .into_any_element()
    }
}

fn centered() -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
}

fn card() -> Div {
    div()
        .w(px(420.))
        .p_8()
        .flex()
        .flex_col()
        .gap_5()
        .rounded(px(18.))
        .bg(rgb(look::SURFACE))
        .border_1()
        .border_color(rgb(look::BORDER))
}

fn heading(text: &'static str) -> impl IntoElement {
    div()
        .id("title")
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(text)
        .text_2xl()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "lab")]
        {
            self.drawn += 1;
        }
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
                                    .p_2()
                                    .text_sm()
                                    .text_color(rgb(look::MUTED))
                                    .child("Reconnecting…"),
                            )
                        })
                        .child(self.stage(cx))
                        .children(
                            self.problem_line()
                                .map(|line| div().px_4().py_2().child(line)),
                        )
                        .children(self.stats.as_ref().map(|stats| self.numbers(stats, cx)))
                        .children(self.controls(cx)),
                )
                .into_any_element(),
        };
        div()
            .size_full()
            .relative()
            .bg(rgb(look::BG))
            .text_color(rgb(look::FG))
            .child(page)
            .children(
                self.picker
                    .as_ref()
                    .map(|choices| self.picker_dialog(choices, cx)),
            )
    }
}
