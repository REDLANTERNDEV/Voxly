//! The way in: Home with the remembered addresses, opening one of them, and signing in.
//!
//! It holds no member's session for longer than that takes. Whoever gets in is handed to
//! the window, which keeps its call while the member looks around here.

mod updates;

use std::{collections::HashMap, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, Role,
    SharedString, Task, Window, div, prelude::*, px, relative,
};
use tokio::{
    runtime::Handle,
    sync::mpsc,
    task::{AbortHandle, JoinHandle},
};
use voxly_client::{
    address::Address,
    installations::{Installation, Installations, LONGEST_NAME, tidy},
    keep::Keep,
    link::OpenLink,
    session::{Claim, Opened, Session, Unasked, Why},
    trouble::Trouble,
};
use voxly_contract::{people::PublicUser, version::Outdated};
use voxly_platform::links::Links;

use crate::{
    app::Start,
    desk::Desk,
    look::Look,
    parts::{
        buttons::{Button, IconButton, Segments, Tone},
        dialogs::{Question, Rename},
        field::{Field, Kind, Submitted},
        layers, marks,
        menu::{Menu, Row},
        people::brand,
        place::Place,
        scrollbar::Scrollbar,
        scrolled::Scrolled,
        switches::Toggle,
    },
    settings::{self, Choices, Theme, fonts, look, say},
    update::Updates,
    web::{icons, words},
    words::{self as own, Language, Word, fill, outdated},
};

pub enum Outcome {
    Entered(Box<Entered>),
    /// Back to the Installation that is open already.
    Back,
    /// The member forgot the address, and with it goes all that is kept for it.
    Forget(Address),
    /// The session there ended while nobody was in. The places of whoever was go too.
    Over(Address),
    /// What is not saved in the open Installation can go.
    Discard,
    /// The program can end without it.
    Quit,
    /// The member wants the version that waits.
    Update,
}

#[derive(Clone, Copy)]
enum Ending {
    SignedOut(Why),
    Outdated(Outdated),
}

impl Ending {
    /// And whether it is trouble, or what the member just asked for.
    fn words(self) -> (Word, bool) {
        match self {
            Self::SignedOut(why) => because(why),
            Self::Outdated(which) => (outdated(which).1, true),
        }
    }
}

#[derive(Clone)]
pub struct Entered {
    pub session: Session,
    pub user: PublicUser,
    pub said: Option<Word>,
    /// Of the link that led here, if no sign-in has used it.
    pub launch: Option<String>,
    /// The member has agreed to end the call they are in.
    pub ends_call: bool,
}

/// The Installation the window has open meanwhile.
#[derive(Clone)]
pub struct Current {
    pub address: Address,
    pub in_call: bool,
    /// The member has written something there that is not saved.
    pub unsaved: bool,
}

enum Page {
    Home,
    Opening,
    Unreachable,
    SignIn {
        session: Session,
        /// Whether a Link code can be typed here.
        codes: bool,
        step: Step,
    },
    /// This app and the Installation cannot work together.
    Outdated(Outdated),
}

enum Step {
    Form,
    Checking,
    /// The browser was opened, and has not opened this program back yet.
    Browser(Way),
    /// The number both sides show.
    Compare(String),
    /// A link has signed this member in, and whoever is at the window did not ask for that.
    /// However this step ends without a yes, so does the session.
    LetIn(Box<(Unasked, PublicUser)>),
}

/// A page of the Installation that ends with a button that opens this program.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// For who is signed in there.
    SignIn,
    LinkCode,
    Recover,
    Join,
}

impl Way {
    fn path(self) -> &'static str {
        match self {
            Self::SignIn => "/desktop/sign-in",
            Self::LinkCode => "/link-device",
            Self::Recover => "/recover",
            Self::Join => "/invite",
        }
    }

    /// What to do there, and which button leads back.
    fn help(self) -> (Word, Word) {
        match self {
            Self::SignIn => (own::ALLOW_BROWSER, words::DESKTOP_OPEN),
            _ => (own::RETURN_BROWSER, words::DESKTOP_OPEN_IN_APP),
        }
    }
}

#[derive(Clone)]
enum Remember {
    /// Also when it is remembered already.
    No,
    As(String),
    /// A link brought the member here. That alone saves nothing.
    OnceSignedIn,
}

#[derive(Clone)]
struct Going {
    address: Address,
    remember: Remember,
    /// The link that started a sign-in in the browser.
    link: Option<String>,
    /// The member has agreed to end the call they are in.
    ends_call: bool,
}

impl Going {
    fn to(address: Address) -> Self {
        Self {
            address,
            remember: Remember::No,
            link: None,
            ends_call: false,
        }
    }
}

/// How far a sign-in has come.
enum Progress {
    /// This page has to be opened in the browser now.
    Browser(Way, String),
    /// A link came that starts no sign-in here. The next one still may.
    NotThisLink(Trouble),
    Number(String),
}

/// Work outside the window. Dropped, it stops, and nothing hears of it any more.
struct Running {
    work: AbortHandle,
    _then: Task<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.work.abort();
    }
}

pub struct Entry {
    runtime: Handle,
    /// A script drives the window. It neither finds nor leaves anything on this computer.
    lab: bool,
    keep: Arc<Keep>,
    saved: Installations,
    links: Links,
    desk: Rc<dyn Desk>,
    updates: Entity<Updates>,
    current: Option<Current>,
    /// What ended while the member was busy elsewhere, until they have been told.
    ended: HashMap<Address, Ending>,
    page: Page,
    going: Option<Going>,
    running: Option<Running>,
    address: Entity<Field>,
    name: Entity<Field>,
    code: Entity<Field>,
    remember: bool,
    /// What went wrong, or else what happened.
    said: Option<(Word, bool)>,
    /// The control that is most likely wanted on a page.
    first: FocusHandle,
    places: HashMap<Address, Place>,
    area: Scrolled,
}

impl EventEmitter<Outcome> for Entry {}

