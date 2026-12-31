//! The whole window against a mock server: what a member sees and presses.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    App, Entity, KeyUpEvent, Keystroke, Modifiers, Task, TestAppContext, VisualTestContext, Window,
    px, size,
};
use serde_json::{Value, json};
use tokio::{runtime::Runtime, sync::mpsc};
use voxly_client::{
    installations::Installations,
    updates::{Updater, Version, Waiting},
};
use voxly_media::devices::{Devices, Pretend};
use voxly_platform::{
    links::Links,
    setup::Running,
    shortcuts::{self, Keys},
    tray::Labels,
};

use crate::{
    app::{Start, Voxly},
    desk::{Arrival, Desk},
    listen_to_keys, settings,
    update::Began,
    web::words,
    words::Language,
};

#[path = "../../../client/tests/support/mod.rs"]
pub mod support;

use support::{Folder, Instead, Server, http};

const SELECT_ALL: &str = if cfg!(target_os = "macos") {
    "cmd-a"
} else {
    "ctrl-a"
};

/// Notes what the window asks of the computer around it.
#[derive(Default)]
pub struct Around {
    /// Whether there is an icon beside the clock.
    pub icon: Cell<bool>,
    pub hidden: Cell<bool>,
    pub shown: Cell<usize>,
    pub moved: Cell<usize>,
    pub quit: Cell<usize>,
    pub labels: RefCell<Option<Labels>>,
    pub windows: Cell<Windows>,
    /// What Windows was asked to install.
    pub installs: RefCell<Vec<Version>>,
    /// Whether the program was started again, and as a new version.
    pub again: Cell<Option<bool>>,
    /// And with which link.
    pub link: RefCell<Option<String>>,
    /// An installer that takes its time.
    pub running: RefCell<Option<Running>>,
}

/// What Windows and the member do about an installer.
#[derive(Clone, Copy, Default)]
pub enum Windows {
    #[default]
    Installs,
    Breaks,
    IsRefused,
    StartsNothing,
}

impl Desk for Around {
    fn keeps_hidden(&self) -> bool {
        self.icon.get()
    }

    fn label(&self, labels: Labels) {
        self.labels.replace(Some(labels));
    }

    fn hide(&self, _: &mut Window, _: &mut App) {
        self.hidden.set(true);
    }

    fn show(&self, _: &mut Window, _: &mut App) {
        self.hidden.set(false);
        self.shown.update(|times| times + 1);
    }

    fn bring_into_reach(&self, _: &mut Window, _: &mut App) {
        self.moved.update(|times| times + 1);
    }

    fn install(&self, waiting: &Waiting, _: &mut Window, _: &mut App) -> Task<Began> {
        self.installs.borrow_mut().push(waiting.version);
        if let Some(running) = self.running.take() {
            return Task::ready(Began::Yes(running));
        }
        Task::ready(match self.windows.get() {
            Windows::Installs => Began::Yes(Running::new(|| true)),
            Windows::Breaks => Began::Yes(Running::new(|| false)),
            Windows::IsRefused => Began::Refused,
            Windows::StartsNothing => Began::Failed,
        })
    }

    fn start_again(&self, updated: bool, link: Option<String>) {
        self.again.set(Some(updated));
        self.link.replace(link);
    }

    fn quit(&self, _: &mut App) {
        self.quit.update(|times| times + 1);
    }

    fn end(&self) {}
}

/// A computer, with what is saved on it from one start of the program to the next.
pub struct Computer {
    pub runtime: Runtime,
    pub folder: Folder,
    pub server: Server,
    pub around: Rc<Around>,
    pub links: Links,
    pub sound: Pretend,
    pub keyboard: shortcuts::Pretend,
    /// Where updates come from, once there is a place.
    pub updater: Option<Updater>,
    /// To the program that was started last.
    arrivals: RefCell<Option<mpsc::UnboundedSender<Arrival>>>,
}

impl Computer {
    pub fn new() -> Self {
        let runtime = Runtime::new().unwrap();
        let server = runtime.block_on(Server::start());
        Self {
            runtime,
            folder: Folder::new(),
            server,
            around: Rc::default(),
            links: Links::nowhere(),
            sound: Pretend::default(),
            keyboard: shortcuts::Pretend::default(),
            updater: None,
            arrivals: RefCell::default(),
        }
    }

