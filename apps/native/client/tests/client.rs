//! How a running client learns that its session is over, or that it is not.

mod support;

use std::time::Duration;

use serde_json::json;
use support::{Folder, Instead, Server, http, is_lost};
use tokio::sync::mpsc;
use voxly_client::{
    Client, ClientCommand, ClientEvent,
    session::{Session, Why},
};
use voxly_media::devices::Devices;

type Running = (
    mpsc::UnboundedSender<ClientCommand>,
    mpsc::UnboundedReceiver<ClientEvent>,
);

async fn start(session: &Session) -> Running {
    let user = session.me().await.unwrap();
    let (commands, mut events) = Client::start(session.clone(), user, Devices::Synthetic);
    until(&mut events, |event| matches!(event, ClientEvent::Listed)).await;
    (commands, events)
}

async fn until(
    events: &mut mpsc::UnboundedReceiver<ClientEvent>,
    wanted: impl Fn(&ClientEvent) -> bool,
) -> ClientEvent {
    let found = async {
        loop {
            let event = events.recv().await.expect("the client ended");
            if wanted(&event) {
                return event;
            }
            assert!(!matches!(event, ClientEvent::SignedOut(_)), "signed out");
        }
    };
    tokio::time::timeout(Duration::from_secs(10), found)
        .await
        .expect("the client said nothing of the kind")
}

async fn signed_out(events: &mut mpsc::UnboundedReceiver<ClientEvent>) -> Why {
    match until(events, |event| matches!(event, ClientEvent::SignedOut(_))).await {
        ClientEvent::SignedOut(why) => why,
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn a_lost_connection_with_one_refusal_keeps_the_member_signed_in() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    let (_commands, mut events) = start(&session).await;
    let refusal = http(401, "", &json!({ "error": "unauthorized" }));
    server.instead("GET /api/me", Instead::Say(refusal));
    server.close_sockets();
    until(&mut events, is_lost).await;
    until(&mut events, |event| matches!(event, ClientEvent::Listed)).await;
    assert_eq!(folder.files().len(), 1);
}

/// Another Device, an owner's ban and an owner's sign-out all look like this.
#[tokio::test]
async fn a_session_revoked_elsewhere_ends_here() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    let (_commands, mut events) = start(&session).await;
    server.revoke();
    server.close_sockets();
    assert_eq!(signed_out(&mut events).await, Why::Revoked);
    assert!(folder.files().is_empty());
    assert!(events.recv().await.is_none());
}

/// The server ends the sessions, says why and closes the socket, all before it answers anybody.
#[tokio::test]
async fn a_deleted_account_says_who_deleted_it() {
    for (reason, why) in [
        ("request_approved", Why::DeletionApproved),
        ("owner_initiated", Why::DeletedByOwner),
    ] {
        let (server, folder) = (Server::start().await, Folder::new());
        let session = server.sign_in(folder.keep()).await;
        let (_commands, mut events) = start(&session).await;
        server.revoke();
        server.send("account:deleted", json!({ "reason": reason }));
        server.end_sockets();
        assert_eq!(signed_out(&mut events).await, why);
        assert!(folder.files().is_empty());
    }
}

/// A question goes over another connection than the reason, and its refusal can be faster.
#[tokio::test]
async fn a_refusal_does_not_come_before_the_reason_for_it() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    let (commands, mut events) = start(&session).await;
    server.revoke();
    let (answer, answered) = tokio::sync::oneshot::channel();
    assert!(commands.send(ClientCommand::AskServers(answer)).is_ok());
    assert!(answered.await.unwrap().is_none());
    // The session has ended here, too. That much is known, and not why.
    while !folder.files().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    server.send("account:deleted", json!({ "reason": "owner_initiated" }));
    server.end_sockets();
    assert_eq!(signed_out(&mut events).await, Why::DeletedByOwner);
    assert!(folder.files().is_empty());
}

/// Nobody waits long for a reason that does not come.
#[tokio::test]
async fn a_refusal_without_a_reason_ends_the_session_too() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    let (commands, mut events) = start(&session).await;
    server.revoke();
    let (answer, _) = tokio::sync::oneshot::channel();
    assert!(commands.send(ClientCommand::AskServers(answer)).is_ok());
    let over = tokio::time::timeout(Duration::from_secs(4), signed_out(&mut events)).await;
    assert_eq!(over.expect("still signed in"), Why::Revoked);
    assert!(folder.files().is_empty());
}

#[tokio::test]
async fn signing_out_closes_the_socket_and_a_failure_leaves_everything() {
    let (server, folder) = (Server::start().await, Folder::new());
    let session = server.sign_in(folder.keep()).await;
    let (commands, mut events) = start(&session).await;
    server.instead("POST /api/logout", Instead::Lose);
    // The server acted on it, but this side cannot know: it asks before it says so.
    assert!(commands.send(ClientCommand::SignOut).is_ok());
    let failed = |event: &ClientEvent| matches!(event, ClientEvent::SignOutFailed);
    until(&mut events, failed).await;
    assert_eq!(folder.files().len(), 1);

    assert!(commands.send(ClientCommand::SignOut).is_ok());
    assert_eq!(signed_out(&mut events).await, Why::ByMember);
    assert!(folder.files().is_empty());
    for _ in 0..100 {
        if server.sockets() == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the socket is still open");
}
