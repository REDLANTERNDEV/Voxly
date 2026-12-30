//! What a member meets around the window: the icon beside the clock, closing, quitting, and
//! links from a browser.

use std::sync::{Arc, atomic::Ordering};

use gpui::WindowVisibility;
use voxly_client::ClientEvent;
use voxly_contract::signal::MediaKind;
use voxly_media::{
    libwebrtc::{
        peer_connection_factory::{PeerConnectionFactory, native::PeerConnectionFactoryExt},
        prelude::*,
        video_source::{VideoResolution, native::NativeVideoSource},
    },
    video::Watching,
};
use voxly_platform::links::{Links, pretend};

use super::*;
use crate::{
    desk::Arrival,
    entry::tests::{LET_IN, LOGOUT, wait_until},
    settings::Choices,
};

fn question(cx: &mut VisualTestContext) -> bool {
    shows(cx, "Quit Voxly Preview?")
}

fn times_quit(computer: &Computer) -> usize {
    computer.around.quit.get()
}

fn with_an_icon() -> Computer {
    let computer = computer();
    computer.around.icon.set(true);
    computer
}

fn quit_on_close(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let choices = settings::choices(cx);
        let quit_on_close = true;
        settings::choose(
            Choices {
                quit_on_close,
                ..choices
            },
            cx,
        );
    });
}

#[gpui::test]
fn closing_hides_the_window_and_ends_nothing(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    assert!(!cx.simulate_close());
    assert!(computer.around.hidden.get());
    assert!(!question(cx));
    assert!(shows(cx, "Leave"), "the call goes on");

    computer.arrives(Arrival::Show, cx);
    assert!(!computer.around.hidden.get());
    assert_eq!(times_quit(&computer), 0);
}

#[gpui::test]
fn closing_quits_when_the_member_chose_that(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    press(cx, "Home");
    assert!(shows(cx, "General"));
    press(cx, "Quit Voxly when closing the window");
    assert!(cx.simulate_close());
    assert!(!computer.around.hidden.get());
}

#[gpui::test]
fn without_an_icon_to_come_back_by_closing_quits(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    press(cx, "Home");
    assert!(!shows(cx, "Quit Voxly when closing the window"));
    assert!(cx.simulate_close());
    assert!(!computer.around.hidden.get());
}

#[gpui::test]
fn quitting_in_a_call_asks_once_and_cancel_leaves_the_call_alone(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    assert!(!cx.simulate_close());

    // From the icon, where a question in a hidden window would not be seen.
    computer.arrives(Arrival::Quit, cx);
    assert!(!computer.around.hidden.get());
    assert!(question(cx) && shows(cx, "You are in a voice channel"));
    assert_eq!(focused(cx), "Cancel");
    computer.arrives(Arrival::Quit, cx);
    quit_on_close(cx);
    assert!(!cx.simulate_close());
    key(cx, "enter");
    assert!(!question(cx), "it was asked more than once");
    assert_eq!(times_quit(&computer), 0);
    assert!(shows(cx, "Leave"));
    assert_eq!(computer.server.times_heard("voice:leave"), 0);

    assert!(!cx.simulate_close());
    press(cx, "Quit");
    assert_eq!(times_quit(&computer), 1);
}

#[gpui::test]
fn a_call_that_has_not_begun_and_a_share_are_asked_about_too(cx: &mut TestAppContext) {
    let computer = computer();
    let (voxly, cx) = open(&computer, cx);
    voxly.update(cx, |voxly, _| {
        voxly.workspace.enter("lobby").unwrap();
    });
    assert!(!cx.simulate_close());
    assert!(shows(cx, "You are joining a voice channel."));
    key(cx, "enter");
    voxly.update(cx, |voxly, _| {
        voxly.workspace.hear(&ClientEvent::NotJoined);
        voxly.pretend_to_be_in_a_call();
        voxly.sharing = Some("Notes".into());
    });
    assert!(!cx.simulate_close());
    assert!(shows(cx, "You are sharing your screen."));
}

#[gpui::test]
fn quitting_with_nothing_to_lose_asks_nothing(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    assert!(!cx.simulate_close());
    computer.arrives(Arrival::Quit, cx);
    assert_eq!(times_quit(&computer), 1);
    assert_eq!(computer.around.shown.get(), 0, "it came back only to go");
}

