//! An update as the member meets it, from a service of its own.

use voxly_client::updates::{
    Asked, Phase, Updater, file_name,
    pretend::{Answer, Service, Signer},
};

use voxly_platform::setup::Running;

use super::*;
use crate::{desk::Arrival, entry::tests::Windows};

const SETUP: &[u8] = b"MZ the next version";

struct Updating {
    computer: Computer,
    service: Service,
    signer: Signer,
}

impl Updating {
    fn new() -> Self {
        let mut computer = computer();
        let (service, signer) = (computer.runtime.block_on(Service::start()), Signer::new());
        let folder = computer.folder.file("updates");
        let current = "0.1.0".parse().unwrap();
        computer.updater = Some(Updater::new(service.channel(&signer), current, folder));
        service.publish(&signer, "0.2.0", SETUP);
        Self {
            computer,
            service,
            signer,
        }
    }

    fn updater(&self) -> &Updater {
        self.computer.updater.as_ref().unwrap()
    }

    /// As it does at the start and every hour.
    fn looks(&self) {
        let looking = self.updater().look(Asked::Itself);
        self.computer.runtime.block_on(looking);
    }

    fn windows(&self, does: Windows) {
        self.computer.around.windows.set(does);
    }
}

#[gpui::test]
fn without_a_channel_nobody_is_asked(cx: &mut TestAppContext) {
    let mut updating = Updating::new();
    updating.computer.updater = None;
    let (_, cx) = open(&updating.computer, cx);
    updating.computer.arrives(Arrival::Update, cx);
    assert!(shows(cx, "Voxly Preview cannot update itself yet."));
    assert!(!shows(cx, "Desktop updates"));
    assert_eq!(updating.service.heard(), [""; 0]);
}

#[gpui::test]
fn an_update_is_installed_only_when_the_member_says_so(cx: &mut TestAppContext) {
    let updating = Updating::new();
    let computer = &updating.computer;
    let (_, cx) = open(computer, cx);
    assert!(!shows(cx, "Update"));
    updating.looks();
    wait_for(cx, "Update ready");
    let label = || computer.around.labels.borrow().clone().unwrap().update;
    assert_eq!(label(), "Install and restart");

    press(cx, "Update ready");
    assert!(shows(cx, "Install version 0.2.0?"));
    assert!(!shows(cx, "This ends your call"));
    assert_eq!(focused(cx), "Cancel");
    key(cx, "enter");
    assert!(computer.around.installs.borrow().is_empty());

    // Windows asks too, and a no there changes nothing either.
    updating.windows(Windows::IsRefused);
    computer.arrives(Arrival::Update, cx);
    press(cx, "Install and restart");
    until(cx, |_| computer.around.installs.borrow().len() == 1);
    wait_for(cx, "Update ready");
    assert!(shows(cx, "GENERAL"));

    updating.windows(Windows::Installs);
    press(cx, "Update ready");
    press(cx, "Install and restart");
    let around = &computer.around;
    until(cx, |_| around.quit.get() == 1);
    assert_eq!((around.quit.get(), around.again.get()), (1, Some(true)));
}

/// The new version finds what the old one left.
#[gpui::test]
fn sign_in_and_addresses_survive_an_update(cx: &mut TestAppContext) {
    let updating = Updating::new();
    let computer = &updating.computer;
    {
        let (_, cx) = open(computer, cx);
        updating.looks();
        wait_for(cx, "Update ready");
        press(cx, "Update ready");
        press(cx, "Install and restart");
        until(cx, |_| computer.around.quit.get() == 1);
        assert_eq!(computer.around.again.get(), Some(true));
    }
    let claims = computer.server.times_asked("POST /api/devices/links/claim");
    let (_, cx) = open(computer, cx);
    assert!(shows(cx, SIGNED_IN));
    let again = computer.server.times_asked("POST /api/devices/links/claim");
    assert_eq!(claims, again, "it signed in again");
    assert_eq!(computer.saved().list().len(), 1);
}

#[gpui::test]
fn a_call_is_named_in_the_question_and_goes_on_until_the_installer_runs(cx: &mut TestAppContext) {
    let updating = Updating::new();
    let computer = &updating.computer;
    let (_, cx) = open(computer, cx);
    join(computer, &[], cx);
    updating.looks();
    wait_for(cx, "Update ready");
    press(cx, "Update ready");
    assert!(shows(cx, "You are in a voice channel"));
    assert!(shows(cx, "This ends your call, camera and screen sharing"));
    updating.windows(Windows::StartsNothing);
    press(cx, "Install and restart");
    wait_for(cx, "The update could not be installed");
    press(cx, "Back to One");
    assert!(shows(cx, "Leave"), "the call ended for nothing");
    assert_eq!(computer.server.times_heard("voice:leave"), 0);

    updating.windows(Windows::Breaks);
    press(cx, "Update ready");
    press(cx, "Install and restart");
    let around = &computer.around;
    until(cx, |_| around.quit.get() == 1);
    assert_eq!((around.quit.get(), around.again.get()), (1, Some(false)));
    assert_eq!(computer.server.times_heard("voice:leave"), 1);
}

