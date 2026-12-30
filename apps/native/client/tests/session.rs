//! Staying signed in: what a crash, a lost answer or a refusal leaves behind.

mod support;

use std::time::Duration;

use serde_json::json;
use support::{Folder, Instead, Server, http};
use tokio::sync::oneshot;
use voxly_client::{
    keep::Keep,
    session::{Opened, Session, Standing, Unasked, Why},
    trouble::Trouble,
};

fn open_link(server: &Server) -> String {
    let launch = "12345678-1234-1234-1234-123456789abc";
    format!("voxly://open?origin={}&launch={launch}", server.address)
}

/// Starts the program again: nothing is left of the last run but its files.
async fn start_again(server: &Server, folder: &Folder) -> Opened {
    Session::open(server.at(), folder.keep()).await.unwrap()
}

async fn still_signed_in(server: &Server, folder: &Folder) -> Session {
    match start_again(server, folder).await {
        Opened::SignedIn(session, user) => {
            assert_eq!(user.nickname, "Deniz");
            session
        }
        Opened::SignedOut { why, .. } => panic!("signed out: {why:?}"),
    }
}

async fn signed_out(server: &Server, folder: &Folder) -> Option<Why> {
    match start_again(server, folder).await {
        Opened::SignedIn(..) => panic!("still signed in"),
        Opened::SignedOut { why, .. } => why,
    }
}

#[tokio::test]
async fn a_member_is_still_signed_in_after_the_program_was_closed() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    assert!(session.is_kept());
    drop(session);
    server.pass(60.0 * 24.0);
    still_signed_in(&server, &folder).await;
}

#[tokio::test]
async fn a_rotated_token_is_on_disk_before_it_is_used_and_reported_only_later() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    server.pass(15.0);
    session.me().await.unwrap();
    assert_eq!(server.rotations(), 1);
    assert!(session.cookie_header().contains(&server.current()));

    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(5 * 60)).await;
    tokio::time::resume();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(server.times_asked("POST /api/session/confirm"), 0);
    server.pass(5.2);
    // The rest passes for real: a stopped clock would jump over the request as well.
    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(9500)).await;
    tokio::time::resume();
    for _ in 0..100 {
        if server.is_confirmed() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(server.times_asked("POST /api/session/confirm"), 1);
    assert!(server.is_confirmed());

    drop(session);
    server.pass(60.0);
    still_signed_in(&server, &folder).await;
}

/// The process ends right after the new token was written, before anything was reported.
#[tokio::test]
async fn a_crash_between_storing_and_confirming_signs_nobody_out() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    server.pass(15.0);
    session.me().await.unwrap();
    assert!(!server.is_confirmed());
    drop(session);
    server.pass(10.0);
    drop(still_signed_in(&server, &folder).await);
    assert!(server.is_confirmed());
    server.pass(60.0 * 24.0 * 30.0);
    still_signed_in(&server, &folder).await;
}

/// The server made a new token and the answer with it never arrived.
#[tokio::test]
async fn a_rotation_lost_before_confirming_signs_nobody_out() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    server.pass(15.0);
    server.instead("GET /api/me", Instead::Lose);
    assert!(session.me().await.is_err());
    assert_eq!(server.rotations(), 1);
    assert!(!session.cookie_header().contains(&server.current()));
    drop(session);
    server.pass(60.0 * 24.0);
    let session = still_signed_in(&server, &folder).await;
    // The server sent another, and that one is kept too.
    assert!(session.cookie_header().contains(&server.current()));
    drop(session);
    server.pass(60.0);
    still_signed_in(&server, &folder).await;
}

/// A full disk must not leave the member with a token that is only in memory.
#[tokio::test]
async fn a_new_token_that_cannot_be_saved_leaves_the_old_one_in_use() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    let first = server.current();
    // A folder where the next file would be written.
    let kept = folder.files().remove(0);
    let in_the_way = voxly_platform::files::half(&kept);
    std::fs::create_dir(&in_the_way).unwrap();
    server.pass(15.0);
    session.me().await.unwrap();
    assert!(session.cookie_header().contains(&first));
    server.pass(20.0);
    session.me().await.unwrap();
    std::fs::remove_dir(&in_the_way).unwrap();
    server.pass(20.0);
    session.me().await.unwrap();
    assert!(session.cookie_header().contains(&server.current()));
    drop(session);
    server.pass(60.0);
    still_signed_in(&server, &folder).await;
}