#[gpui::test]
fn unsaved_nicknames_survive_hiding_and_are_asked_about_on_quitting(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Nickname on Friends");
    go_to(cx, "Nickname on Friends");
    cx.simulate_input("han");
    assert!(!cx.simulate_close());
    assert!(computer.around.hidden.get());
    assert!(!shows(cx, "Save or reset your changes before closing."));

    computer.arrives(Arrival::Quit, cx);
    assert!(!computer.around.hidden.get());
    wait_for(cx, "Save or reset your changes before closing.");
    assert_eq!(times_quit(&computer), 0);

    // Where they cannot be seen, the member can let go of them.
    computer.arrives(Arrival::Home, cx);
    computer.arrives(Arrival::Quit, cx);
    press(cx, "Discard changes");
    assert_eq!(times_quit(&computer), 1);
}

#[gpui::test]
fn a_call_and_unsaved_nicknames_are_one_question(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Nickname on Friends");
    go_to(cx, "Nickname on Friends");
    cx.simulate_input("han");
    computer.arrives(Arrival::Home, cx);
    computer.arrives(Arrival::Quit, cx);
    assert!(question(cx));
    assert!(shows(cx, "You are in a voice channel"));
    assert!(shows(cx, "The nicknames you wrote are not saved."));
    press(cx, "Cancel");
    press(cx, "Back to One");
    assert!(shows(cx, "Profile preview, han, Online"), "they are gone");

    computer.arrives(Arrival::Home, cx);
    computer.arrives(Arrival::Quit, cx);
    press(cx, "Quit");
    assert_eq!(times_quit(&computer), 1);
    assert!(!shows(cx, "Careful, you have unsaved changes!"));
}

#[gpui::test]
fn a_question_about_another_installation_is_not_one_about_quitting(cx: &mut TestAppContext) {
    let (computer, other) = (with_an_icon(), Computer::new());
    let (_, cx) = open(&computer, cx);
    press(cx, "Deniz account menu");
    press(cx, "Edit profile");
    wait_for(cx, "Nickname on Friends");
    go_to(cx, "Nickname on Friends");
    cx.simulate_input("han");
    computer.arrives(Arrival::Home, cx);
    go_to(cx, "Installation address");
    cx.simulate_input(&other.server.address);
    press(cx, "Connect");
    assert!(shows(cx, "Careful, you have unsaved changes!"));
    computer.arrives(Arrival::Quit, cx);
    press(cx, "Discard changes");
    assert_eq!(times_quit(&computer), 1);
    assert_eq!(other.server.heads().len(), 0, "it went there instead");
}

#[gpui::test]
fn a_lost_connection_neither_hides_the_question_nor_takes_it_away(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    join(&computer, &[], cx);
    computer.arrives(Arrival::Quit, cx);
    assert!(question(cx));
    let refusal = http(503, "", &json!({}));
    let socket = "GET /socket.io/?EIO=4&transport=websocket";
    // As in the test of the overlay itself.
    for _ in 0..3 {
        let refusal = Instead::Say(refusal.clone());
        computer.server.instead(socket, refusal);
    }
    computer.server.close_sockets();
    wait_for(cx, "Restoring your connection…");
    computer.arrives(Arrival::Quit, cx);
    assert!(question(cx));
    assert_eq!(focused(cx), "Cancel", "it lies under the overlay");

    // Connected again, it is still there to be answered.
    for _ in 0..1500 {
        if !shows(cx, "Restoring your connection…") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!shows(cx, "Restoring your connection…"));
    assert!(question(cx), "nobody answered it");
    press(cx, "Cancel");
    assert!(!question(cx));
    assert_eq!(times_quit(&computer), 0);
}

#[gpui::test]
fn the_icon_leads_home_and_says_so_in_the_members_language(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    computer.arrives(Arrival::Home, cx);
    assert!(shows(cx, "Installation address"));
    press(cx, "Back to One");
    computer.arrives(Arrival::Update, cx);
    assert!(shows(cx, "Voxly Preview cannot update itself yet."));

    cx.update(|_, cx| settings::choose_by_code("tr", cx));
    cx.run_until_parked();
    let labels = computer.around.labels.borrow().clone().unwrap();
    assert_eq!(labels.home, "Ana sayfa");
    assert_eq!(labels.quit, "Çık…");
}