impl Entry {
    pub fn new(
        runtime: Handle,
        lab: bool,
        start: &Start,
        updates: Entity<Updates>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&updates, |_, _, cx| cx.notify()).detach();
        let address = cx.new(|cx| {
            let example = |_: &App| "chat.example.com".into();
            Field::new(Kind::Line, own::ADDRESS, window, cx).hint_with(example)
        });
        let name = cx.new(|cx| Field::new(Kind::Line, own::NAME, window, cx));
        let code = cx.new(|cx| {
            let from = |cx: &App| {
                let place = say(words::SETTINGS_ACCOUNT, cx);
                fill(say(own::CODE_HINT, cx), "place", place).into()
            };
            Field::new(Kind::Line, words::LINK_CODE_LABEL, window, cx).hint_with(from)
        });
        for field in [&address, &name] {
            cx.subscribe_in(field, window, |this, _, _: &Submitted, window, cx| {
                this.connect(window, cx);
            })
            .detach();
        }
        cx.subscribe_in(&code, window, |this, _, _: &Submitted, window, cx| {
            this.use_typed_code(window, cx);
        })
        .detach();
        Self {
            runtime,
            lab,
            keep: start.keep.clone(),
            saved: start.saved.clone(),
            links: start.links.clone(),
            desk: start.desk.clone(),
            updates,
            current: None,
            ended: HashMap::new(),
            page: Page::Home,
            going: None,
            running: None,
            address,
            name,
            code,
            remember: true,
            said: None,
            first: cx.focus_handle(),
            places: HashMap::new(),
            area: Scrolled::default(),
        }
    }

    /// As the program starts: where a link or the command line points, or else the
    /// default.
    pub fn start(
        &mut self,
        address: Option<&str>,
        link: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(link) = link {
            self.show_home(window, cx);
            return self.follow(link, window, cx);
        }
        let address = match address.map(Address::typed) {
            Some(Ok(address)) => Some(address),
            Some(Err(trouble)) => {
                self.show_home(window, cx);
                return self.fail(trouble, cx);
            }
            None => self.saved.to_open().cloned(),
        };
        match address {
            Some(address) => self.travel(Going::to(address), window, cx),
            None => self.show_home(window, cx),
        }
    }

    pub fn set_current(&mut self, current: Option<Current>, cx: &mut Context<Self>) {
        self.current = current;
        cx.notify();
    }

    /// Home, and with it the end of whatever was under way here.
    pub fn show_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.running = None;
        self.going = None;
        // One at a time: the next is told when Home is shown again.
        let ended = self.ended.keys().next().cloned();
        let why = ended.and_then(|address| self.ended.remove(&address));
        self.said = why.map(Ending::words);
        self.show(Page::Home, window, cx);
    }

    /// The session ended while the Installation was open.
    pub fn signed_out(
        &mut self,
        address: Address,
        why: Why,
        looking_around: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.current = None;
        if !looking_around {
            self.travel(Going::to(address), window, cx);
            self.said = Some(because(why));
            return;
        }
        self.ended_meanwhile(address, Ending::SignedOut(why), window, cx);
    }

    /// It takes nothing from a member who is looking around here.
    fn ended_meanwhile(
        &mut self,
        address: Address,
        ending: Ending,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.page, Page::Home) {
            self.said = Some(ending.words());
            if self.first.is_focused(window) {
                // It was on the way back, which is gone.
                self.focus_first(window, cx);
            }
        } else {
            self.ended.insert(address, ending);
        }
        cx.notify();
    }

    /// Learned while the Installation was open.
    pub fn outdated(
        &mut self,
        address: Address,
        which: Outdated,
        looking_around: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.current = None;
        if looking_around {
            return self.ended_meanwhile(address, Ending::Outdated(which), window, cx);
        }
        self.running = None;
        self.said = None;
        self.going = Some(Going::to(address));
        self.show(Page::Outdated(which), window, cx);
    }

    /// A `voxly:` link that started this program. Any page can open one.
    pub fn follow(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = OpenLink::read(text) else {
            return self.fail(Trouble::OpenLinkInvalid, cx);
        };
        // The page the member is on, and what is open, may be of an address they did not save.
        // A link does not change that.
        let here = self.going.as_ref();
        let here = here.filter(|going| going.address == link.address);
        let is_open = self.current.as_ref().map(|it| &it.address) == Some(&link.address);
        let is_here = here.is_some();
        let is_saved = self.saved.get(&link.address).is_some();
        let known = is_here || is_open || is_saved;
        let remember = here.map_or(Remember::OnceSignedIn, |going| going.remember.clone());
        let going = Going {
            address: link.address,
            remember,
            link: link.launch.map(|_| text.to_owned()),
            ends_call: false,
        };
        // Leaving what is open is for the member to decide, wherever a link leads.
        let leaves = self.current.is_some() && !is_open && !is_here;
        if known && !leaves {
            return self.go(going, window, cx);
        }
        let (this, address) = (cx.weak_entity(), going.address.origin());
        let question = Question {
            title: own::LINK_TITLE.into(),
            copy: (move |cx: &App| {
                let help = if known {
                    own::LINK_LEAVES
                } else {
                    own::LINK_HELP
                };
                fill(say(help, cx), "address", &address).into()
            })
            .into(),
            confirm: own::OPEN.into(),
            tone: Tone::Primary,
            typed: None,
            act: Rc::new(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.go(going.clone(), window, cx));
            }),
        };
        question
            .dialog("open-link", window, cx)
            .otherwise(&self.first)
            .open(window, cx);
    }

    /// Whether something has begun here that another link would undo.
    pub fn is_signing_in(&self) -> bool {
        let Page::SignIn { step, .. } = &self.page else {
            return false;
        };
        !matches!(step, Step::Form)
    }

    /// The member asked for a newer version, and Home is shown.
    pub fn look_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.updates.read(cx).are_possible() {
            self.updates.update(cx, |updates, _| updates.look());
        } else {
            self.said = Some((own::NO_UPDATES_YET, false));
        }
        cx.notify();
    }

    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = Address::typed(self.address.read(cx).trimmed());
        let name = self.name.read(cx).trimmed().to_string();
        let checked = typed.and_then(|address| tidy(&name).map(|_| address));
        let address = match checked {
            Ok(address) => address,
            Err(trouble) => return self.fail(trouble, cx),
        };
        let remember = if self.remember {
            Remember::As(name)
        } else {
            Remember::No
        };
        let going = Going {
            address,
            remember,
            link: None,
            ends_call: false,
        };
        self.go(going, window, cx);
    }

    /// Before something that would lose what is not saved. The key is that of what follows.
    pub fn ask_about_unsaved(
        &mut self,
        key: &'static str,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = &self.current else { return };
        let (this, title) = (cx.weak_entity(), self.title_of(&current.address));
        let question = Question {
            title: words::UNSAVED_MESSAGE.into(),
            copy: (move |cx: &App| fill(say(own::UNSAVED_HELP, cx), "name", &title).into()).into(),
            confirm: own::UNSAVED_CONFIRM.into(),
            tone: Tone::Danger,
            typed: None,
            act: Rc::new(move |window, cx| {
                let _ = this.update(cx, |this, cx| then(this, window, cx));
            }),
        };
        question
            .dialog(key, window, cx)
            .otherwise(&self.first)
            .open(window, cx);
    }

    /// Asks first when that would end a call or lose something unsaved.
    fn go(&mut self, going: Going, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = &self.current else {
            return self.travel(going, window, cx);
        };
        if current.address == going.address {
            self.remember(&going.remember, &going.address, cx);
            return cx.emit(Outcome::Back);
        }
        if current.unsaved {
            let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                if let Some(current) = &mut this.current {
                    current.unsaved = false;
                }
                cx.emit(Outcome::Discard);
                this.go(going.clone(), window, cx);
            };
            return self.ask_about_unsaved("unsaved", go, window, cx);
        }
        if !current.in_call {
            return self.travel(going, window, cx);
        }
        let travel = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let ends_call = true;
            let going = going.clone();
            this.travel(Going { ends_call, ..going }, window, cx);
        };
        self.ask_to_end_the_call("end-call", travel, window, cx);
    }

    fn ask_to_end_the_call(
        &mut self,
        key: &'static str,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = &self.current else { return };
        let (this, title) = (cx.weak_entity(), self.title_of(&current.address));
        let question = Question {
            title: own::CALL_TITLE.into(),
            copy: (move |cx: &App| fill(say(own::CALL_HELP, cx), "name", &title).into()).into(),
            confirm: own::CALL_CONFIRM.into(),
            tone: Tone::Danger,
            typed: None,
            act: Rc::new(move |window, cx| {
                let _ = this.update(cx, |this, cx| then(this, window, cx));
            }),
        };
        question
            .dialog(key, window, cx)
            .otherwise(&self.first)
            .open(window, cx);
    }

    /// The member is in at another Installation, and a call began at the open one meanwhile.
    /// A no leaves them where they are. Unsaved nicknames cannot come up here: they are asked
    /// about before the member sets out, and turning back gives up the other sign-in.
    pub fn ask_before_entering(
        &mut self,
        entered: Entered,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let enter = move |_: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            let (ends_call, entered) = (true, entered.clone());
            let entered = Entered {
                ends_call,
                ..entered
            };
            cx.emit(Outcome::Entered(Box::new(entered)));
        };
        self.ask_to_end_the_call("enter-call", enter, window, cx);
    }

    /// The member is back at the Installation that is open. Nothing may take them from it
    /// later on.
    pub fn left(&mut self, cx: &mut Context<Self>) {
        self.running = None;
        self.going = None;
        self.page = Page::Home;
        cx.notify();
    }

    /// The open Installation and its call stay until somebody has got in here.
    fn travel(&mut self, going: Going, window: &mut Window, cx: &mut Context<Self>) {
        self.said = None;
        let opening = Session::open(going.address.clone(), self.keep.clone());
        let opening = self.runtime.spawn(opening);
        self.going = Some(going);
        self.show(Page::Opening, window, cx);
        self.run(opening, window, cx, Self::opened);
    }

    fn opened(
        &mut self,
        opened: anyhow::Result<Opened>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(going) = self.going.clone() else {
            return;
        };
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) => {
                let trouble = Trouble::of(&error);
                log::info!("the installation did not open: {trouble}");
                let page = match trouble {
                    Trouble::Outdated(which) => {
                        self.ended.remove(&going.address);
                        Page::Outdated(which)
                    }
                    _ => Page::Unreachable,
                };
                return self.show(page, window, cx);
            }
        };
        // It is Voxly, so the address is worth remembering.
        if let Remember::As(_) = going.remember {
            self.remember(&going.remember, &going.address, cx);
            self.address.update(cx, |field, cx| field.set("", cx));
            self.name.update(cx, |field, cx| field.set("", cx));
        }
        match opened {
            Opened::SignedIn(session, user) => {
                self.ended.remove(session.address());
                self.enter(session, user, cx);
            }
            Opened::SignedOut {
                session,
                why,
                codes,
            } => {
                let ended = self.ended.remove(session.address());
                if why.is_some() {
                    cx.emit(Outcome::Over(session.address().clone()));
                }
                let ended = match ended {
                    Some(Ending::SignedOut(why)) => Some(why),
                    _ => None,
                };
                if let Some(why) = why.or(ended) {
                    self.said = Some(because(why));
                }
                let page = Page::SignIn {
                    session,
                    codes,
                    step: Step::Form,
                };
                self.show(page, window, cx);
                let link = self.going.as_mut().and_then(|going| going.link.take());
                if let Some(link) = link {
                    self.use_link(link, window, cx);
                }
            }
        }
    }

    fn remember(&mut self, how: &Remember, address: &Address, cx: &mut Context<Self>) {
        if let Remember::As(name) = how
            && let Err(trouble) = self.saved.remember(address, name)
        {
            self.fail(trouble, cx);
        }
    }

    /// After a finished sign-in, a remembered address is the one to open next time.
    fn signed_in(&mut self, session: Session, user: PublicUser, cx: &mut Context<Self>) {
        let address = session.address().clone();
        let by_link = matches!(
            self.going,
            Some(Going {
                remember: Remember::OnceSignedIn,
                ..
            })
        );
        // Why they could not be saved is in the log. The member is in all the same.
        if by_link {
            let _ = self.saved.remember(&address, "");
        }
        let _ = self.saved.signed_in(&address);
        self.enter(session, user, cx);
    }

    fn enter(&mut self, session: Session, user: PublicUser, cx: &mut Context<Self>) {
        let kept = session.is_kept() || self.lab;
        self.code.update(cx, |code, cx| code.set("", cx));
        self.running = None;
        let (link, ends_call) = self
            .going
            .take()
            .map_or((None, false), |going| (going.link, going.ends_call));
        self.said = None;
        self.page = Page::Home;
        cx.emit(Outcome::Entered(Box::new(Entered {
            session,
            user,
            said: (!kept).then_some(own::NOT_KEPT),
            launch: link.and_then(|link| OpenLink::read(&link)?.launch),
            ends_call,
        })));
        cx.notify();
    }

    pub fn title_of(&self, address: &Address) -> String {
        self.saved
            .get(address)
            .map_or_else(|| address.short(), Installation::title)
    }

    pub fn remembers(&self, address: &Address) -> bool {
        self.saved.get(address).is_some()
    }

    fn use_typed_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.code.read(cx).trimmed().to_string();
        self.use_code(code, window, cx);
    }

    /// The member typed it here.
    pub fn use_code(&mut self, code: String, window: &mut Window, cx: &mut Context<Self>) {
        if !code.is_empty() {
            let claim = |session: Session, _| async move { session.claim(&code).await };
            self.sign_in(claim, window, cx);
        }
    }

    /// Something else opened it. Whoever approves is not known to be the member at this
    /// window, so they are asked before it counts.
    fn use_link(&mut self, link: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.begin(window, cx) else {
            return;
        };
        let _runtime = self.runtime.enter();
        let unasked = session.unasked();
        let work = move |tell: mpsc::UnboundedSender<Progress>| async move {
            let session = unasked.session();
            let claim = session.claim(&link).await?;
            let _ = tell.send(Progress::Number(claim.confirmation.clone()));
            let user = session.collect(claim).await?;
            Ok((unasked, user))
        };
        self.wait_for(session, work, window, cx, |this, signed, window, cx| {
            this.desk.show(window, cx);
            this.step(Step::LetIn(Box::new(signed)), window, cx);
        });
    }

    fn let_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::SignIn { step, .. } = &mut self.page else {
            return;
        };
        if !matches!(step, Step::LetIn(_)) {
            return;
        }
        if let Step::LetIn(signed) = std::mem::replace(step, Step::Checking) {
            let (unasked, user) = *signed;
            window.focus(&self.first, cx);
            self.signed_in(unasked.accept(), user, cx);
        }
    }

    /// The program ends, and may be gone before something beside it is done. So this waits,
    /// but not for long: Windows ends a program that does not answer.
    pub fn end(&mut self) {
        self.running = None;
        let Page::SignIn { step, .. } = &mut self.page else {
            return;
        };
        if let Step::LetIn(signed) = std::mem::replace(step, Step::Form) {
            let refusing = signed.0.refuse();
            let _ = self
                .runtime
                .block_on(async { tokio::time::timeout(LAST_WORDS, refusing).await });
        }
    }

    /// Opens a page of this Installation, and waits for the link that page opens.
    fn use_browser(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        let links = self.links.clone();
        let claim = move |session: Session, tell: mpsc::UnboundedSender<Progress>| async move {
            // Before the browser asks for an approval that could not be used.
            session.check_version().await?;
            let mut listening = links.borrow()?;
            let page = format!("{}{}", session.origin(), way.path());
            let _ = tell.send(Progress::Browser(way, page));
            loop {
                let link = listening.link().await?;
                let error = match session.claim(&link).await {
                    Ok(claim) => {
                        let is_elsewhere = |link: &OpenLink| link.address != *session.address();
                        for link in listening.end() {
                            if OpenLink::read(&link).is_some_and(|it| is_elsewhere(&it)) {
                                links.pass_on(&link);
                            }
                        }
                        return Ok(claim);
                    }
                    Err(error) => error,
                };
                let trouble = match Trouble::of(&error) {
                    // It would have opened today's Voxly, had this sign-in not waited.
                    Trouble::OpenLinkElsewhere if links.pass_on(&link) => continue,
                    trouble @ (Trouble::OpenLinkUsed
                    | Trouble::OpenLinkInvite
                    | Trouble::OpenLinkInvalid
                    | Trouble::OpenLinkElsewhere) => trouble,
                    // The page can open its link again.
                    trouble if trouble.may_pass() => trouble,
                    _ => return Err(error),
                };
                let _ = tell.send(Progress::NotThisLink(trouble));
            }
        };
        self.sign_in(claim, window, cx);
    }

    /// The session to sign in with, unless a sign-in is under way already.
    fn begin(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Session> {
        let Page::SignIn { session, step, .. } = &mut self.page else {
            return None;
        };
        if !matches!(step, Step::Form) {
            return None;
        }
        *step = Step::Checking;
        let session = session.clone();
        self.said = None;
        window.focus(&self.first, cx);
        cx.notify();
        Some(session)
    }

    fn sign_in<F: Future<Output = anyhow::Result<Claim>> + Send + 'static>(
        &mut self,
        claim: impl FnOnce(Session, mpsc::UnboundedSender<Progress>) -> F,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.begin(window, cx) else {
            return;
        };
        let work = {
            let session = session.clone();
            move |tell: mpsc::UnboundedSender<Progress>| {
                let claim = claim(session.clone(), tell.clone());
                async move {
                    let claim = claim.await?;
                    let _ = tell.send(Progress::Number(claim.confirmation.clone()));
                    let user = session.collect(claim).await?;
                    Ok((session, user))
                }
            }
        };
        self.wait_for(session, work, window, cx, |this, (session, user), _, cx| {
            this.signed_in(session, user, cx);
        });
    }

    /// Shows how far a sign-in has come, and why it ended if it did.
    fn wait_for<T: Send + 'static, F: Future<Output = anyhow::Result<T>> + Send + 'static>(
        &mut self,
        session: Session,
        work: impl FnOnce(mpsc::UnboundedSender<Progress>) -> F,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let (tell, mut told) = mpsc::unbounded_channel();
        let work = work(tell);
        let signing = self.runtime.spawn(async move {
            work.await.inspect_err(|error| {
                log::info!("the sign-in ended: {}", in_the_log(&session, error));
            })
        });
        let steps = cx.spawn_in(window, async move |this, cx| {
            while let Some(progress) = told.recv().await {
                let _ = this.update_in(cx, |this, window, cx| this.progress(progress, window, cx));
            }
        });
        self.run(signing, window, cx, move |this, signed, window, cx| {
            drop(steps);
            let error = match signed {
                Ok(signed) => return then(this, signed, window, cx),
                Err(error) => error,
            };
            match Trouble::of(&error) {
                Trouble::Outdated(which) => this.show(Page::Outdated(which), window, cx),
                trouble => {
                    this.step(Step::Form, window, cx);
                    this.fail(trouble, cx);
                }
            }
        });
    }

    fn progress(&mut self, progress: Progress, window: &mut Window, cx: &mut Context<Self>) {
        match progress {
            Progress::Browser(way, page) => {
                cx.open_url(&page);
                self.step(Step::Browser(way), window, cx);
            }
            Progress::NotThisLink(trouble) => {
                self.desk.show(window, cx);
                self.fail(trouble, cx);
            }
            Progress::Number(number) => {
                // The browser is in front, and the number is here.
                self.desk.show(window, cx);
                self.said = None;
                self.step(Step::Compare(number), window, cx);
            }
        }
    }

    fn run<T: Send + 'static>(
        &mut self,
        work: JoinHandle<anyhow::Result<T>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.running = Some(Running {
            work: work.abort_handle(),
            _then: cx.spawn_in(window, async move |this, cx| {
                let result = match work.await {
                    Ok(result) => result,
                    Err(error) if error.is_cancelled() => return,
                    Err(error) => Err(error.into()),
                };
                let _ = this.update_in(cx, |this, window, cx| then(this, result, window, cx));
            }),
        });
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.running = None;
        self.step(Step::Form, window, cx);
    }

    fn step(&mut self, next: Step, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::SignIn { step, .. } = &mut self.page {
            *step = next;
            self.focus_first(window, cx);
            cx.notify();
        }
    }

    fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.area = Scrolled::default();
        self.focus_first(window, cx);
        cx.notify();
    }

    /// What had the focus may be gone with its page.
    pub fn focus_first(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.page {
            Page::Home if self.saved.list().is_empty() && self.current.is_none() => {
                self.address.update(cx, |field, cx| field.focus(window, cx));
            }
            Page::SignIn {
                codes: true,
                step: Step::Form,
                ..
            } => self.code.update(cx, |field, cx| field.focus(window, cx)),
            _ => window.focus(&self.first, cx),
        }
    }

    fn fail(&mut self, trouble: Trouble, cx: &mut Context<Self>) {
        self.said = Some((what_went_wrong(trouble), true));
        cx.notify();
    }

    fn change(
        &mut self,
        change: impl FnOnce(&mut Installations) -> Result<(), Trouble>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.said = None;
        let changed = change(&mut self.saved);
        if let Err(trouble) = changed {
            self.fail(trouble, cx);
        }
        cx.notify();
        changed.is_ok()
    }

    fn ask_rename(&mut self, address: &Address, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.saved.get(address).and_then(|it| it.name.clone());
        let (this, address) = (cx.weak_entity(), address.clone());
        let rename = Rename {
            title: own::RENAME_TITLE,
            label: own::NAME,
            confirm: own::SAVE_NAME,
            length: (0, LONGEST_NAME),
            wrong_length: own::BAD_NAME,
            hint: false,
            failed: words::DESKTOP_SETTINGS_FAILED,
            save: Rc::new(move |name, _, cx| {
                let saved = this.update(cx, |this, cx| {
                    this.change(|saved| saved.rename(&address, &name), cx)
                });
                Task::ready(saved.unwrap_or(false))
            }),
        };
        rename
            .dialog("rename", &now.unwrap_or_default(), window, cx)
            .otherwise(&self.first)
            .open(window, cx);
    }

    fn ask_forget(&mut self, address: &Address, window: &mut Window, cx: &mut Context<Self>) {
        let (this, address) = (cx.weak_entity(), address.clone());
        let title = self.title_of(&address);
        let question = Question {
            title: own::FORGET_TITLE.into(),
            copy: (move |cx: &App| {
                let help = fill(say(own::FORGET_HELP, cx), "name", &title);
                fill(&help, "button", say(words::COMMON_LOGOUT, cx)).into()
            })
            .into(),
            confirm: own::FORGET.into(),
            tone: Tone::Danger,
            typed: None,
            act: Rc::new(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.change(|saved| saved.forget(&address), cx) {
                        cx.emit(Outcome::Forget(address.clone()));
                    }
                    // The row that had the focus is gone.
                    this.focus_first(window, cx);
                });
            }),
        };
        question
            .dialog("forget", window, cx)
            .otherwise(&self.first)
            .open(window, cx);
    }

    fn home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let title = say(words::DESKTOP_SETTINGS_HOME, cx);
        let back = self.current.as_ref().map(|current| {
            let title = self.title_of(&current.address);
            let label = fill(say(own::BACK_TO, cx), "name", &title);
            Button::new(
                look,
                "back",
                label,
                Tone::Primary,
                cx.listener(|_, _, _, cx| cx.emit(Outcome::Back)),
            )
            .focus(&self.first)
        });
        let list = self.saved.list().to_vec();
        let has_back = back.is_some();
        let rows: Vec<_> = list
            .iter()
            .enumerate()
            .map(|(index, one)| self.row(one, index == 0 && !has_back, look, window, cx))
            .collect();
        let saved = (!rows.is_empty()).then(|| {
            let has_default = self.saved.has_default();
            let startup = say(words::DESKTOP_SETTINGS_STARTUP, cx);
            card(look)
                .child(heading(own::SAVED, 2, cx))
                .child(
                    div()
                        .id("saved")
                        .role(Role::List)
                        .aria_label(say(own::SAVED, cx))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(rows),
                )
                .when(has_default, |card| {
                    let turn = cx.listener(|this, on: &bool, _, cx| {
                        let on = *on;
                        this.change(|saved| saved.set_open_at_start(on), cx);
                    });
                    let on = self.saved.open_at_start();
                    card.child(switch(look, "startup", startup, on, turn))
                })
        });
        let remember = switch(
            look,
            "remember",
            say(own::REMEMBER, cx),
            self.remember,
            cx.listener(|this, on: &bool, _, cx| {
                this.remember = *on;
                cx.notify();
            }),
        );
        let connect = card(look)
            .child(heading(own::CONNECT_TITLE, 2, cx))
            .when(list.is_empty(), |card| {
                card.child(quiet(look, say(own::HOME_EMPTY, cx)))
            })
            .child(self.address.clone())
            .child(self.name.clone())
            .child(remember)
            .child(Button::new(
                look,
                "connect",
                say(own::CONNECT, cx),
                if list.is_empty() {
                    Tone::Primary
                } else {
                    Tone::Ghost
                },
                cx.listener(|this, _, window, cx| this.connect(window, cx)),
            ));
        page()
            .child(brand(look, title.into(), None, cx))
            .children(back.map(|back| div().max_w(px(WIDTH)).child(back)))
            .children(self.line(look, cx))
            .children(saved)
            .child(connect)
            .children(self.updates(look, cx))
            .children(self.desk.keeps_hidden().then(|| general(look, cx)))
            .child(appearance(look, cx))
            .into_any_element()
    }

    fn row(
        &mut self,
        one: &Installation,
        first: bool,
        look: &'static Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let origin = one.address.origin();
        let title = SharedString::from(one.title());
        let place = self.places.entry(one.address.clone()).or_default().clone();
        let key = menu_key(&one.address);
        let is_default = self.saved.is_default(&one.address);
        let named = |word| fill(say(word, cx), "name", &title);
        let (launch, more) = (named(own::LAUNCH_ONE), named(own::MORE_FOR));
        let address = one.address.clone();
        let launch = Button::new(
            look,
            SharedString::from(format!("launch-{origin}")),
            say(own::LAUNCH, cx),
            if is_default {
                Tone::Primary
            } else {
                Tone::Ghost
            },
            cx.listener(move |this, _, window, cx| {
                this.go(Going::to(address.clone()), window, cx);
            }),
        )
        .spoken(launch);
        let launch = if first {
            launch.focus(&self.first)
        } else {
            launch
        };
        let (entry, address) = (cx.entity(), one.address.clone());
        let more = IconButton::new(
            look,
            SharedString::from(format!("more-{origin}")),
            more,
            icons::MORE,
            move |_, window, cx| open_menu(&entry, address.clone(), window, cx),
        )
        .opens(layers::is_open(&key, window, cx));
        div()
            .id(SharedString::from(origin.clone()))
            .role(Role::ListItem)
            .aria_label(title.clone())
            .p(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(look.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .when(is_default, |line| {
                                line.child(marks::tag(look, say(own::DEFAULT, cx)))
                            }),
                    )
                    .child(quiet(look, origin).truncate()),
            )
            .child(launch)
            .child(div().relative().child(place.mark()).child(more))
            .into_any_element()
    }

    fn opening(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let said = say(own::OPENING, cx);
        let card = card(look)
            .id("opening")
            .role(Role::Status)
            .aria_label(said)
            .child(heading(own::OPENING, 1, cx))
            .children(self.where_to(look))
            .child(self.another(look, cx));
        page()
            .child(card)
            .children(self.line(look, cx))
            .into_any_element()
    }

    fn unreachable(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let title = self
            .going
            .as_ref()
            .map(|going| self.title_of(&going.address));
        let title = fill(
            say(own::UNREACHABLE, cx),
            "name",
            &title.unwrap_or_default(),
        );
        let help = say(own::UNREACHABLE_HELP, cx);
        let card = card(look)
            .id("unreachable")
            .role(Role::Alert)
            .aria_label(format!("{title}. {help}"))
            .child(heading_of(title.into(), 1, cx))
            .children(self.where_to(look))
            .child(help)
            .child(
                Button::new(
                    look,
                    "retry",
                    say(words::COMMON_RETRY, cx),
                    Tone::Primary,
                    cx.listener(|this, _, window, cx| {
                        if let Some(going) = this.going.clone() {
                            this.travel(going, window, cx);
                        }
                    }),
                )
                .focus(&self.first),
            )
            .child(self.elsewhere(look, cx));
        page()
            .child(card)
            .children(self.line(look, cx))
            .into_any_element()
    }

    fn outdated_page(&self, which: Outdated, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let (title, help) = outdated(which);
        let card = card(look)
            .id("outdated")
            .role(Role::Alert)
            .aria_label(format!("{}. {}", say(title, cx), say(help, cx)))
            .child(heading(title, 1, cx))
            .children(self.where_to(look))
            .child(say(help, cx))
            .child(
                Button::new(
                    look,
                    "use-browser",
                    say(own::OPEN_BROWSER, cx),
                    Tone::Primary,
                    cx.listener(|this, _, _, cx| {
                        if let Some(going) = &this.going {
                            cx.open_url(&going.address.origin());
                        }
                    }),
                )
                .focus(&self.first),
            )
            .child(self.elsewhere(look, cx));
        page().child(card).into_any_element()
    }

    fn sign_in_page(&self, codes: bool, step: &Step, cx: &mut Context<Self>) -> AnyElement {
        let look = look(cx);
        let title: SharedString = match step {
            Step::LetIn(signed) => {
                fill(say(own::LET_IN_TITLE, cx), "name", &signed.1.nickname).into()
            }
            _ => say(words::DESKTOP_SIGN_IN_START_TITLE, cx).into(),
        };
        let card = card(look)
            .child(heading_of(title, 1, cx))
            .children(self.where_to(look));
        let cancel = || {
            Button::new(
                look,
                "cancel-sign-in",
                say(words::COMMON_CANCEL, cx),
                Tone::Ghost,
                cx.listener(|this, _, window, cx| this.cancel(window, cx)),
            )
            .focus(&self.first)
        };
        let card = match step {
            Step::Compare(number) => card
                .child(say(words::LINK_CONFIRMATION_HINT, cx))
                .child(
                    div()
                        .id("number")
                        .role(Role::Status)
                        .aria_label(number.clone())
                        .py(px(16.))
                        .flex()
                        .justify_center()
                        .text_size(px(30.))
                        .font_family(fonts(cx).code.clone())
                        .font_weight(FontWeight::BOLD)
                        .child(SharedString::from(number.clone())),
                )
                .child(quiet(look, say(words::LINK_WAITING_TITLE, cx)))
                .child(cancel()),
            Step::Browser(way) => {
                let (help, button) = way.help();
                let help = fill(say(help, cx), "place", say(words::SETTINGS_ACCOUNT, cx));
                card.child(fill(&help, "button", say(button, cx)))
                    .child(quiet(look, say(words::DESKTOP_SIGN_IN_WAITING, cx)))
                    .child(cancel())
            }
            Step::LetIn(signed) => {
                // The nickname last: it is the only part that somebody else wrote.
                let address = signed.0.session().address().origin();
                let help = fill(say(own::LET_IN_HELP, cx), "address", &address);
                let help = fill(&help, "name", &signed.1.nickname);
                let help = div()
                    .id("let-in-help")
                    .role(Role::Alert)
                    .aria_label(help.clone())
                    .child(help);
                card.child(help).child(cancel()).child(Button::new(
                    look,
                    "let-in",
                    say(own::LET_IN, cx),
                    Tone::Primary,
                    cx.listener(|this, _, window, cx| this.let_in(window, cx)),
                ))
            }
            Step::Checking => card
                .child(quiet(look, say(words::COMMON_CHECKING, cx)))
                .child(cancel()),
            Step::Form => card.children(self.ways_in(codes, look, cx)),
        };
        page()
            .children(self.line(look, cx))
            .child(card)
            .when(matches!(step, Step::Form), |page| {
                page.child(if codes || self.links.can_arrive() {
                    self.elsewhere(look, cx)
                } else {
                    self.another(look, cx)
                })
            })
            .into_any_element()
    }

    fn ways_in(&self, codes: bool, look: &'static Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut ways = Vec::new();
        let returns = self.links.can_arrive();
        if returns {
            let button = Button::new(
                look,
                "browser",
                say(words::DESKTOP_SIGN_IN_TITLE, cx),
                Tone::Primary,
                cx.listener(|this, _, window, cx| {
                    this.use_browser(Way::SignIn, window, cx);
                }),
            );
            let button = if codes {
                button
            } else {
                button.focus(&self.first)
            };
            ways.push(button.into_any_element());
        }
        if codes {
            let (label, tone) = if returns {
                (words::DESKTOP_SIGN_IN_USE_CODE, Tone::Ghost)
            } else {
                (words::LINK_CONTINUE, Tone::Primary)
            };
            ways.push(self.code.clone().into_any_element());
            ways.push(
                Button::new(
                    look,
                    "sign-in",
                    say(label, cx),
                    tone,
                    cx.listener(|this, _, window, cx| this.use_typed_code(window, cx)),
                )
                .into_any_element(),
            );
        } else {
            ways.push(quiet(look, say(own::NO_CODES, cx)).into_any_element());
        }
        if returns {
            // These need what only a browser has: Turnstile, and the code or Invite itself.
            let mut other = |id: &'static str, word, way| {
                let press =
                    cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window, cx| {
                        this.use_browser(way, window, cx);
                    });
                let button = Button::new(look, id, say(word, cx), Tone::Ghost, press);
                ways.push(button.icon(icons::EXTERNAL_LINK).into_any_element());
            };
            if !codes {
                other("code", words::DESKTOP_SIGN_IN_USE_CODE, Way::LinkCode);
            }
            other("recover", words::RECOVERY_LOST_DEVICE, Way::Recover);
            other("join", own::JOIN, Way::Join);
        } else if !codes {
            ways.push(quiet(look, say(own::BROWSER_UNSUPPORTED, cx)).into_any_element());
        }
        ways
    }

    /// The address itself, so that a name cannot stand in for another place.
    fn where_to(&self, look: &'static Look) -> Option<Div> {
        let going = self.going.as_ref()?;
        Some(quiet(look, going.address.origin()))
    }

    /// Without the focus, unless nothing else on the page is wanted more.
    fn elsewhere(&self, look: &'static Look, cx: &mut Context<Self>) -> Button {
        Button::new(
            look,
            "elsewhere",
            say(own::CHOOSE_ANOTHER, cx),
            Tone::Ghost,
            cx.listener(|this, _, window, cx| this.show_home(window, cx)),
        )
        .icon(icons::HOME)
    }

    fn another(&self, look: &'static Look, cx: &mut Context<Self>) -> Button {
        self.elsewhere(look, cx).focus(&self.first)
    }

    fn line(&self, look: &'static Look, cx: &App) -> Option<AnyElement> {
        let (word, wrong) = self.said?;
        Some(said(look, say(word, cx).into(), wrong))
    }
}