#[tokio::test]
async fn an_answer_from_before_a_newer_sign_in_neither_replaces_nor_removes_it() {
    for refused in [false, true] {
        let (server, folder) = (Server::start().await, Folder::new());
        let keep = folder.keep();
        let older = server.sign_in(keep.clone()).await;
        server.pass(15.0);
        if refused {
            server.revoke();
        }
        let (tell, told) = oneshot::channel();
        server.instead("GET /api/me", Instead::Wait(told));
        let asking = tokio::spawn({
            let older = older.clone();
            async move { older.standing().await }
        });
        while server.times_asked("GET /api/me") == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let newer = server.sign_in(keep).await;
        let signed_in_with = server.current();
        tell.send(()).unwrap();
        let standing = asking.await.unwrap();
        assert_eq!(matches!(standing, Standing::Over(_)), refused);
        assert!(newer.cookie_header().contains(&signed_in_with));
        drop((older, newer));
        let session = still_signed_in(&server, &folder).await;
        assert!(session.cookie_header().contains(&signed_in_with));
    }
}

#[tokio::test]
async fn one_refusal_followed_by_success_clears_nothing() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    let before = session.cookie_header();
    // With the header a server sends as it signs a browser out.
    let gone = before.split_once('=').unwrap().0;
    let headers = format!("Set-Cookie: {gone}=; Path=/; Max-Age=0\r\n");
    let refusal = http(401, &headers, &json!({ "error": "unauthorized" }));
    server.instead("GET /api/me", Instead::Say(refusal));
    assert!(matches!(session.standing().await, Standing::SignedIn(_)));
    assert_eq!(server.times_asked("GET /api/me"), 2);
    assert_eq!(session.cookie_header(), before);
    drop(session);
    still_signed_in(&server, &folder).await;
}

#[tokio::test]
async fn two_refusals_clear_the_session_and_say_why() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    server.revoke();
    assert!(matches!(
        session.standing().await,
        Standing::Over(Why::Revoked)
    ));
    assert_eq!(session.cookie_header(), "");
    assert!(folder.files().is_empty());
    assert_eq!(signed_out(&server, &folder).await, None);
}

/// The address is right, but what answers 401 is a proxy or a hotel's network.
#[tokio::test]
async fn somebody_elses_refusal_clears_nothing() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    for _ in 0..2 {
        let refusal = "HTTP/1.1 401 No\r\nContent-Length: 5\r\nConnection: close\r\n\r\nlogin";
        server.instead("GET /api/me", Instead::Say(refusal.into()));
    }
    assert!(matches!(session.standing().await, Standing::Unknown(_)));
    drop(session);
    let _ = server.current();
}

#[tokio::test]
async fn being_offline_at_the_start_clears_nothing() {
    let (server, folder) = (Server::start().await, Folder::new());
    drop(server.sign_in(folder.keep()).await);
    let before = std::fs::read(&folder.files()[0]).unwrap();

    // Nothing answers, then only the last question gets no answer.
    server.instead("GET /api/health", Instead::Lose);
    let error = Session::open(server.at(), folder.keep())
        .await
        .err()
        .unwrap();
    assert_eq!(Trouble::of(&error), Trouble::Unreachable);
    server.instead("GET /api/config", Instead::Lose);
    let error = Session::open(server.at(), folder.keep())
        .await
        .err()
        .unwrap();
    assert_eq!(Trouble::of(&error), Trouble::Unreachable);
    server.instead("GET /api/me", Instead::Lose);
    let error = Session::open(server.at(), folder.keep())
        .await
        .err()
        .unwrap();
    assert_eq!(Trouble::of(&error), Trouble::Unreachable);

    assert_eq!(std::fs::read(&folder.files()[0]).unwrap(), before);
    still_signed_in(&server, &folder).await;
}

#[tokio::test]
async fn an_address_that_is_not_voxly_is_not_opened() {
    let (server, folder) = (Server::start().await, Folder::new());
    for answer in [
        http(200, "", &json!({ "status": "fine" })),
        http(404, "", &json!({ "error": "not_found" })),
        "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\n<html>".into(),
    ] {
        server.instead("GET /api/health", Instead::Say(answer));
        let error = Session::open(server.at(), folder.keep())
            .await
            .err()
            .unwrap();
        assert_eq!(Trouble::of(&error), Trouble::Unreachable);
    }
    // The version comes first, always. After that nothing more is asked, or told.
    assert_eq!(server.times_asked("GET /api/me"), 0);
}