#[gpui::test]
fn a_monitor_that_goes_takes_no_window_with_it(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    let before = computer.around.moved.get();
    let gone = cx.update(|_, cx| cx.displays()[0].id());
    cx.simulate_display_removed(gone);
    cx.run_until_parked();
    assert!(computer.around.moved.get() > before);
}

#[gpui::test]
fn what_comes_while_the_window_is_hidden_is_there_afterwards(cx: &mut TestAppContext) {
    let computer = computer();
    let (_, cx) = open(&computer, cx);
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    cx.run_until_parked();
    computer.server.set_channels(
        "a",
        "Friends",
        channels(&[room("a", "attic", "text", 0)], &[]),
    );
    let changed = json!({ "serverId": "a" });
    computer.server.send("server:roomsChanged", changed);
    wait_for(cx, "ATTIC");
    cx.simulate_visibility_change(WindowVisibility::Visible);
    assert!(shows(cx, "ATTIC"));
}

#[gpui::test]
fn the_window_keeps_its_place_once_it_has_come_to_rest(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    let file = computer.folder.file("window.json");
    let width = |of: &std::path::Path| {
        let text = std::fs::read(of).unwrap();
        serde_json::from_slice::<Value>(&text).unwrap()["width"].clone()
    };
    cx.simulate_resize(gpui::size(px(1000.), px(700.)));
    cx.run_until_parked();
    assert!(!file.exists(), "it was written while the window changed");
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    assert_eq!(width(&file), 1000.);

    // At once when it goes, and never from a window that cannot be seen.
    cx.simulate_resize(gpui::size(px(1100.), px(700.)));
    assert!(!cx.simulate_close());
    assert_eq!(width(&file), 1100.);
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    cx.simulate_resize(gpui::size(px(1200.), px(700.)));
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    computer.arrives(Arrival::Quit, cx);
    assert_eq!(width(&file), 1100.);

    let (_, bounds) = cx.update(|_, cx| crate::placement::to_open(Some(&file), cx));
    let bounds = bounds.get_bounds();
    assert_eq!(bounds.size, gpui::size(px(1100.), px(700.)));
}

#[gpui::test]
fn no_picture_is_made_ready_for_a_window_nobody_sees(cx: &mut TestAppContext) {
    let computer = computer();
    let (voxly, cx) = open(&computer, cx);
    let size = VideoResolution {
        width: 64,
        height: 64,
    };
    let _entered = computer.runtime.enter();
    let source = NativeVideoSource::new(size, false);
    let track = PeerConnectionFactory::default().create_video_track("test", source.clone());
    let (ada, kind) = (String::from("ada"), MediaKind::Camera);
    let video = Arc::new(Watching::start(track, || {}));
    let frame = VideoFrame::new(VideoRotation::VideoRotation0, I420Buffer::new(64, 64));
    let received = video.received.clone();
    let send = move || {
        for _ in 0..5 {
            source.capture_frame(&frame);
            std::thread::sleep(Duration::from_millis(20));
        }
        received.load(Ordering::Relaxed)
    };
    // It begins while the window is hidden.
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    voxly.update_in(cx, |voxly, window, cx| {
        let user = ada.clone();
        voxly.event(ClientEvent::Video { user, kind, video }, window, cx);
    });
    assert_eq!(send(), 0);
    let picture = |cx: &mut VisualTestContext| {
        let viewed = (ada.clone(), kind);
        voxly.update_in(cx, |voxly, window, cx| {
            let (user, kind) = viewed.clone();
            voxly.event(ClientEvent::Picture { user, kind }, window, cx);
            voxly.screens[&viewed].picture.as_ref().map(|it| it.id)
        })
    };
    assert_eq!(picture(cx), None);

    cx.simulate_visibility_change(WindowVisibility::Visible);
    let seen = send();
    assert!(seen > 0);
    let first = picture(cx);
    assert!(first.is_some());

    // One that was ready just before is kept, and nothing is made of it.
    send();
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    assert_eq!(picture(cx), first);
    let before = send();
    assert_eq!(send(), before);
    cx.simulate_visibility_change(WindowVisibility::Visible);
    assert_ne!(picture(cx), first);
}

/// Its own address, without a sign-in in it.
fn plain(computer: &Computer) -> String {
    computer.link().split('&').next().unwrap().to_owned()
}