impl Render for Entry {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match &self.page {
            Page::Home => self.home(window, cx),
            Page::Opening => self.opening(cx),
            Page::Unreachable => self.unreachable(cx),
            Page::SignIn { codes, step, .. } => self.sign_in_page(*codes, step, cx),
            Page::Outdated(which) => self.outdated_page(*which, cx),
        };
        let area = self.area.clone();
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .id("entry")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.area.handle)
                    .on_key_down(move |event, window, cx| area.key(event, window, cx))
                    .child(page)
                    .child(self.area.follow()),
            )
            .child(Scrollbar::new(look(cx), "scrollbar", &self.area.handle))
    }
}

/// What can be done with a remembered address. Outside the entry, which the menu asks for
/// its rows as it opens.
fn open_menu(entry: &Entity<Entry>, address: Address, window: &mut Window, cx: &mut App) {
    let (place, title) = entry.update(cx, |entry, _| {
        let place = entry.places.entry(address.clone()).or_default().clone();
        (place, entry.title_of(&address))
    });
    let name = move |cx: &App| fill(say(own::MORE_FOR, cx), "name", &title).into();
    let key = menu_key(&address);
    let this = entry.downgrade();
    let rows = move |cx: &App| {
        let Some(entry) = this.upgrade() else {
            return Vec::new();
        };
        let is_default = entry.read(cx).saved.is_default(&address);
        let row =
            |id: &'static str,
             word,
             act: fn(&mut Entry, &Address, &mut Window, &mut Context<Entry>)| {
                let (this, address) = (this.clone(), address.clone());
                Row::act(id, say(word, cx), move |window, cx| {
                    let _ = this.update(cx, |this, cx| act(this, &address, window, cx));
                })
            };
        let default = if is_default {
            own::REMOVE_DEFAULT
        } else {
            own::MAKE_DEFAULT
        };
        vec![
            row("rename", own::RENAME, Entry::ask_rename)
                .icon(icons::EDIT)
                .into(),
            row("default", default, |this, address, _, cx| {
                let on = !this.saved.is_default(address);
                this.change(|saved| saved.set_default(on.then_some(address)), cx);
            })
            .into(),
            row("forget", own::FORGET, Entry::ask_forget)
                .icon(icons::TRASH)
                .danger()
                .into(),
        ]
    };
    Menu::open(key, name, place, rows, window, cx);
}

