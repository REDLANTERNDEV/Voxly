//! The window: an Installation with its Servers and channels, the call, and the way in.

mod account;
mod around;
mod dock;
mod members;
mod nicknames;
mod page;
mod profile;
mod rail;
mod reconnect;
mod shortcuts;
mod sound;
mod updates;

use std::{
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, FocusHandle, FontWeight, MouseDownEvent,
    MouseEvent, MouseMoveEvent, ObjectFit, Pixels, RenderImage, Role, ScrollEvent, SharedString,
    Size, Task, WeakEntity, Window, div, img, prelude::*, px, relative, size,
};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
};
use voxly_client::{
    CallTrouble, Client, ClientCommand, ClientEvent, OwnVoice, Removed,
    address::Address,
    installations::Installations,
    keep::Keep,
    places::Places,
    sound::{Setup, Sounds},
    updates::Updater,
    workspace::Workspace,
};
use voxly_contract::{
    rooms::RoomKind,
    signal::MediaKind,
    voice::{VoiceForceLeaveReason, VoiceMemberState},
};
use voxly_media::{
    devices::{Devices, Unheard},
    stats::PeerStats,
    video::{Shown, Watching, preview},
};
use voxly_platform::{
    activity::Activity,
    capture::{self, Source, SourceKind},
    links::Links,
    shortcuts::Keys,
};

use crate::{
    desk::{self, Arrival, Desk},
    entry::{Current, Entered, Entry, Outcome, said},
    lab,
    look::{Icon, Look},
    parts::{
        buttons::{Button, Tone},
        dialogs::Question,
        field::{Field, Kind},
        layers,
        people::{Avatar, Whose},
        scrolled::Scrolled,
        switches::Toggle,
    },
    placement::Remembering,
    settings::{self, Said, fonts, look, say},
    update::{self, Updates},
    web::{look::SCENE, words},
    words::{self as own, Word, fill},
};

pub use self::around::labels;
use self::{
    account::{ACCOUNT, Account},
    nicknames::Nicknames,
    shortcuts::{Choosing, SHORTCUTS},
    sound::{SOUND, Sounding},
};

/// Between the panels of the window, and around them a little more.
const GAP: f32 = 8.;

/// The window gets no smaller than this.
pub const SMALLEST: Size<Pixels> = size(px(920.), px(560.));

type Viewed = (String, MediaKind);

struct Screen {
    video: Arc<Watching>,
    picture: Option<Arc<RenderImage>>,
}

struct Choice {
    source: Source,
    picture: Option<Arc<RenderImage>>,
}

/// Between two times the client is told that the member is here.
const ACTIVE_FOR: Duration = Duration::from_secs(5);

/// The question before it.
const SIGN_OUT: &str = "sign-out-question";

/// Where the window goes first, and what this computer remembers.
pub struct Start {
    pub address: Option<String>,
    /// A `voxly:` link that started the program.
    pub link: Option<String>,
    pub keep: Arc<Keep>,
    pub saved: Installations,
    /// The file for the channels used last.
    pub places: Option<PathBuf>,
    /// The file for how things sound.
    pub sound: Option<PathBuf>,
    /// Whose keys the shortcuts are.
    pub keys: Keys,
    /// The file for the place of the window.
    pub placement: Option<PathBuf>,
    /// Who opens the links of this computer.
    pub links: Links,
    pub desk: Rc<dyn Desk>,
    /// None where this program cannot be updated. It asks nobody then.
    pub updater: Option<Updater>,
    /// The program was started again because an update could not be installed.
    pub update_failed: bool,
    /// From the icon beside the clock, and from later copies of the program.
    pub arrivals: mpsc::UnboundedReceiver<Arrival>,
}