#[gpui::test]
fn a_link_to_the_open_installation_shows_it(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    assert!(!cx.simulate_close());
    computer.arrives(Arrival::Link(plain(&computer)), cx);
    assert!(!computer.around.hidden.get());
    assert!(shows(cx, "GENERAL"));

    computer.arrives(Arrival::Home, cx);
    computer.arrives(Arrival::Link(computer.link()), cx);
    assert!(shows(cx, "GENERAL"));
}

#[gpui::test]
fn a_link_the_running_program_cannot_read_does_nothing(cx: &mut TestAppContext) {
    let computer = with_an_icon();
    let (_, cx) = open(&computer, cx);
    assert!(!cx.simulate_close());
    for link in [
        "voxly://open?origin=http%3A%2F%2Fchat.example",
        "voxly://open?origin=file%3A%2F%2F%2Ftmp",
        "voxly://quit?origin=https%3A%2F%2Fchat.example",
        "voxly://open?origin=https%3A%2F%2Fchat.example&token=secret",
        "voxly:",
    ] {
        computer.arrives(Arrival::Link(link.into()), cx);
        assert!(computer.around.hidden.get(), "{link}");
    }
    assert!(!shows(cx, "Open this address?"));
    assert_eq!(computer.saved().list().len(), 1);
}

#[gpui::test]
fn a_link_to_another_address_asks_before_it_opens_or_saves_it(cx: &mut TestAppContext) {
    let (computer, other) = (with_an_icon(), Computer::new());
    let (_, cx) = open(&computer, cx);
    computer.arrives(Arrival::Link(other.link()), cx);
    assert!(shows(cx, "Open this address?"));
    // A second one does not slip in under the member's finger.
    let third = "voxly://open?origin=https%3A%2F%2Fchat.example";
    computer.arrives(Arrival::Link(third.into()), cx);
    let everything = everything(cx);
    assert!(everything.contains(&other.server.at().origin()));
    assert!(!everything.contains("https://chat.example"));
    assert_eq!(focused(cx), "Cancel");
    key(cx, "enter");
    assert!(!shows(cx, "Open this address?"));
    assert_eq!(other.server.heads().len(), 0, "it was asked something");
    assert_eq!(computer.saved().list().len(), 1);
    press(cx, "Back to One");
    assert!(shows(cx, "GENERAL"));
}

#[gpui::test]
fn a_link_to_an_open_installation_that_is_not_saved_asks_nothing(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let cx = at_the_way_in(&computer, cx);
    sign_in_with_code(cx);
    wait_for(cx, SIGNED_IN);
    computer.arrives(Arrival::Home, cx);
    computer.arrives(Arrival::Link(plain(&computer)), cx);
    assert!(!shows(cx, "Open this address?"));
    assert!(shows(cx, SIGNED_IN));
    assert!(computer.saved().list().is_empty());
}

/// Any page can open one while the member is there.
#[gpui::test]
fn a_link_saves_no_address_the_member_did_not_want_saved(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let cx = at_the_way_in(&computer, cx);
    computer.server.answer_claims("approved");
    computer.arrives(Arrival::Link(computer.link()), cx);
    wait_for(cx, LET_IN);
    press(cx, "Sign in");
    wait_for(cx, SIGNED_IN);
    assert!(computer.saved().list().is_empty());
}

/// A program that runs, with a saved address where nobody is signed in.
fn waiting<'a>(computer: &Computer, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    let address = computer.server.at();
    computer.saved().remember(&address, "One").unwrap();
    let (_, cx) = computer.open(None, cx);
    computer.around.icon.set(true);
    assert!(!cx.simulate_close());
    computer.arrives(Arrival::Link(computer.link()), cx);
    wait_for(cx, LET_IN);
    assert!(!computer.around.hidden.get());
    assert_eq!(focused(cx), "Cancel");
    assert_eq!(computer.sessions(), 0);
    cx
}

fn nothing_is_left(computer: &Computer) {
    assert_eq!(computer.sessions(), 0);
    assert_eq!(computer.saved().to_open(), None);
}