fn menu_key(address: &Address) -> gpui::ElementId {
    SharedString::from(format!("menu-{}", address.origin())).into()
}

/// The whole of it, but not where.
fn in_the_log(session: &Session, error: &anyhow::Error) -> String {
    session.without_address(&format!("{error:#}"))
}

fn what_went_wrong(trouble: Trouble) -> Word {
    match trouble {
        Trouble::BadAddress => own::BAD_ADDRESS,
        Trouble::NeedsHttps => own::NEEDS_HTTPS,
        Trouble::BadName => own::BAD_NAME,
        Trouble::TooManyAddresses => own::TOO_MANY,
        Trouble::NotSaved => words::DESKTOP_SETTINGS_FAILED,
        Trouble::Unreachable => own::UNREACHABLE_HELP,
        Trouble::Outdated(which) => outdated(which).1,
        Trouble::CodeInvalid => words::LINK_CODE_INVALID,
        Trouble::NeedsBrowser => own::NO_CODES,
        Trouble::OpenLinkInvalid => own::BAD_LINK,
        Trouble::OpenLinkElsewhere => own::LINK_ELSEWHERE,
        Trouble::OpenLinkInvite => own::LINK_IS_INVITE,
        Trouble::OpenLinkUsed | Trouble::Expired => words::DESKTOP_SIGN_IN_EXPIRED,
        Trouble::BrowserUnsupported => own::BROWSER_UNSUPPORTED,
        Trouble::BrowserTaken => own::BROWSER_TAKEN,
        Trouble::BrowserLate => own::BROWSER_LATE,
        Trouble::Refused => words::LINK_REFUSED,
        Trouble::TooOften => own::TOO_OFTEN,
        Trouble::Other => words::DESKTOP_SIGN_IN_FAILED,
    }
}