#[tokio::test]
async fn two_installations_are_kept_apart() {
    let folder = Folder::new();
    let (one, two) = (Server::start().await, Server::start().await);
    // The rules number their tokens, so the second server's must differ.
    let keep = folder.keep();
    drop(two.sign_in(keep.clone()).await);
    let second = two.sign_in(keep.clone()).await;
    let first = one.sign_in(keep).await;
    assert_eq!(folder.files().len(), 2);
    assert_ne!(first.cookie_header(), second.cookie_header());

    first.sign_out().await.unwrap();
    assert_eq!(folder.files().len(), 1);
    drop((first, second));
    assert_eq!(signed_out(&one, &folder).await, None);
    let second = still_signed_in(&two, &folder).await;
    assert!(second.cookie_header().contains(&two.current()));

    // A file that somebody moved to the other address is of no use there.
    let own = folder.files().remove(0);
    drop(one.sign_in(folder.keep()).await);
    let other = folder
        .files()
        .into_iter()
        .find(|file| *file != own)
        .unwrap();
    std::fs::copy(&own, &other).unwrap();
    assert_eq!(signed_out(&one, &folder).await, Some(Why::Unreadable));
    assert!(
        one.heads()
            .iter()
            .all(|head| !head.contains(&two.current()))
    );
}

#[tokio::test]
async fn a_session_that_cannot_be_opened_stays_until_the_next_sign_in() {
    let (server, folder) = (Server::start().await, Folder::new());
    drop(server.sign_in(folder.keep()).await);
    let file = folder.files().remove(0);
    std::fs::write(&file, "damaged").unwrap();
    assert_eq!(signed_out(&server, &folder).await, Some(Why::Unreadable));
    assert_eq!(std::fs::read(&file).unwrap(), b"damaged");
    drop(server.sign_in(folder.keep()).await);
    still_signed_in(&server, &folder).await;
}

#[tokio::test]
async fn signing_out_ends_the_session_on_the_server_first() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    server.instead("POST /api/logout", Instead::Say("nonsense".into()));
    assert!(session.sign_out().await.is_err());
    assert!(matches!(session.standing().await, Standing::SignedIn(_)));
    assert_eq!(folder.files().len(), 1);

    session.sign_out().await.unwrap();
    assert!(folder.files().is_empty());
    assert_eq!(session.cookie_header(), "");
    assert!(matches!(
        session.standing().await,
        Standing::Over(Why::ByMember)
    ));
}

/// An answer that was on its way as the member signed out brings nothing back.
#[tokio::test]
async fn a_late_answer_does_not_undo_a_sign_out() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    server.pass(15.0);
    let (tell, told) = oneshot::channel();
    server.instead("GET /api/me", Instead::Wait(told));
    let asking = tokio::spawn({
        let session = session.clone();
        async move { session.me().await }
    });
    while server.rotations() == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    session.sign_out().await.unwrap();
    tell.send(()).unwrap();
    asking.await.unwrap().unwrap();
    assert_eq!(session.cookie_header(), "");
    assert!(folder.files().is_empty());
}

/// Nothing stops a second copy of the program yet.
#[tokio::test]
async fn another_copy_of_the_program_may_replace_the_token() {
    let (server, folder) = (Server::start().await, Folder::new());
    let one = server.sign_in(folder.keep()).await;
    let two = still_signed_in(&server, &folder).await;
    server.pass(15.0);
    two.me().await.unwrap();
    server.pass(6.0);
    two.me().await.unwrap();
    server.pass(6.0);
    // By now the server refuses the token the first copy holds.
    assert!(matches!(one.standing().await, Standing::SignedIn(_)));
    assert_eq!(one.cookie_header(), two.cookie_header());
}

/// The server answers a sign-out with a token it no longer accepts like any other.
#[tokio::test]
async fn signing_out_ends_what_another_copy_of_the_program_went_on_with() {
    let (server, folder) = (Server::start().await, Folder::new());
    let one = server.sign_in(folder.keep()).await;
    let two = still_signed_in(&server, &folder).await;
    server.pass(15.0);
    two.me().await.unwrap();
    server.pass(6.0);
    two.me().await.unwrap();
    server.pass(6.0);

    server.instead("GET /api/me", Instead::Say("nonsense".into()));
    assert!(one.sign_out().await.is_err());
    assert_eq!(folder.files().len(), 1);
    two.me().await.unwrap();

    one.sign_out().await.unwrap();
    assert!(two.me().await.is_err());
    assert!(folder.files().is_empty());
}

/// Both tokens are still accepted, and only the other copy knows the newer one.
#[tokio::test]
async fn signing_out_leaves_no_newer_token_behind() {
    let (server, folder) = (Server::start().await, Folder::new());
    let one = server.sign_in(folder.keep()).await;
    let two = still_signed_in(&server, &folder).await;
    server.pass(15.0);
    two.me().await.unwrap();
    one.sign_out().await.unwrap();
    assert!(two.me().await.is_err());
    assert!(folder.files().is_empty());
}