#[gpui::test]
fn a_link_to_the_running_program_signs_nobody_in_unasked(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let cx = waiting(&computer, cx);
    // Another one changes nothing about the question.
    computer.arrives(Arrival::Link(computer.link()), cx);
    assert!(shows(cx, LET_IN));
    press(cx, "Cancel");
    wait_until(|| computer.server.times_asked(LOGOUT) == 1);
    nothing_is_left(&computer);

    // Going elsewhere is no answer, and no yes.
    computer.arrives(Arrival::Link(computer.link()), cx);
    wait_for(cx, LET_IN);
    computer.arrives(Arrival::Home, cx);
    wait_until(|| computer.server.times_asked(LOGOUT) == 2);
    nothing_is_left(&computer);

    computer.arrives(Arrival::Link(computer.link()), cx);
    wait_for(cx, LET_IN);
    press(cx, "Sign in");
    wait_for(cx, SIGNED_IN);
    assert_eq!(computer.sessions(), 1);
}

#[gpui::test]
fn quitting_before_the_answer_ends_what_a_link_signed_in(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let cx = waiting(&computer, cx);
    quit_on_close(cx);
    assert!(cx.simulate_close());
    // The program is gone after this, so it has been said already.
    assert_eq!(computer.server.times_asked(LOGOUT), 1);
    nothing_is_left(&computer);
}

#[gpui::test]
fn quitting_waits_for_a_silent_server_only_briefly(cx: &mut TestAppContext) {
    let computer = Computer::new();
    let cx = waiting(&computer, cx);
    quit_on_close(cx);
    let (_never, wait) = tokio::sync::oneshot::channel();
    computer.server.instead(LOGOUT, Instead::Wait(wait));
    let start = std::time::Instant::now();
    assert!(cx.simulate_close());
    assert!(start.elapsed() < Duration::from_secs(4));
    nothing_is_left(&computer);
}

/// Two saved addresses, and the member is in at the first.
fn two<'a>(
    other: &Computer,
    cx: &'a mut TestAppContext,
) -> (Computer, Entity<Voxly>, &'a mut VisualTestContext) {
    let computer = with_an_icon();
    let mut saved = computer.saved();
    saved.remember(&other.server.at(), "Other").unwrap();
    let (voxly, cx) = open(&computer, cx);
    (computer, voxly, cx)
}

#[gpui::test]
fn a_link_never_leaves_an_open_installation_unasked(cx: &mut TestAppContext) {
    let other = Computer::new();
    let (computer, _, cx) = two(&other, cx);
    for link in [plain(&other), other.link()] {
        computer.arrives(Arrival::Link(link), cx);
        assert!(shows(cx, "Open this address?"));
        assert!(everything(cx).contains(&other.server.at().origin()));
        assert_eq!(focused(cx), "Cancel");
        key(cx, "enter");
        assert_eq!(other.server.heads().len(), 0, "it was asked something");
        press(cx, "Back to One");
        assert!(shows(cx, "GENERAL"));
    }
    computer.arrives(Arrival::Link(plain(&other)), cx);
    press(cx, "Open");
    wait_for(cx, "Link code");
    // Still open, until somebody has got in there.
    press(cx, "Choose another installation");
    press(cx, "Back to One");
    assert!(shows(cx, "GENERAL"));
}

#[gpui::test]
fn a_call_that_began_meanwhile_is_not_ended_by_a_late_sign_in(cx: &mut TestAppContext) {
    let other = Computer::new();
    let (computer, voxly, cx) = two(&other, cx);
    other.server.answer_claims("pending");
    computer.arrives(Arrival::Home, cx);
    press(cx, "Launch Other");
    sign_in_with_code(cx);
    wait_for(cx, "42");
    // The member had pressed a channel just before, and the server took its time.
    voxly.update(cx, |voxly, _| voxly.pretend_to_be_in_a_call());

    other.server.answer_claims("approved");
    wait_for(cx, "End the current call?");
    assert_eq!(focused(cx), "Cancel");
    key(cx, "enter");
    press(cx, "Back to One");
    assert!(shows(cx, "Leave"));
    assert!(computer.server.sockets() > 0);

    // They are signed in there all the same, and can go when they want.
    computer.arrives(Arrival::Home, cx);
    press(cx, "Launch Other");
    press(cx, "End the call");
    wait_for(cx, SIGNED_IN);
    assert!(!shows(cx, "End the current call?"));
    cx.run_until_parked();
    wait_until(|| other.server.sockets() > 0 && computer.server.sockets() == 0);
    let claims = "POST /api/devices/links/claim";
    assert_eq!(other.server.times_asked(claims), 1);
}