/// And whether it is trouble, or what the member just asked for.
fn because(why: Why) -> (Word, bool) {
    match why {
        Why::Revoked => (words::SESSION_REVOKED, true),
        Why::Reused => (words::SESSION_REUSED, true),
        Why::DeletionApproved => (words::SESSION_ACCOUNT_DELETION_APPROVED, false),
        Why::DeletedByOwner => (words::SESSION_ACCOUNT_DELETED_BY_OWNER, true),
        Why::ByMember => (own::SIGNED_OUT, false),
        Why::Unreadable => (own::UNREADABLE, true),
    }
}

/// One line that is read out as it appears.
pub fn said(look: &Look, text: SharedString, wrong: bool) -> AnyElement {
    let (role, colour) = if wrong {
        (Role::Alert, look.danger)
    } else {
        (Role::Status, look.muted)
    };
    div()
        .id("said")
        .role(role)
        .aria_label(text.clone())
        .max_w(px(WIDTH))
        .text_color(colour)
        .child(text)
        .into_any_element()
}

const WIDTH: f32 = 480.;
/// How long the end of the program waits for one server. The client's own wait is shorter.
pub const LAST_WORDS: Duration = Duration::from_secs(2);

/// What the window does on this computer. It moves with the rest below.
fn general(look: &'static Look, cx: &App) -> impl IntoElement + use<> {
    let choices = settings::choices(cx);
    let turn = move |on: &bool, _: &mut Window, cx: &mut App| {
        let quit_on_close = *on;
        settings::choose(
            Choices {
                quit_on_close,
                ..choices
            },
            cx,
        );
    };
    let label = say(words::DESKTOP_SETTINGS_QUIT_ON_CLOSE, cx);
    card(look)
        .child(heading(words::SETTINGS_GENERAL, 2, cx))
        .child(switch(
            look,
            "quit-on-close",
            label,
            choices.quit_on_close,
            turn,
        ))
        .child(quiet(
            look,
            say(words::DESKTOP_SETTINGS_QUIT_ON_CLOSE_HINT, cx),
        ))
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
        .w(px(WIDTH))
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

fn switch(
    look: &'static Look,
    id: &'static str,
    label: &'static str,
    on: bool,
    turn: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(Toggle::switch(look, id, label, on, turn))
        .child(label)
}

fn quiet(look: &Look, text: impl Into<SharedString>) -> Div {
    div().text_color(look.muted).child(text.into())
}

/// In the middle, and from the top once there is more than fits.
fn page() -> Div {
    div()
        .min_h_full()
        .py(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(16.))
}

fn card(look: &Look) -> Div {
    div()
        .w(px(WIDTH))
        .p(px(22.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .rounded(px(10.))
        .bg(look.surface)
        .border_1()
        .border_color(look.border)
}

fn heading(title: Word, level: usize, cx: &App) -> impl IntoElement + use<> {
    heading_of(say(title, cx).into(), level, cx)
}

fn heading_of(title: SharedString, level: usize, cx: &App) -> impl IntoElement + use<> {
    div()
        .id(title.clone())
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(title.clone())
        .font_family(fonts(cx).heading.clone())
        .text_size(px(if level == 1 { 20. } else { 16. }))
        .line_height(relative(1.2))
        .font_weight(FontWeight(610.))
        .child(title)
}

// They read what GPUI records only with debug assertions.
#[cfg(all(test, debug_assertions))]
pub mod tests;