    /// Something reaches the program from outside its window.
    /// For what comes from another thread.
    pub fn telling(&self) -> mpsc::UnboundedSender<Arrival> {
        self.arrivals.borrow().clone().unwrap()
    }

    pub fn arrives(&self, what: Arrival, cx: &mut VisualTestContext) {
        self.telling().send(what).unwrap();
        cx.run_until_parked();
    }

    pub fn saved(&self) -> Installations {
        Installations::read(Some(self.folder.file("installations.json")))
    }

    pub fn sign_in(&self) {
        self.runtime
            .block_on(self.server.sign_in(self.folder.keep()));
    }

    pub fn sessions(&self) -> usize {
        let files = self.folder.files().into_iter();
        files
            .filter(|file| file.extension().is_some_and(|it| it == "session"))
            .count()
    }

    /// Starts the program.
    pub fn open<'a>(
        &self,
        link: Option<String>,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Voxly>, &'a mut VisualTestContext) {
        cx.executor().allow_parking();
        cx.update(|cx| {
            settings::start(None, Some("en"), cx);
            cx.set_reduce_motion(true);
            listen_to_keys(cx);
        });
        let (tell, arrivals) = mpsc::unbounded_channel();
        self.arrivals.replace(Some(tell));
        let start = Start {
            address: None,
            link,
            keep: self.folder.keep(),
            saved: self.saved(),
            places: Some(self.folder.file("places.json")),
            sound: Some(self.folder.file("sound.json")),
            keys: Keys::Pretend(self.keyboard.clone()),
            placement: Some(self.folder.file("window.json")),
            links: self.links.clone(),
            desk: self.around.clone(),
            updater: self.updater.clone(),
            update_failed: self.around.again.get() == Some(false),
            arrivals,
        };
        let runtime = self.runtime.handle().clone();
        let devices = Devices::Pretend(self.sound.clone());
        let (voxly, cx) =
            cx.add_window_view(|window, cx| Voxly::new(start, devices, false, runtime, window, cx));
        cx.simulate_resize(size(px(1180.), px(1400.)));
        cx.update(|window, _| window.activate_window());
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        (voxly, cx)
    }

    /// Types the address, and lets the program have it.
    pub fn connect(&self, cx: &mut VisualTestContext) {
        go_to(cx, "Installation address");
        cx.simulate_input(&self.server.address);
        press(cx, "Connect");
    }

    pub fn link(&self) -> String {
        let origin = self.server.address.replace(':', "%3A").replace('/', "%2F");
        format!("voxly://open?origin={origin}&launch=12345678-1234-1234-1234-123456789abc")
    }
}

pub fn nodes(cx: &mut VisualTestContext) -> Vec<Value> {
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    let tree: Value = serde_json::from_str(&tree.unwrap()).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes.map(|node| node["aria"].clone()).collect()
}

/// Whether something is said, or a control is there.
pub fn shows(cx: &mut VisualTestContext, text: &str) -> bool {
    let nodes = nodes(cx);
    nodes.iter().any(|aria| {
        let label = aria["label"].as_str().unwrap_or_default();
        label.contains(text)
    })
}

/// The program and the mock server have clocks of their own.
#[track_caller]
pub fn wait_for(cx: &mut VisualTestContext, text: &str) {
    // By the clock, since a round takes longer in a debug build. A server that falls silent is
    // noticed after up to 7.5 seconds.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        if shows(cx, text) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("“{text}” never came: {:#?}", nodes(cx));
}

/// What happens beside the window, where nothing shows it.
#[track_caller]
pub fn wait_until(done: impl Fn() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("it never happened");
}

pub fn focused(cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    let tree: Value = serde_json::from_str(&tree.unwrap()).unwrap();
    let row = tree["active_descendant_focus"].as_str();
    let id = row.or(tree["gpui_focus"].as_str()).unwrap_or_default();
    let label = &tree["nodes"][id]["aria"]["label"];
    label.as_str().unwrap_or_default().to_owned()
}

/// Everything here has to work by Tab and Enter, so that is how the tests get about.
#[track_caller]
pub fn go_to(cx: &mut VisualTestContext, label: &str) {
    for _ in 0..40 {
        if focused(cx) == label {
            return;
        }
        cx.simulate_keystrokes("tab");
    }
    panic!("“{label}” cannot be reached: {:#?}", nodes(cx));
}