impl Start {
    /// A script neither finds nor leaves anything on this computer.
    pub fn new(lab: bool) -> Self {
        let file = |folder: Option<PathBuf>, name| Some(folder.filter(|_| !lab)?.join(name));
        let kept = |name| file(voxly_platform::data_folder(), name);
        let (keep, saved, links) = if lab {
            (Keep::nowhere(), Installations::default(), Links::nowhere())
        } else {
            let saved = Installations::read(kept("installations.json"));
            (Keep::here(), saved, Links::here())
        };
        Self {
            address: None,
            link: None,
            keep,
            saved,
            places: kept("places.json"),
            // It names devices of this computer.
            sound: file(voxly_platform::local_folder(), "sound.json"),
            keys: if lab { Keys::Nowhere } else { Keys::Computer },
            placement: file(voxly_platform::local_folder(), "window.json"),
            links,
            desk: Rc::new(desk::Computer::new(None)),
            updater: if lab { None } else { update::here() },
            update_failed: false,
            // Nothing arrives, unless somebody else holds the other end.
            arrivals: mpsc::unbounded_channel().1,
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
    account: Account,
    /// The Profile card that opened last.
    profile: Option<profile::Open>,
    /// The dialog with the member's nicknames, while it is open or keeps something unsaved.
    nicknames: Option<Entity<Nicknames>>,
    /// Finds somebody in the list of members.
    search: Entity<Field>,
    /// When the client was last told that the member did something here.
    active: Option<Instant>,
    commands: Option<mpsc::UnboundedSender<ClientCommand>>,
    hearing: Option<Task<()>>,
    /// The open Installation's Servers and channels, as this Account sees them.
    workspace: Workspace,
    /// Where the last used channels are kept.
    places: Option<PathBuf>,
    /// Where it is kept how things sound.
    sound_file: Option<PathBuf>,
    sound: Sounding,
    keys: Keys,
    choosing: Choosing,
    /// Counts the recordings of a shortcut. News of an earlier one may still be on its way.
    recordings: u32,
    servers: Scrolled,
    channels: Scrolled,
    members: Scrolled,
    /// Counts the Calls in the rail.
    second: Option<Task<()>>,
    /// The voice channel that the member is asked about, who is in another.
    moving: Option<String>,
    voice: OwnVoice,
    /// What does not work about the call now.
    troubles: Vec<CallTrouble>,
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
    desk: Rc<dyn Desk>,
    links: Links,
    updates: Entity<Updates>,
    /// None once the program is on its way out for an update.
    surroundings: Option<around::Hearing>,
    placement: Remembering,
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
        cx.observe_window_activation(window, |this, window, cx| {
            settings::came_back(window, cx);
            if !window.is_window_active() {
                // Whatever is pressed from now on is for another program.
                this.stop_recording();
                cx.notify();
            }
        })
        .detach();
        let updates = cx.new(|cx| {
            let (updater, failed) = (start.updater.clone(), start.update_failed);
            Updates::new(updater, failed, runtime.clone(), cx)
        });
        let entry = cx.new(|cx| {
            let updates = updates.clone();
            let mut entry = Entry::new(runtime.clone(), lab, &start, updates, window, cx);
            entry.start(start.address.as_deref(), start.link.as_deref(), window, cx);
            entry
        });
        cx.subscribe_in(
            &entry,
            window,
            |this, _, outcome: &Outcome, window, cx| match outcome {
                Outcome::Entered(entered) => this.entered(entered, window, cx),
                Outcome::Back => {
                    this.save_from_now_on(cx);
                    this.go_back(window, cx);
                }
                Outcome::Forget(address) => {
                    this.forget_places(address, None);
                    this.forget_sound(address);
                }
                Outcome::Over(address) => this.forget_places(address, None),
                Outcome::Discard => this.nicknames = None,
                Outcome::Quit => this.desk.quit(cx),
                Outcome::Update => this.ask_to_update(window, cx),
            },
        )
        .detach();
        let this = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |_, _, cx| {
            let _ = this.update(cx, |this, cx| this.is_active(cx));
        });
        keys.detach();
        if lab {
            Self::follow_lab(&runtime, window, cx);
        }
        let surroundings =
            Self::watch_surroundings(start.arrivals, &start.desk, &updates, window, cx);
        Self {
            surroundings: Some(surroundings),
            runtime,
            devices,
            entry,
            looking_around: true,
            home: cx.focus_handle(),
            open: None,
            account: Account::new(cx),
            profile: None,
            nicknames: None,
            search: cx.new(|cx| {
                Field::new(Kind::Line, words::MEMBER_SEARCH, window, cx)
                    .hint_with(words::MEMBER_SEARCH)
                    .bare()
                    .small()
            }),
            active: None,
            commands: None,
            hearing: None,
            workspace: Workspace::default(),
            places: start.places,
            sound_file: start.sound,
            sound: Sounding::default(),
            keys: start.keys,
            choosing: Choosing::default(),
            recordings: 0,
            servers: Scrolled::default(),
            channels: Scrolled::default(),
            members: Scrolled::default(),
            second: None,
            moving: None,
            voice: OwnVoice::default(),
            troubles: Vec::new(),
            sharing: None,
            with_sound: true,
            screens: HashMap::new(),
            picker: None,
            scan: None,
            stats: None,
            said: None,
            signing_out: false,
            desk: start.desk,
            links: start.links,
            updates,
            placement: Remembering::new(start.placement),
            #[cfg(feature = "lab")]
            drawn: 0,
        }
    }

