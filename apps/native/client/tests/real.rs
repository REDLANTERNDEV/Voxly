//! The same promises as `session.rs`, kept by a real Voxly server.
//!
//! `node apps/native/lab/session.mjs` starts one and runs this.

mod support;

use std::time::Duration;

use support::Folder;
use voxly_client::{
    Client, ClientEvent,
    address::Address,
    session::{Opened, Session, Standing, Why},
    trouble::Trouble,
};
use voxly_media::audio::Devices;

/// Asks the script for something only it can do.
async fn lab(what: &str) -> String {
    let helper = std::env::var("VOXLY_LAB_HELPER").expect("run lab/session.mjs");
    let answer = reqwest::get(format!("{helper}/{what}")).await.unwrap();
    answer.error_for_status().unwrap().text().await.unwrap()
}

fn address() -> Address {
    let base = std::env::var("VOXLY_LAB").expect("run lab/session.mjs");
    Address::typed(&base).unwrap()
}

async fn open(folder: &Folder) -> anyhow::Result<Opened> {
    Session::open(address(), folder.keep()).await
}

async fn still_signed_in(folder: &Folder) -> Session {
    match open(folder).await.unwrap() {
        Opened::SignedIn(session, user) => {
            assert_eq!(user.nickname, "Lab");
            session
        }
        Opened::SignedOut { why, .. } => panic!("signed out: {why:?}"),
    }
}

/// Starts in the browser, as with the web's "Open in app".
async fn through_the_browser(folder: &Folder) -> Session {
    let session = Session::fresh(address(), folder.keep()).unwrap();
    let claim = session.claim(&lab("launch").await).await.unwrap();
    assert_eq!(claim.confirmation, lab("launch-number").await);
    lab("launch-approve").await;
    assert_eq!(session.collect(claim).await.unwrap().nickname, "Lab");
    session
}

#[tokio::test]
#[ignore = "needs lab/session.mjs"]
async fn a_member_signs_in_and_stays_signed_in() {
    let folder = Folder::new();

    // A Link code, on a server without Turnstile.
    let session = Session::fresh(address(), folder.keep()).unwrap();
    assert!(session.takes_codes().await.unwrap());
    let error = session.claim("ABCD-EFGH").await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::CodeInvalid);
    let claim = session.claim(&lab("code").await).await.unwrap();
    assert_eq!(claim.confirmation, lab("waiting").await);
    lab("approve").await;
    assert_eq!(session.collect(claim).await.unwrap().nickname, "Lab");
    drop(session);
    let session = still_signed_in(&folder).await;
    println!("signed in with a Link code, and still after starting again");

    // Replaced, then reported once the server believes it.
    let first = session.cookie_header();
    lab("pass-16").await;
    session.me().await.unwrap();
    assert_ne!(session.cookie_header(), first);
    assert_eq!(lab("unconfirmed").await, "1");
    // The server takes no word for it this soon, which is why the client waits.
    session.me().await.unwrap();
    assert_eq!(lab("unconfirmed").await, "1");
    lab("pass-6").await;
    drop(session);
    let session = still_signed_in(&folder).await;
    assert_eq!(lab("unconfirmed").await, "0");
    println!("a replaced token was kept, and reported after five minutes");

    // A crash right after a new token was written: a month later it still signs in.
    lab("pass-16").await;
    session.me().await.unwrap();
    drop(session);
    lab("pass-43200").await;
    drop(still_signed_in(&folder).await);
    println!("a crash between storing and confirming signed nobody out");

    // The new token never arrived: the file from before is all there is.
    lab("pass-20").await;
    let session = still_signed_in(&folder).await;
    lab("pass-20").await;
    let before = std::fs::read(&folder.files()[0]).unwrap();
    session.me().await.unwrap();
    drop(session);
    std::fs::write(&folder.files()[0], &before).unwrap();
    lab("pass-1440").await;
    let session = still_signed_in(&folder).await;
    drop(session);
    lab("pass-10").await;
    drop(still_signed_in(&folder).await);
    println!("a lost new token signed nobody out");

    // A file from long before a token that did arrive is refused, by its own name.
    let after = std::fs::read(&folder.files()[0]).unwrap();
    std::fs::write(&folder.files()[0], &before).unwrap();
    lab("pass-10").await;
    match open(&folder).await.unwrap() {
        Opened::SignedOut { why, .. } => assert_eq!(why, Some(Why::Reused)),
        Opened::SignedIn(..) => panic!("an old token still works"),
    }
    std::fs::write(folder.file(&file_name()), after).unwrap();
    println!("an old copy of the session is refused as one");

    // Nobody home: nothing is cleared.
    lab("down").await;
    let error = open(&folder).await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::Unreachable);
    lab("up").await;
    let session = still_signed_in(&folder).await;
    println!("being offline cleared nothing");

    // Signing out ends it on the server, also when a second copy of the program has long
    // replaced the token this one has.
    let other = still_signed_in(&folder).await;
    for minutes in ["pass-16", "pass-6", "pass-6"] {
        lab(minutes).await;
        other.me().await.unwrap();
    }
    assert_ne!(session.cookie_header(), other.cookie_header());
    let old = std::fs::read(&folder.files()[0]).unwrap();
    session.sign_out().await.unwrap();
    assert!(other.me().await.is_err());
    assert!(folder.files().is_empty());
    std::fs::write(folder.file(&file_name()), old).unwrap();
    match open(&folder).await.unwrap() {
        Opened::SignedOut { why, .. } => assert_eq!(why, Some(Why::Revoked)),
        Opened::SignedIn(..) => panic!("the server still has the session"),
    }
    assert!(folder.files().is_empty());
    println!("signing out ended the session on the server");

    // With Turnstile, a Link code needs the browser, and a browser sign-in works.
    lab("turnstile-on").await;
    let session = Session::fresh(address(), folder.keep()).unwrap();
    assert!(!session.takes_codes().await.unwrap());
    let error = session.claim(&lab("code").await).await.err().unwrap();
    assert_eq!(Trouble::of(&error), Trouble::NeedsBrowser);
    drop(through_the_browser(&folder).await);
    drop(still_signed_in(&folder).await);
    println!("signed in through the browser with Turnstile on");

    // Given up here, the browser hears of it.
    let claim = session.claim(&lab("launch").await).await.unwrap();
    drop(claim);
    let ended = async {
        while lab("launch-ended").await != "true" {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), ended)
        .await
        .unwrap();
    lab("turnstile-off").await;
    let session = through_the_browser(&folder).await;
    println!("signed in through the browser with Turnstile off");

    // Revoked on another Device while connected.
    let user = session.me().await.unwrap();
    let (_commands, mut events) = Client::start(session.clone(), user, Devices::Synthetic);
    let mut wait_for = async |wanted: fn(&ClientEvent) -> bool| {
        let found = async {
            loop {
                let event = events.recv().await.expect("the client ended");
                if wanted(&event) {
                    return event;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(20), found)
            .await
            .unwrap()
    };
    wait_for(|event| matches!(event, ClientEvent::Rooms(_))).await;
    lab("revoke").await;
    lab("down").await;
    lab("up").await;
    let told = wait_for(|event| matches!(event, ClientEvent::SignedOut(_))).await;
    assert!(matches!(told, ClientEvent::SignedOut(Why::Revoked)));
    assert!(matches!(
        session.standing().await,
        Standing::Over(Why::Revoked)
    ));
    assert!(folder.files().is_empty());
    println!("a session revoked elsewhere ended here, and its file went");
}

/// The one file name there is for this address.
fn file_name() -> String {
    support::hash(&address().origin()) + ".session"
}