#[gpui::test]
fn turning_back_ends_what_was_under_way_elsewhere(cx: &mut TestAppContext) {
    let other = Computer::new();
    let (computer, _, cx) = two(&other, cx);
    let keep = computer.folder.keep();
    computer.runtime.block_on(other.server.sign_in(keep));
    let (go, wait) = tokio::sync::oneshot::channel();
    let asked = other.server.times_asked("GET /api/health");
    other.server.instead("GET /api/health", Instead::Wait(wait));
    computer.arrives(Arrival::Home, cx);
    press(cx, "Launch Other");
    wait_until(|| other.server.times_asked("GET /api/health") > asked);
    computer.arrives(Arrival::Link(plain(&computer)), cx);
    assert!(shows(cx, "GENERAL"));
    let _ = go.send(());
    for _ in 0..50 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(shows(cx, "GENERAL"));
    assert_eq!(other.server.sockets(), 0);
}

#[gpui::test]
fn a_call_the_member_agreed_to_end_is_not_asked_about_twice(cx: &mut TestAppContext) {
    let other = Computer::new();
    let (computer, _, cx) = two(&other, cx);
    join(&computer, &[], cx);
    computer.arrives(Arrival::Home, cx);
    press(cx, "Launch Other");
    press(cx, "End the call");
    sign_in_with_code(cx);
    wait_for(cx, SIGNED_IN);
    wait_until(|| computer.server.sockets() == 0);
    assert!(!shows(cx, "End the current call?"));
}

#[gpui::test]
fn turning_back_refuses_a_link_that_still_waits(cx: &mut TestAppContext) {
    let other = Computer::new();
    let (computer, voxly, cx) = two(&other, cx);
    computer.arrives(Arrival::Link(other.link()), cx);
    press(cx, "Open");
    wait_for(cx, LET_IN);
    voxly.update_in(cx, |voxly, window, cx| voxly.go_back(window, cx));
    wait_until(|| other.server.times_asked(LOGOUT) == 1);
    assert!(shows(cx, "GENERAL"));
}

/// The member at the way in of an address that is not saved.
fn at_the_way_in<'a>(computer: &Computer, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    let (_, cx) = computer.open(None, cx);
    press(cx, "Remember installation");
    computer.connect(cx);
    wait_for(cx, "Link code");
    cx
}

fn with_todays() -> (Computer, pretend::Computer) {
    let mut computer = Computer::new();
    let windows = pretend::Computer::with_voxly();
    computer.links = Links::with(windows.clone());
    (computer, windows)
}

const SIGN_IN: &str = "Sign in with browser";