    fn send(&self, command: ClientCommand) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }

    /// The open Installation is left now, and a call may have begun there since the member
    /// set out.
    fn entered(&mut self, entered: &Entered, window: &mut Window, cx: &mut Context<Self>) {
        let in_a_call = self.current().is_some_and(|it| it.in_call);
        if in_a_call && !entered.ends_call {
            self.tell_entry(cx);
            let entered = entered.clone();
            return self.entry.update(cx, |entry, cx| {
                entry.ask_before_entering(entered, window, cx);
            });
        }
        self.enter(entered, window, cx);
    }

    /// Only now does the Installation that was open before give way.
    fn enter(&mut self, entered: &Entered, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        let (session, user) = (entered.session.clone(), entered.user.clone());
        self.open = Some(session.address().clone());
        let is_remembered = self.entry.read(cx).remembers(session.address());
        let file = self.places.clone().filter(|_| is_remembered);
        let places = Places::read(file, session.address(), &user.id);
        let file = self.sound_file.clone().filter(|_| is_remembered);
        self.sound.settings = Sounds::read(file, session.address(), &user.id);
        let setup = Setup {
            devices: self.devices.clone(),
            keys: self.keys.clone(),
            settings: self.sound.settings.now().clone(),
            cues: sound::cue_file,
        };
        self.workspace = Workspace::new(places, user.clone());
        self.said = entered.said.map(|word| (word.into(), false));
        let _runtime = self.runtime.enter();
        let (commands, mut events) = Client::start(session, user, setup);
        self.commands = Some(commands);
        self.ask_about_link(entered.launch.clone());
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

    /// The address may have been remembered since it was opened.
    fn save_from_now_on(&mut self, cx: &App) {
        let Some(address) = &self.open else {
            return;
        };
        if !self.entry.read(cx).remembers(address) {
            return;
        }
        let account = self.workspace.account().id.clone();
        if let Some(path) = &self.places
            && !self.workspace.saves_places()
        {
            self.workspace
                .save_places_in(path.clone(), address, &account);
        }
        if let Some(path) = &self.sound_file
            && !self.sound.settings.has_file()
        {
            self.sound.settings.save_in(path.clone(), address, &account);
        }
    }

    /// Of every Account there, and only when the member forgets the address. The end of a
    /// session leaves it, as on the web.
    fn forget_sound(&mut self, address: &Address) {
        if self.open.as_ref() == Some(address) {
            self.sound.settings.stop_saving();
        }
        if let Some(path) = &self.sound_file {
            Sounds::forget(path, address);
        }
    }

    /// Everything of that address, or of one Account there.
    fn forget_places(&mut self, address: &Address, account: Option<&str>) {
        if self.open.as_ref() == Some(address) {
            self.workspace.stop_saving_places();
        }
        if let Some(path) = &self.places {
            Places::forget(path, address, account);
        }
    }

    /// Ends the call with it. Without anyone to command it, the client leaves by itself.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commands = None;
        self.hearing = None;
        self.open = None;
        // Nothing of one Account is there for the next.
        self.workspace = Workspace::default();
        self.sound.settings.settle();
        self.sound = Sounding::default();
        self.nicknames = None;
        self.search.update(cx, |search, cx| search.set("", cx));
        self.sharing = None;
        self.troubles = Vec::new();
        self.stats = None;
        self.said = None;
        self.signing_out = false;
        self.close_questions(window, cx);
        self.show_connection(window, cx);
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
            in_call: self.workspace.joined().is_some() || self.workspace.is_entering(),
            unsaved: self.nicknames.is_some(),
        })
    }

    /// They are about the open Installation, and are asked nowhere else.
    fn close_questions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        layers::close(&SIGN_OUT.into(), window, cx);
        layers::close(&ACCOUNT.into(), window, cx);
        layers::close(&SOUND.into(), window, cx);
        layers::close(&SHORTCUTS.into(), window, cx);
        self.put_nicknames_away(window, cx);
        self.close_profile(window, cx);
        self.close_move(window, cx);
    }

    fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_picker(window, cx);
        self.close_questions(window, cx);
        self.looking_around = true;
        let current = self.current();
        self.entry.update(cx, |entry, cx| {
            entry.set_current(current, cx);
            entry.show_home(window, cx);
        });
        self.show_connection(window, cx);
        cx.notify();
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.looking_around = false;
        self.entry.update(cx, |entry, cx| entry.left(cx));
        window.focus(&self.home, cx);
        if self.nicknames.is_some() {
            self.open_nicknames(window, cx);
        }
        self.show_connection(window, cx);
        cx.notify();
    }

    /// The side buttons of a mouse. They turn the page and not what lies over it.
    fn turn(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.looking_around || self.picker.is_some() || layers::any(cx) {
            return;
        }
        if back {
            self.workspace.go_back();
        } else {
            self.workspace.go_forward();
        }
        cx.notify();
    }

    fn ask_sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(address) = self.open.clone() else {
            return;
        };
        let (this, entry) = (cx.weak_entity(), self.entry.clone());
        let nickname = self.workspace.account().nickname.clone();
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

    /// The member did something in this window. Input elsewhere is looked for by the client,
    /// where the computer tells.
    fn is_active(&mut self, cx: &App) {
        let now = cx.background_executor().now();
        let is_new = |last: Instant| now - last >= ACTIVE_FOR;
        if self.active.is_none_or(is_new) {
            self.active = Some(now);
            self.send(ClientCommand::Activity(Activity::Input));
        }
    }

    fn event(&mut self, event: ClientEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.hear(&event);
        self.check_move(window, cx);
        match event {
            ClientEvent::Servers(_)
            | ClientEvent::Channels { .. }
            | ClientEvent::Listed
            | ClientEvent::Status(_)
            | ClientEvent::Late(_) => {}
            ClientEvent::Roster { .. } => self.close_profile_of_nobody(window, cx),
            ClientEvent::Connection(_) => {
                if !self.workspace.is_live() {
                    // Nothing can be shared now, as the dock says.
                    self.close_picker(window, cx);
                }
                self.show_connection(window, cx);
            }
            ClientEvent::Members { room, members, .. } => {
                let own = self.workspace.account().id.clone();
                if self.workspace.joined() == Some(&room) {
                    // Cameras open by themselves; a share waits to be watched.
                    for member in members
                        .iter()
                        .filter(|member| member.media.camera && member.user.user_id != own)
                    {
                        self.send(ClientCommand::Watch {
                            user: member.user.user_id.clone(),
                            kind: MediaKind::Camera,
                            on: true,
                        });
                    }
                }
            }
            ClientEvent::Voice(voice) => self.voice = voice,
            ClientEvent::Troubles(troubles) => self.troubles = troubles,
            ClientEvent::Joined { voice, .. } => {
                self.voice = voice;
                self.said = None;
                self.tell_entry(cx);
            }
            ClientEvent::NotJoined => self.tell_entry(cx),
            ClientEvent::Left(reason) => {
                self.stats = None;
                self.close_picker(window, cx);
                self.said = reason.map(|reason| {
                    let (word, wrong) = why_removed(&reason);
                    (word.into(), wrong)
                });
                self.tell_entry(cx);
            }
            ClientEvent::PeerLink { link, .. } => {
                log::info!("a connection is now {link:?}")
            }
            ClientEvent::Video { user, kind, video } => {
                self.close_screen(&(user.clone(), kind), window);
                video.show(window.is_visible());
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
                // The newest one is taken when the window is seen again.
                if !window.is_visible() {
                    return;
                }
                self.show_picture(&(user, kind), window);
            }
            ClientEvent::MicrophoneTest(test) => self.sound.test = test,
            ClientEvent::Devices(there) => self.sound.listed(there),
            ClientEvent::Picked(end, opened) => self.sound.tried(end, opened),
            ClientEvent::Recorded { recording, .. }
            | ClientEvent::NotRecording { recording, .. }
                if recording != self.recordings => {}
            ClientEvent::Recorded { draft, .. } => self.recorded(draft, window),
            ClientEvent::NotRecording { failed, .. } => self.not_recording(failed, window),
            ClientEvent::Sharing(name) => self.sharing = name,
            ClientEvent::Outdated(which) => {
                self.is_over(window, cx, |entry, address, looking_around, window, cx| {
                    entry.outdated(address, which, looking_around, window, cx);
                });
            }
            ClientEvent::SignedOut(why) => {
                if let Some(address) = self.open.clone() {
                    self.forget_places(&address, Some(&self.workspace.account().id.clone()));
                }
                self.is_over(window, cx, |entry, address, looking_around, window, cx| {
                    entry.signed_out(address, why, looking_around, window, cx);
                });
            }
            ClientEvent::SignOutFailed => {
                self.signing_out = false;
                self.said = Some((own::SIGN_OUT_FAILED.into(), true));
            }
            ClientEvent::StatusFailed => {
                self.said = Some((own::STATUS_FAILED.into(), true));
            }
            ClientEvent::LinkIsInvite => {
                self.said = Some((own::LINK_IS_INVITE.into(), true));
            }
            ClientEvent::Problem(text) => {
                log::warn!("{text}");
                self.said = Some(((move |_: &App| text.clone().into()).into(), true));
            }
        }
        cx.notify();
    }

    fn show_picture(&mut self, viewed: &Viewed, window: &mut Window) {
        let Some(screen) = self.screens.get_mut(viewed) else {
            return;
        };
        let Some(picture) = screen.video.take().and_then(to_image) else {
            return;
        };
        if let Some(old) = screen.picture.replace(picture) {
            let _ = window.drop_image(old);
        }
    }

    #[cfg(all(test, debug_assertions))]
    pub fn pretend_to_be_in_a_call(&mut self) {
        self.workspace.hear(&ClientEvent::Joined {
            room: String::new(),
            voice: OwnVoice::default(),
        });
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
                if let Ok(true) = cx.update(|window, cx| lab::act(&line, window, cx)) {
                    continue;
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    let words: Vec<&str> = line.split_whitespace().collect();
                    match words.as_slice() {
                        ["code", code] => this.entry.update(cx, |entry, cx| {
                            entry.use_code((*code).into(), window, cx);
                        }),
                        ["home"] => this.go_home(window, cx),
                        ["sound"] => this.open_sound(window, cx),
                        ["shortcuts"] => this.open_shortcuts(window, cx),
                        ["back"] => this.go_back(window, cx),
                        ["join"] => {
                            let rooms = this.workspace.channels();
                            let mut rooms = rooms.into_iter().flat_map(|it| &it.rooms);
                            let room = rooms.find(|room| {
                                room.kind == RoomKind::Voice && !room.is_afk && room.can_enter
                            });
                            if let Some(room) = room.map(|room| room.id.clone()) {
                                this.open_channel(&room, window, cx);
                            }
                        }
                        ["server", id] => this.open_server(id, window, cx),
                        ["open", id] => this.open_channel(id, window, cx),
                        ["fold", id] => {
                            this.workspace.fold(id, true);
                            cx.notify();
                        }
                        ["leave"] => this.send(ClientCommand::Leave),
                        ["theme" | "language", code] => settings::choose_by_code(code, cx),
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
                        #[cfg(feature = "lab")]
                        ["visible"] => println!("{}", window.is_visible()),
                        ["hide"] => this.desk.hide(window, cx),
                        ["show"] => this.desk.show(window, cx),
                        ["quit"] => cx.quit(),
                        _ => {}
                    }
                });
            }
        })
        .detach();
    }

    /// What happened last, and what does not work about the call.
    fn lines(&self, look: &Look, cx: &App) -> Vec<AnyElement> {
        let last = self.said.iter();
        let last = last.map(|(text, wrong)| said(look, text.now(cx), *wrong));
        let troubles = self.troubles.iter();
        let troubles = troubles.map(|it| said(look, say(why_not(*it), cx).into(), true));
        last.chain(troubles).collect()
    }

    /// The member's own call.
    fn stage(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let members = self
            .workspace
            .joined()
            .map_or(&[][..], |room| self.workspace.people(room));
        let shares: Vec<_> = self
            .screens
            .iter()
            .filter(|((_, kind), _)| *kind == MediaKind::Screen)
            .collect();
        let tiles: Vec<_> = members
            .iter()
            .enumerate()
            .map(|(index, member)| self.member_tile(index, member, !shares.is_empty(), window, cx))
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let user = member.user.user_id.clone();
        let camera = self.screens.get(&(user.clone(), MediaKind::Camera));
        let watching = self
            .screens
            .contains_key(&(user.clone(), MediaKind::Screen));
        let (width, height) = if small { (200., 112.) } else { (340., 192.) };
        let camera_on = |(_, word, _): &(Icon, Word, bool)| *word == words::STATUS_CAMERA_ON;
        // The picture says that much.
        let states = rail::statuses(member)
            .into_iter()
            .filter(|it| !camera_on(it));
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
        let nickname = SharedString::from(member.user.nickname.clone());
        let whose = Whose::Account {
            id: &user,
            name: &member.user.nickname,
        };
        let name = self
            .opens_profile(&SCENE, "tile", whose, nickname.clone(), window, cx)
            .child(nickname);
        div()
            .relative()
            .w(px(width))
            .h(px(height))
            .rounded(px(12.))
            .overflow_hidden()
            .bg(SCENE.surface)
            .border_2()
            .border_color(if rail::is_heard(member) {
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
                    .children(states.enumerate().map(|(place, (icon, word, enforced))| {
                        let colour = if enforced {
                            SCENE.danger
                        } else {
                            SCENE.on_scene
                        };
                        div()
                            .id(SharedString::from(format!("state-{index}-{place}")))
                            .role(Role::Image)
                            .aria_label(say(word, cx))
                            .child(icon.draw(15., colour))
                    }))
                    .child(name),
            )
            .when(
                member.media.screen
                    && !watching
                    && member.user.user_id != self.workspace.account().id,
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
        let room = self.workspace.joined();
        let members = room.map(|room| self.workspace.people(room));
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

/// In the web's words, and in a few of Preview's own.
fn why_not(trouble: CallTrouble) -> Word {
    match trouble {
        CallTrouble::NotJoined => words::VOICE_ERROR_JOIN,
        CallTrouble::MicrophoneLost => own::MICROPHONE_LOST,
        CallTrouble::Microphone(Unheard::Refused) => words::VOICE_ERROR_MICROPHONE_BLOCKED_DESKTOP,
        CallTrouble::Microphone(Unheard::Missing) => words::VOICE_ERROR_MICROPHONE_MISSING,
        CallTrouble::Microphone(Unheard::Unavailable) => words::VOICE_ERROR_MICROPHONE_UNAVAILABLE,
        CallTrouble::NoSpeakers => own::NO_SPEAKERS,
        CallTrouble::NotBack => words::VOICE_ERROR_RESTORE_VOICE,
        CallTrouble::NotWatching => words::VOICE_ERROR_RESTORE_STREAM,
        CallTrouble::Deafen => words::VOICE_ERROR_DEAFEN_STATE,
        CallTrouble::Shortcuts => own::SHORTCUTS_UNHEARD,
    }
}

/// In the web's words, and whether it is trouble. What somebody did is a plain fact.
fn why_removed(reason: &Removed) -> (Word, bool) {
    use VoiceForceLeaveReason as Reason;
    match reason {
        Removed::NotLetBack => (words::VOICE_ERROR_JOIN, true),
        Removed::By(reason) => {
            let word = match reason {
                Reason::JoinedAnotherDevice => words::VOICE_NOTICE_JOINED_ANOTHER_DEVICE,
                Reason::JoinedAnotherRoom => words::VOICE_NOTICE_JOINED_ANOTHER_ROOM,
                Reason::OwnerDisconnect => words::VOICE_NOTICE_OWNER_DISCONNECT,
                Reason::ServerAccessRevoked => words::VOICE_NOTICE_ACCESS_REVOKED,
                Reason::RoomAccessRevoked => words::VOICE_NOTICE_CHANNEL_ACCESS_REVOKED,
                Reason::RoomDeleted
                | Reason::ServerDeleted
                | Reason::SocketDisconnect
                | Reason::Unknown(_) => words::VOICE_NOTICE_ROOM_GONE,
            };
            (word, false)
        }
    }
}

impl Voxly {
    /// To every movement of the mouse in the window, whatever it is for. An element hears
    /// only of what is over it, and a dialog is over them all.
    fn listens(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        fn hear<E: MouseEvent>(this: WeakEntity<Voxly>, window: &mut Window) {
            window.on_mouse_event(move |_: &E, phase, _, cx| {
                if phase.capture() {
                    let _ = this.update(cx, |this, cx| this.is_active(cx));
                }
            });
        }
        let this = cx.weak_entity();
        let listen = move |_, (), window: &mut Window, _: &mut App| {
            hear::<MouseMoveEvent>(this.clone(), window);
            hear::<MouseDownEvent>(this.clone(), window);
            hear::<ScrollEvent>(this.clone(), window);
        };
        gpui::canvas(|_, _, _| (), listen).absolute().size_0()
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
            self.shell(window, cx)
        };
        let picker = self.picker.as_ref();
        let page = div()
            .size_full()
            .relative()
            .child(page)
            .children(picker.map(|choices| self.picker_dialog(choices, cx)))
            .child(self.listens(cx));
        layers::root(page.into_any_element(), window, cx)
            .bg(look.bg)
            .text_color(look.fg)
            .font_family(fonts(cx).text.clone())
            .text_size(px(14.))
            .line_height(relative(1.5))
    }
}

// They read what GPUI records only with debug assertions.
#[cfg(all(test, debug_assertions))]
#[path = "app/tests.rs"]
mod window;