#[gpui::test]
fn a_test_of_the_microphone_is_no_call_to_end(cx: &mut TestAppContext) {
    let updating = Updating::new();
    let (_, cx) = open(&updating.computer, cx);
    updating.looks();
    wait_for(cx, "Update ready");
    super::sound::open_sound(cx);
    press(cx, "Listen to microphone");
    wait_for(cx, "Stop listening");
    updating.computer.arrives(Arrival::Update, cx);
    assert!(shows(cx, "You are listening to your own microphone."));
    assert!(!shows(cx, "This ends your call"), "there is none");
}

/// A later copy that is told "taken" ends, so nothing may be taken once nobody acts on it.
#[gpui::test]
fn a_link_during_the_installation_is_not_lost(cx: &mut TestAppContext) {
    let updating = Updating::new();
    let computer = &updating.computer;
    let (_, cx) = open(computer, cx);
    updating.looks();
    wait_for(cx, "Update ready");
    let tell = computer.telling();
    let running = Running::new(move || tell.send(Arrival::Link("voxly://open".into())).is_ok());
    let around = &computer.around;
    around.running.replace(Some(running));
    press(cx, "Update ready");
    press(cx, "Install and restart");
    until(cx, |_| around.quit.get() == 1);
    assert_eq!(around.link.borrow().as_deref(), Some("voxly://open"));
    assert!(computer.telling().send(Arrival::Show).is_err());
}

/// The icon beside the clock can ask again while the overlay of a lost connection lies over it.
#[gpui::test]
fn the_question_comes_back_from_under_a_lost_connection(cx: &mut TestAppContext) {
    let updating = Updating::new();
    let computer = &updating.computer;
    let (_, cx) = open(computer, cx);
    updating.looks();
    wait_for(cx, "Update ready");
    press(cx, "Update ready");
    let refusal = http(503, "", &json!({}));
    for _ in 0..3 {
        let refusal = Instead::Say(refusal.clone());
        let socket = "GET /socket.io/?EIO=4&transport=websocket";
        computer.server.instead(socket, refusal);
    }
    computer.server.close_sockets();
    wait_for(cx, "Restoring your connection…");
    computer.arrives(Arrival::Update, cx);
    assert!(shows(cx, "Install version 0.2.0?"));
    assert_eq!(focused(cx), "Cancel", "it lies under the overlay");
}

#[gpui::test]
fn after_an_update_that_failed_home_says_so(cx: &mut TestAppContext) {
    let updating = Updating::new();
    updating.computer.around.again.set(Some(false));
    let (_, cx) = open(&updating.computer, cx);
    press(cx, "Home");
    assert!(shows(cx, "The update could not be installed"));
    updating.looks();
    press(cx, "Install and restart");
    assert!(shows(cx, "Install version 0.2.0?"));
}

#[gpui::test]
fn home_shows_a_download_and_the_member_can_stop_it(cx: &mut TestAppContext) {
    let updating = Updating::new();
    let half = Answer::Stall(vec![b'M'; 100]);
    let name = file_name("0.2.0".parse().unwrap());
    updating.service.put(&name, half);
    let (_, cx) = open(&updating.computer, cx);
    updating.computer.arrives(Arrival::Update, cx);
    wait_for(cx, "Downloading 0.2.0…");
    until(cx, |_| {
        let halfway = Phase::Downloading { percent: Some(50) };
        updating.updater().state().phase == halfway
    });
    assert_eq!(named(cx, "Update progress")["numeric_value"], 50.);
    press(cx, "Back to One");
    press(cx, "Downloading update");
    press(cx, "Cancel download");
    wait_for(cx, "Version 0.2.0 is available.");
    press(cx, "Back to One");
    assert!(!shows(cx, "Update available"), "it was put off");

    updating.service.publish(&updating.signer, "0.2.0", SETUP);
    press(cx, "Home");
    press(cx, "Download update");
    wait_for(cx, "Version 0.2.0 is verified and ready to install.");
    press(cx, "Discard update");
    wait_for(cx, "Version 0.2.0 is available.");
}

#[gpui::test]
fn trouble_is_said_where_the_member_asked(cx: &mut TestAppContext) {
    let updating = Updating::new();
    updating.service.put("latest.json", Answer::Refuse);
    let (_, cx) = open(&updating.computer, cx);
    updating.looks();
    assert!(!shows(cx, "Update unavailable"), "nobody asked");
    updating.computer.arrives(Arrival::Update, cx);
    wait_for(cx, "The update service cannot be reached.");
    press(cx, "Back to One");
    assert!(shows(cx, "Update unavailable"));

    let stranger = Signer::new();
    updating.service.publish(&stranger, "0.2.0", SETUP);
    press(cx, "Update unavailable · will retry");
    wait_for(cx, "The update could not be verified");
    press(cx, "Back to One");
    press(cx, "Deniz account menu");
    let lines = nodes(cx).into_iter();
    let lines = lines.filter(|aria| aria["label"] == "Update could not be verified");
    assert_eq!(lines.count(), 1, "the account card has it too");
}