/// The program borrows them beside the window, not in it.
#[track_caller]
fn wait_for_links(windows: &pretend::Computer, whose: &str, cx: &mut VisualTestContext) {
    for _ in 0..500 {
        cx.run_until_parked();
        if windows.opens() == whose {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the links belong to {}", windows.opens());
}

#[gpui::test]
fn the_links_are_borrowed_only_while_a_browser_signs_in(cx: &mut TestAppContext) {
    let (computer, windows) = with_todays();
    let cx = at_the_way_in(&computer, cx);
    assert_eq!(windows.opens(), "today's Voxly");
    computer.server.answer_claims("pending");
    press(cx, SIGN_IN);
    wait_for_links(&windows, "Preview", cx);

    // A page of another address, and one that means harm.
    let elsewhere = "voxly://open?origin=https%3A%2F%2Fchat.example";
    computer.arrives(Arrival::Link(elsewhere.into()), cx);
    computer.arrives(Arrival::Link("voxly://open?origin=x".into()), cx);
    wait_for(cx, "That link does not start a sign-in.");
    assert_eq!(windows.state().started.len(), 1);
    assert_eq!(windows.state().started[0].1, elsewhere);
    assert!(!shows(cx, "Open this address?"));

    computer.arrives(Arrival::Link(computer.link()), cx);
    wait_for(cx, "77");
    assert_eq!(windows.opens(), "today's Voxly");
    // The button was pressed twice.
    computer.arrives(Arrival::Link(computer.link()), cx);
    assert!(shows(cx, "77"));
    computer.server.answer_claims("approved");
    wait_for(cx, SIGNED_IN);
}

#[gpui::test]
fn a_link_of_another_page_never_ends_the_sign_in(cx: &mut TestAppContext) {
    let (computer, windows) = with_todays();
    let cx = at_the_way_in(&computer, cx);
    computer.server.answer_claims("pending");
    press(cx, SIGN_IN);
    wait_for_links(&windows, "Preview", cx);
    // Nothing is asked of the server for them, so it does not matter that it is away.
    let asked = computer.server.times_asked("GET /api/config");
    let elsewhere = "voxly://open?origin=https%3A%2F%2Fchat.example";
    computer.arrives(Arrival::Link(elsewhere.into()), cx);
    computer.arrives(Arrival::Link("voxly://open?origin=x".into()), cx);
    wait_for(cx, "That link does not start a sign-in.");
    assert_eq!(computer.server.times_asked("GET /api/config"), asked);

    // Nor does a server that is away for the right one. The page can open it again.
    let away = Instead::Say(http(503, "", &json!({})));
    computer.server.instead("GET /api/config", away);
    computer.arrives(Arrival::Link(computer.link()), cx);
    wait_for(cx, "Check the address and your connection");
    assert_eq!(windows.opens(), "Preview");

    // One that comes while the right one is being used is not lost.
    computer.arrives(Arrival::Link(computer.link()), cx);
    computer.arrives(Arrival::Link(elsewhere.into()), cx);
    wait_for(cx, "77");
    assert_eq!(windows.opens(), "today's Voxly");
    let started = windows.state().started.len();
    assert_eq!(started, 2);
}

#[gpui::test]
fn a_sign_in_the_member_cancels_gives_the_links_back(cx: &mut TestAppContext) {
    let (computer, windows) = with_todays();
    let cx = at_the_way_in(&computer, cx);
    press(cx, SIGN_IN);
    wait_for_links(&windows, "Preview", cx);
    press(cx, "Cancel");
    wait_for_links(&windows, "today's Voxly", cx);
}

#[gpui::test]
fn quitting_in_the_middle_of_a_sign_in_gives_the_links_back(cx: &mut TestAppContext) {
    let (computer, windows) = with_todays();
    let cx = at_the_way_in(&computer, cx);
    press(cx, SIGN_IN);
    wait_for_links(&windows, "Preview", cx);
    assert!(cx.simulate_close());
    assert_eq!(windows.opens(), "today's Voxly");
}

#[gpui::test]
fn an_invite_is_not_taken_for_a_sign_in(cx: &mut TestAppContext) {
    let (computer, windows) = with_todays();
    let cx = at_the_way_in(&computer, cx);
    press(cx, SIGN_IN);
    wait_for_links(&windows, "Preview", cx);
    let launch = computer.link().rsplit('=').next().unwrap().to_owned();
    computer.server.expect_an_invite(&launch);
    let refusal = http(404, "", &json!({ "error": "authorization_invalid" }));
    let route = "POST /api/devices/desktop-authorizations";
    computer.server.instead(route, Instead::Say(refusal));
    computer.arrives(Arrival::Link(computer.link()), cx);
    wait_for(cx, "That link carries an Invite.");
    assert!(computer.saved().list().is_empty());
}

/// Killed, a sign-in leaves its entry behind, and the next link starts this program.
#[test]
fn a_link_after_a_killed_sign_in_goes_to_todays_voxly() {
    let (computer, windows) = with_todays();
    let good = computer.link();
    assert!(crate::is_for_the_installed_one(&good, &computer.links));
    assert_eq!(windows.state().started.len(), 1);
    for bad in ["voxly:", "voxly://open?origin=http%3A%2F%2Fchat.example"] {
        assert!(!crate::is_for_the_installed_one(bad, &computer.links));
    }
    assert_eq!(windows.state().started.len(), 1);
    // Without today's Voxly it opens here.
    let links = Links::with(pretend::Computer::default());
    assert!(!crate::is_for_the_installed_one(&good, &links));
}

#[gpui::test]
fn without_todays_voxly_a_link_opens_its_address_here(cx: &mut TestAppContext) {
    let mut computer = Computer::new();
    let windows = pretend::Computer::default();
    computer.links = Links::with(windows.clone());
    computer.links.settle();
    let (_, cx) = computer.open(None, cx);
    computer.arrives(Arrival::Link(computer.link()), cx);
    assert!(shows(cx, "Open this address?"));
    press(cx, "Open");
    wait_for(cx, LET_IN);
    press(cx, "Sign in");
    wait_for(cx, SIGNED_IN);
    assert_eq!(windows.opens(), "Preview");
}