#[tokio::test]
async fn a_token_that_was_replaced_long_ago_is_called_that() {
    let (server, folder) = (Server::start().await, Folder::new());
    let one = server.sign_in(Keep::nowhere()).await;
    drop(server.sign_in(folder.keep()).await);
    drop(one);
    let old = std::fs::read(&folder.files()[0]).unwrap();
    let session = still_signed_in(&server, &folder).await;
    for minutes in [15.0, 6.0, 6.0] {
        server.pass(minutes);
        session.me().await.unwrap();
    }
    drop(session);
    // As from a backup.
    std::fs::write(&folder.files()[0], old).unwrap();
    assert_eq!(signed_out(&server, &folder).await, Some(Why::Reused));
}

#[tokio::test]
async fn nothing_is_written_where_nothing_can_encrypt() {
    let (server, folder) = (Server::start().await, Folder::new());
    let keep = Keep::new(Some(folder.file("sessions")), None);
    let session = server.sign_in(keep).await;
    assert!(!session.is_kept());
    server.pass(15.0);
    session.me().await.unwrap();
    // Signed in all the same, until the program ends.
    assert!(session.cookie_header().contains(&server.current()));
    assert!(folder.files().is_empty());
}

#[tokio::test]
async fn a_link_code_a_browser_sign_in_and_what_can_go_wrong_with_them() {
    let server = Server::start().await;
    let session = Session::new(&server.address).unwrap();
    assert!(session.takes_codes().await.unwrap());
    let claim = session.claim(" ABCD-EFGH ").await.unwrap();
    assert_eq!(claim.confirmation, "42");
    server.answer_claims("refused");
    let error = session.collect(claim).await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::Refused);

    let refusal = http(404, "", &json!({ "error": "link_invalid" }));
    server.instead("POST /api/devices/links/claim", Instead::Say(refusal));
    let error = session.claim("ABCD-EFGH").await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::CodeInvalid);

    // With Turnstile only the browser is left, and that way needs none here.
    server.ask_for_turnstile();
    assert!(!session.takes_codes().await.unwrap());
    let error = session.claim("ABCD-EFGH").await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::NeedsBrowser);
    let launch = "0b0e7a52-6c1f-4f0e-9d0a-3f6b0c1d2e3f";
    let link = format!("voxly://open?origin={}&launch={launch}", server.address);
    let claim = session.claim(&link).await.unwrap();
    assert_eq!(claim.confirmation, "77");
    server.answer_claims("approved");
    assert_eq!(session.collect(claim).await.unwrap().id, "u");
    let cancelled = "POST /api/devices/desktop-authorizations/a/cancel";
    assert_eq!(server.times_asked(cancelled), 0);

    let refusal = http(404, "", &json!({ "error": "authorization_invalid" }));
    server.instead(
        "POST /api/devices/desktop-authorizations",
        Instead::Say(refusal),
    );
    let error = session.claim(&link).await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::OpenLinkUsed);

    // Both kinds of link look alike, and only the server knows which one it is.
    server.expect_an_invite(launch);
    let refusal = http(404, "", &json!({ "error": "authorization_invalid" }));
    server.instead(
        "POST /api/devices/desktop-authorizations",
        Instead::Say(refusal),
    );
    let error = session.claim(&link).await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::OpenLinkInvite);
    let elsewhere = link.replace("127.0.0.1", "localhost");
    let error = session.claim(&elsewhere).await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::OpenLinkElsewhere);

    // Given up here, the browser stops asking the member to approve.
    drop(session.claim(&link).await.unwrap());
    for _ in 0..100 {
        if server.times_asked(cancelled) == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("nobody told the browser");
}

const LOGOUT: &str = "POST /api/logout";

/// Signed in on the server, and not agreed to here.
async fn unasked(server: &Server, folder: &Folder) -> Unasked {
    let unasked = Session::fresh(server.at(), folder.keep())
        .unwrap()
        .unasked();
    let claim = unasked.session().claim("ABCD-EFGH").await.unwrap();
    unasked.session().collect(claim).await.unwrap();
    unasked
}

#[tokio::test]
async fn a_session_is_on_the_disk_only_once_the_member_agreed() {
    let (server, folder) = (Server::start().await, Folder::new());
    let waiting = unasked(&server, &folder).await;
    assert!(folder.files().is_empty());
    let session = waiting.accept();
    assert!(session.is_kept());
    assert_eq!(folder.files().len(), 1);
    assert_eq!(server.times_asked(LOGOUT), 0);
    assert!(matches!(session.standing().await, Standing::SignedIn(_)));
    let opened = Session::open(server.at(), folder.keep()).await.unwrap();
    assert!(matches!(opened, Opened::SignedIn(..)));
}