pub fn key(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

#[track_caller]
pub fn press(cx: &mut VisualTestContext, label: &str) {
    go_to(cx, label);
    key(cx, "enter");
}

/// A row of a menu that has the focus.
#[track_caller]
pub fn choose(cx: &mut VisualTestContext, row: &str) {
    for _ in 0..10 {
        if focused(cx) == row {
            return key(cx, "enter");
        }
        key(cx, "down");
    }
    panic!("no “{row}” in the menu: {:#?}", nodes(cx));
}

/// What is there for whoever is signed in.
pub const SIGNED_IN: &str = "account menu";

/// As far as the question.
#[track_caller]
pub fn ask_to_sign_out(cx: &mut VisualTestContext) {
    press(cx, "Deniz account menu");
    press(cx, "Log Out");
}

pub fn sign_in_with_code(cx: &mut VisualTestContext) {
    wait_for(cx, "Link code");
    go_to(cx, "Link code");
    cx.simulate_input("ABCD-EFGH");
    key(cx, "enter");
}

#[gpui::test]
fn an_address_is_added_once_and_opens_by_itself_from_then_on(cx: &mut TestAppContext) {
    let computer = Computer::new();
    {
        let (_, cx) = computer.open(None, cx);
        assert_eq!(focused(cx), "Installation address");
        cx.simulate_input(&computer.server.address);
        go_to(cx, "Name (optional)");
        cx.simulate_input("Home server");
        press(cx, "Connect");
        sign_in_with_code(cx);
        wait_for(cx, SIGNED_IN);
        assert!(!shows(cx, "cannot store your sign-in"));
    }
    let saved = computer.saved();
    let address = computer.server.at();
    assert_eq!(saved.get(&address).unwrap().title(), "Home server");
    assert_eq!(saved.to_open(), Some(&address));

    // As after closing the program, or restarting the computer.
    let claims = computer.server.times_asked("POST /api/devices/links/claim");
    let (_, cx) = computer.open(None, cx);
    wait_for(cx, SIGNED_IN);
    let again = computer.server.times_asked("POST /api/devices/links/claim");
    assert_eq!(claims, again, "it signed in again");
}

#[gpui::test]
fn an_address_is_saved_only_when_wanted_and_when_voxly_answers(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let (_, cx) = computer.open(None, cx);
    for (typed, said) in [
        ("http://example.com", "Use HTTPS"),
        ("two words", "not an address Voxly can open"),
    ] {
        go_to(cx, "Installation address");
        key(cx, SELECT_ALL);
        cx.simulate_input(typed);
        press(cx, "Connect");
        assert!(shows(cx, said), "{typed}: {:#?}", nodes(cx));
    }
    go_to(cx, "Installation address");
    key(cx, SELECT_ALL);
    let broken = http(500, "", &json!({}));
    computer
        .server
        .instead("GET /api/health", Instead::Say(broken));
    cx.simulate_input(&computer.server.address);
    press(cx, "Connect");
    wait_for(cx, "Could not connect to");
    assert!(computer.saved().list().is_empty());

    press(cx, "Retry");
    wait_for(cx, "Link code");
    assert_eq!(computer.saved().list().len(), 1);
    // Saved, but nobody has signed in there.
    assert_eq!(computer.saved().to_open(), None);

    press(cx, "Choose another installation");
    let more = format!("More for {}", computer.server.at().short());
    press(cx, &more);
    choose(cx, "Forget address");
    press(cx, "Forget address");
    assert!(computer.saved().list().is_empty());
    assert_eq!(focused(cx), "Installation address");

    go_to(cx, "Remember installation");
    key(cx, "space");
    computer.connect(cx);
    sign_in_with_code(cx);
    wait_for(cx, SIGNED_IN);
    assert!(computer.saved().list().is_empty());
}

#[gpui::test]
fn forgetting_an_address_keeps_the_member_signed_in(cx: &mut TestAppContext) {
    let computer = Computer::new();
    computer.sign_in();
    let address = computer.server.at();
    computer.saved().remember(&address, "Home server").unwrap();
    let (_, cx) = computer.open(None, cx);

    press(cx, "More for Home server");
    choose(cx, "Forget address");
    let dialog = nodes(cx)
        .into_iter()
        .find(|aria| aria["role"] == "Dialog")
        .expect("no question");
    assert_eq!(dialog["label"], "Forget this address?");
    press(cx, "Forget address");
    assert!(!shows(cx, "Home server"));
    assert!(computer.saved().list().is_empty());
    assert_eq!(computer.sessions(), 1);
    assert_eq!(computer.server.times_asked("POST /api/logout"), 0);

    computer.connect(cx);
    wait_for(cx, SIGNED_IN);
}

#[gpui::test]
fn signing_out_ends_the_session_and_keeps_the_address(cx: &mut TestAppContext) {
    let computer = Computer::new();
    computer.sign_in();
    let address = computer.server.at();
    computer.saved().remember(&address, "Home server").unwrap();
    let (_, cx) = computer.open(None, cx);
    press(cx, "Launch Home server");
    wait_for(cx, SIGNED_IN);

    // The server cannot be told, so nothing is over.
    let broken = http(500, "", &json!({}));
    computer
        .server
        .instead("POST /api/logout", Instead::Say(broken));
    ask_to_sign_out(cx);
    assert!(shows(cx, "Sign out?"));
    assert!(shows(cx, "You are signed in to Home server as Deniz."));
    // The safe choice has the focus.
    assert_eq!(focused(cx), "Cancel");
    press(cx, "Log Out");
    wait_for(cx, "you are still signed in");
    assert_eq!(computer.sessions(), 1);

    ask_to_sign_out(cx);
    press(cx, "Log Out");
    wait_for(cx, "You signed out on this computer.");
    wait_for(cx, "Link code");
    assert_eq!(computer.sessions(), 0);
    assert_eq!(computer.saved().list().len(), 1);
}

/// The browser may be signed in as somebody else than the member thinks.
#[gpui::test]
fn the_window_says_who_is_signed_in(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let (_, cx) = computer.open(None, cx);
    computer.connect(cx);
    wait_for(cx, "Link code");
    assert!(!shows(cx, "Deniz"));
    sign_in_with_code(cx);
    wait_for(cx, SIGNED_IN);
    assert!(shows(cx, "Deniz account menu"));
    press(cx, "Deniz account menu");
    let place = computer.server.at().short();
    assert!(shows(cx, &format!("Signed in to {place} as Deniz")));
    cx.update(|_, cx| {
        let language = Some(Language::Turkish);
        settings::choose(
            settings::Choices {
                language,
                ..settings::choices(cx)
            },
            cx,
        );
    });
    assert!(shows(
        cx,
        &format!("{place} kurulumunda Deniz olarak giriş yaptın")
    ));
}

#[gpui::test]
fn a_session_that_ended_elsewhere_says_so_in_the_webs_words(cx: &mut TestAppContext) {
    let computer = Computer::new();
    computer.sign_in();
    let address = computer.server.at();
    computer.saved().remember(&address, "").unwrap();
    let (_, cx) = computer.open(None, cx);
    press(cx, &format!("Launch {}", address.short()));
    wait_for(cx, SIGNED_IN);

    computer.server.revoke();
    computer.server.close_sockets();
    wait_for(cx, words::SESSION_REVOKED.to(Language::English));
    wait_for(cx, "Link code");
    // It is still there to read once the page is.
    assert!(shows(cx, words::SESSION_REVOKED.to(Language::English)));
    assert_eq!(computer.sessions(), 0);
}

#[gpui::test]
fn a_session_that_ends_while_the_member_is_at_home_takes_nothing_from_them(
    cx: &mut TestAppContext,
) {
    let (computer, other) = (Computer::new(), Computer::new());
    computer.sign_in();
    let mut saved = computer.saved();
    saved.remember(&computer.server.at(), "One").unwrap();
    saved.remember(&other.server.at(), "Other").unwrap();
    let revoked = words::SESSION_REVOKED.to(Language::English);

    // While typing.
    let (_, cx) = computer.open(None, cx);
    press(cx, "Launch One");
    wait_for(cx, SIGNED_IN);
    press(cx, "Home");
    go_to(cx, "Installation address");
    computer.server.revoke();
    computer.server.close_sockets();
    wait_for(cx, revoked);
    assert_eq!(focused(cx), "Installation address");

    // On the way to another one, it is said afterwards.
    press(cx, "Launch One");
    sign_in_with_code(cx);
    wait_for(cx, SIGNED_IN);
    press(cx, "Home");
    press(cx, "Launch Other");
    wait_for(cx, "Link code");
    computer.server.revoke();
    computer.server.close_sockets();
    for _ in 0..500 {
        if computer.sessions() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(computer.sessions(), 0);
    press(cx, "Choose another installation");
    wait_for(cx, revoked);
    assert!(!shows(cx, "Back to"));
}

#[gpui::test]
fn a_question_goes_with_the_installation_it_was_about(cx: &mut TestAppContext) {
    let computer = Computer::new();
    computer.sign_in();
    computer
        .saved()
        .remember(&computer.server.at(), "One")
        .unwrap();
    let (_, cx) = computer.open(None, cx);
    press(cx, "Launch One");
    wait_for(cx, SIGNED_IN);
    ask_to_sign_out(cx);
    assert!(shows(cx, "Sign out?"));
    computer.server.revoke();
    computer.server.close_sockets();
    wait_for(cx, "Link code");
    assert!(!shows(cx, "Sign out?"));
    assert_eq!(focused(cx), "Link code");
}

#[gpui::test]
fn a_link_to_an_unknown_address_is_asked_about_first(cx: &mut TestAppContext) {
    let computer = Computer::new();
    {
        let (_, cx) = computer.open(Some(computer.link()), cx);
        assert!(shows(cx, "Open this address?"));
        assert_eq!(focused(cx), "Cancel");
        key(cx, "enter");
        assert!(!shows(cx, "Open this address?"));
        assert_eq!(computer.server.heads().len(), 0, "it was asked something");
    }
    {
        let refused = computer.server.clone();
        refused.answer_claims("refused");
        let (_, cx) = computer.open(Some(computer.link()), cx);
        press(cx, "Open");
        wait_for(cx, words::LINK_REFUSED.to(Language::English));
        assert!(computer.saved().list().is_empty(), "nobody signed in");
        refused.answer_claims("approved");
    }
    let (_, cx) = computer.open(Some(computer.link()), cx);
    press(cx, "Open");
    wait_for(cx, LET_IN);
    press(cx, "Sign in");
    wait_for(cx, SIGNED_IN);
    assert_eq!(computer.saved().to_open(), Some(&computer.server.at()));

    // It is known now, and the member is in: they keep the Account they have.
    let route = "POST /api/devices/desktop-authorizations";
    let claims = computer.server.times_asked(route);
    let (_, cx) = computer.open(Some(computer.link()), cx);
    wait_for(cx, SIGNED_IN);
    assert_eq!(computer.server.times_asked(route), claims);
}

/// Asked before a link that the member did not start signs them in.
pub const LET_IN: &str = "Sign in as Deniz?";
pub const LOGOUT: &str = "POST /api/logout";

#[gpui::test]
fn a_link_that_starts_the_program_signs_nobody_in_unasked(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let address = computer.server.at();
    computer.saved().remember(&address, "One").unwrap();
    let (_, cx) = computer.open(Some(computer.link()), cx);
    wait_for(cx, LET_IN);
    assert!(shows(cx, &address.origin()));
    assert_eq!(focused(cx), "Cancel");
    assert_eq!(computer.sessions(), 0);
    assert_eq!(computer.saved().to_open(), None);

    key(cx, "enter");
    assert!(shows(cx, "Link code") && !shows(cx, LET_IN));
    wait_until(|| computer.server.times_asked(LOGOUT) == 1);
    assert_eq!(computer.sessions(), 0);
    assert_eq!(computer.saved().to_open(), None);

    // The member's own sign-in there works as ever, and asks nothing.
    sign_in_with_code(cx);
    wait_for(cx, SIGNED_IN);
    assert_eq!(computer.sessions(), 1);
    assert_eq!(computer.saved().to_open(), Some(&address));
    assert_eq!(computer.server.times_asked(LOGOUT), 1);
}

#[gpui::test]
fn a_link_the_member_agrees_to_signs_them_in_for_good(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let address = computer.server.at();
    computer.saved().remember(&address, "One").unwrap();
    {
        let (_, cx) = computer.open(Some(computer.link()), cx);
        wait_for(cx, LET_IN);
        press(cx, "Sign in");
        wait_for(cx, SIGNED_IN);
        assert!(!shows(cx, "cannot store your sign-in"));
    }
    assert_eq!(computer.sessions(), 1);
    assert_eq!(computer.saved().to_open(), Some(&address));
    assert_eq!(computer.server.times_asked(LOGOUT), 0);
    let (_, cx) = computer.open(None, cx);
    wait_for(cx, SIGNED_IN);
}

#[gpui::test]
fn without_the_server_a_refused_sign_in_still_leaves_nothing_here(cx: &mut TestAppContext) {
    let computer = Computer::new();
    for _ in 0..10 {
        let away = Instead::Say(http(503, "", &json!({})));
        computer.server.instead(LOGOUT, away);
    }
    let (_, cx) = computer.open(Some(computer.link()), cx);
    press(cx, "Open");
    wait_for(cx, LET_IN);
    press(cx, "Cancel");
    assert!(shows(cx, "Link code"));
    wait_until(|| computer.server.times_asked(LOGOUT) > 0);
    assert_eq!(computer.sessions(), 0);
    assert!(computer.saved().list().is_empty());

    let (_, cx) = computer.open(None, cx);
    assert!(shows(cx, "Installation address") && !shows(cx, SIGNED_IN));
}

#[gpui::test]
fn the_number_to_compare_is_shown_and_waiting_can_be_ended(cx: &mut TestAppContext) {
    let computer = Computer::new();
    computer.server.answer_claims("pending");
    let (_, cx) = computer.open(None, cx);
    computer.connect(cx);
    sign_in_with_code(cx);
    wait_for(cx, "42");
    assert_eq!(focused(cx), "Cancel");
    key(cx, "enter");
    assert!(!shows(cx, "42"));
    assert_eq!(focused(cx), "Link code");
}

#[gpui::test]
fn no_code_is_asked_for_where_only_a_browser_can_prove_enough(cx: &mut TestAppContext) {
    let computer = Computer::new();
    computer.server.ask_for_turnstile();
    let (_, cx) = computer.open(None, cx);
    computer.connect(cx);
    wait_for(cx, "Choose another installation");
    for _ in 0..500 {
        if shows(cx, "Sign in to the Voxly desktop app") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let nodes = nodes(cx);
    assert!(nodes.iter().all(|aria| aria["role"] != "TextInput"));
}

#[gpui::test]
fn an_unreachable_address_can_be_left_for_another(cx: &mut TestAppContext) {
    let computer = Computer::new();
    computer.sign_in();
    let address = computer.server.at();
    let mut saved = computer.saved();
    saved.remember(&address, "Home server").unwrap();
    saved.signed_in(&address).unwrap();
    let broken = http(502, "", &json!({}));
    computer
        .server
        .instead("GET /api/health", Instead::Say(broken));
    let (_, cx) = computer.open(None, cx);
    wait_for(cx, "Could not connect to Home server");
    assert_eq!(focused(cx), "Retry");
    assert_eq!(computer.sessions(), 1, "a failure signed the member out");
    press(cx, "Choose another installation");
    press(cx, "Launch Home server");
    wait_for(cx, SIGNED_IN);
}

#[gpui::test]
fn home_is_there_while_an_installation_is_open(cx: &mut TestAppContext) {
    let computer = Computer::new();
    computer.sign_in();
    let address = computer.server.at();
    computer.saved().remember(&address, "Home server").unwrap();
    let (_, cx) = computer.open(None, cx);
    press(cx, "Launch Home server");
    wait_for(cx, SIGNED_IN);
    let asked = computer.server.times_asked("GET /api/health");

    press(cx, "Home");
    assert_eq!(focused(cx), "Back to Home server");
    press(cx, "More for Home server");
    choose(cx, "Rename");
    key(cx, SELECT_ALL);
    cx.simulate_input("Friends");
    key(cx, "enter");
    assert_eq!(computer.saved().get(&address).unwrap().title(), "Friends");
    press(cx, "More for Friends");
    choose(cx, "Make default");
    assert!(computer.saved().is_default(&address));

    press(cx, "Launch Friends");
    assert!(shows(cx, SIGNED_IN));
    assert_eq!(
        computer.server.times_asked("GET /api/health"),
        asked,
        "it was opened a second time"
    );
}

#[gpui::test]
fn leaving_a_call_for_another_installation_is_asked_about_first(cx: &mut TestAppContext) {
    let (one, other) = (Computer::new(), Computer::new());
    one.sign_in();
    let mut saved = one.saved();
    saved.remember(&one.server.at(), "One").unwrap();
    saved.remember(&other.server.at(), "Other").unwrap();
    let (voxly, cx) = one.open(None, cx);
    press(cx, "Launch One");
    wait_for(cx, SIGNED_IN);
    voxly.update(cx, |voxly, _| voxly.pretend_to_be_in_a_call());

    press(cx, "Home");
    press(cx, "Launch Other");
    assert!(shows(cx, "End the current call?"));
    assert_eq!(focused(cx), "Cancel");
    key(cx, "enter");
    assert_eq!(other.server.heads().len(), 0);

    press(cx, "Launch Other");
    press(cx, "End the call");
    wait_for(cx, "Link code");
    // Nobody got in there yet, so the first is still open.
    press(cx, "Choose another installation");
    press(cx, "Back to One");
    assert!(shows(cx, SIGNED_IN));
    assert!(one.server.sockets() > 0);
}

#[gpui::test]
fn a_computer_that_cannot_protect_a_session_says_that_it_was_not_saved(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let (_, cx) = {
        cx.executor().allow_parking();
        cx.update(|cx| {
            settings::start(None, Some("en"), cx);
            listen_to_keys(cx);
        });
        let start = Start {
            address: Some(computer.server.address.clone()),
            // As for a script: it can keep nothing.
            ..Start::new(true)
        };
        let runtime = computer.runtime.handle().clone();
        let (voxly, cx) = cx.add_window_view(|window, cx| {
            Voxly::new(start, Devices::Synthetic, false, runtime, window, cx)
        });
        cx.update(|window, _| window.activate_window());
        cx.simulate_accessibility_activation();
        (voxly, cx)
    };
    sign_in_with_code(cx);
    wait_for(cx, "cannot store your sign-in safely");
    assert_eq!(computer.sessions(), 0);
}

#[gpui::test]
fn a_long_name_pushes_nothing_out_of_its_row(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let name = "Long".repeat(20);
    let mut saved = computer.saved();
    saved.remember(&computer.server.at(), &name).unwrap();
    let (_, cx) = computer.open(None, cx);
    go_to(cx, &format!("More for {name}"));
    let more = cx.debug_bounds("focus").unwrap();
    go_to(cx, "Connect");
    let connect = cx.debug_bounds("focus").unwrap();
    assert!(more.right() < connect.right(), "{more:?} {connect:?}");
}

#[gpui::test]
fn what_is_pressed_with_the_mouse_works_too(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let (_, cx) = computer.open(None, cx);
    cx.simulate_input(&computer.server.address);
    go_to(cx, "Connect");
    let connect = cx.debug_bounds("focus").unwrap().center();
    cx.simulate_click(connect, Modifiers::default());
    wait_for(cx, "Link code");
}

/// The next one is told at Home, after what the member was doing.
#[gpui::test]
fn a_version_that_stopped_fitting_is_said_to_a_member_at_home(cx: &mut TestAppContext) {
    let (computer, other) = (Computer::new(), Computer::new());
    computer.sign_in();
    let mut saved = computer.saved();
    saved.remember(&computer.server.at(), "One").unwrap();
    saved.remember(&other.server.at(), "Other").unwrap();
    let help = "too old for this Voxly installation";

    for elsewhere in [false, true] {
        let (_, cx) = computer.open(None, cx);
        press(cx, "Launch One");
        wait_for(cx, SIGNED_IN);
        press(cx, "Home");
        assert_eq!(focused(cx), "Back to One");
        if elsewhere {
            press(cx, "Launch Other");
            wait_for(cx, "Link code");
        }
        let asked = computer.server.times_asked("GET /api/config");
        computer.server.state_version(2);
        computer.server.close_sockets();
        if elsewhere {
            while computer.server.times_asked("GET /api/config") == asked {
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(100));
            assert!(!shows(cx, help));
            press(cx, "Choose another installation");
        }
        wait_for(cx, help);
        assert!(!shows(cx, "Back to One"));
        assert_ne!(focused(cx), "");
        computer.server.state_version(1);
    }
}