#[tokio::test]
async fn a_session_the_member_did_not_want_ends_on_the_server_and_leaves_nothing() {
    let (server, folder) = (Server::start().await, Folder::new());
    unasked(&server, &folder).await.refuse().await;
    assert_eq!(server.times_asked(LOGOUT), 1);
    assert!(folder.files().is_empty());

    // However it was let go of.
    drop(unasked(&server, &folder).await);
    for _ in 0..100 {
        if server.times_asked(LOGOUT) == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(server.times_asked(LOGOUT), 2);
    assert!(folder.files().is_empty());

    // Nobody signed in, so there is nothing to end.
    let session = Session::fresh(server.at(), folder.keep()).unwrap();
    session.unasked().refuse().await;
    assert_eq!(server.times_asked(LOGOUT), 2);

    // A server that is away for a moment is asked again.
    let away = Instead::Say(http(503, "", &json!({})));
    server.instead(LOGOUT, away);
    unasked(&server, &folder).await.refuse().await;
    assert_eq!(server.times_asked(LOGOUT), 4);
    assert!(folder.files().is_empty());
}

#[tokio::test]
async fn a_lost_answer_while_waiting_for_the_approval_is_asked_for_again() {
    let server = Server::start().await;
    // Ten times as fast, since it asks only every few seconds.
    let faster = tokio::spawn(async {
        loop {
            std::thread::sleep(Duration::from_millis(5));
            tokio::time::pause();
            tokio::time::advance(Duration::from_millis(50)).await;
            tokio::time::resume();
            tokio::task::yield_now().await;
        }
    });
    for (code, route) in [
        ("ABCD-EFGH", "POST /api/devices/links/collect"),
        ("link", "POST /api/devices/desktop-authorizations/a/collect"),
    ] {
        let session = Session::fresh(server.at(), Keep::nowhere()).unwrap();
        let link = open_link(&server);
        let code = if code == "link" { &link } else { code };
        let claim = session.claim(code).await.unwrap();
        server.instead(route, Instead::Say(http(502, "", &json!({}))));
        server.instead(route, Instead::Say(http(429, "", &json!({}))));
        server.instead(route, Instead::Say(String::new()));
        assert_eq!(session.collect(claim).await.unwrap().nickname, "Deniz");
    }
    faster.abort();
    let cancelled = "POST /api/devices/desktop-authorizations/a/cancel";
    assert_eq!(server.times_asked(cancelled), 0);
}

#[tokio::test]
async fn a_file_that_cannot_be_read_right_now_is_not_a_lost_session() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    let file = folder.files().remove(0);
    let aside = file.with_extension("aside");
    // Something else holds the file, as a virus scanner may.
    let block = || {
        std::fs::rename(&file, &aside).unwrap();
        std::fs::create_dir(&file).unwrap();
    };
    let free = || {
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&aside, &file).unwrap();
    };
    block();
    assert!(Session::open(server.at(), folder.keep()).await.is_err());
    server.revoke();
    assert!(matches!(session.standing().await, Standing::Unknown(_)));
    free();
    assert!(matches!(
        session.standing().await,
        Standing::Over(Why::Revoked)
    ));
    assert!(folder.files().is_empty());
}

#[tokio::test]
async fn another_accounts_session_is_neither_taken_over_nor_removed() {
    let (server, folder) = (Server::start().await, Folder::new());
    let first = server.sign_in(folder.keep()).await;
    // Another copy of the program signs out, and somebody else in.
    server.become_somebody_else();
    server.sign_in(folder.keep()).await;
    assert!(matches!(first.standing().await, Standing::Over(_)));
    match start_again(&server, &folder).await {
        Opened::SignedIn(_, user) => assert_eq!(user.id, "somebody-else"),
        Opened::SignedOut { why, .. } => panic!("signed out: {why:?}"),
    }
}

#[tokio::test]
async fn a_server_of_another_version_is_called_that_before_anything_else() {
    let server = Server::start().await;
    let newer = json!({ "contractVersion": 999, "turnstile": null });
    server.instead("GET /api/config", Instead::Say(http(200, "", &newer)));
    server.instead(
        "GET /api/health",
        Instead::Say(http(200, "", &json!({ "status": "fine" }))),
    );
    let opened = Session::open(server.at(), Keep::nowhere()).await;
    let error = opened.err().expect("it was opened");
    assert!(matches!(Trouble::of(&error), Trouble::Outdated(_)));
}
