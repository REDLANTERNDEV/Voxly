//! Signing in to servers that state another contract version, or none.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_tungstenite::{accept_async, tungstenite::Message};
use voxly_client::{Client, ClientEvent, session::Session};
use voxly_contract::version::Outdated;
use voxly_media::audio::Devices;

/// As much of a Voxly server as a sign-in and an empty account need.
struct Server {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
    config: Arc<Mutex<Value>>,
}

impl Server {
    async fn stating(config: Value) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            asked: Arc::default(),
            config: Arc::new(Mutex::new(config)),
        };
        let (asked, config) = (server.asked.clone(), server.config.clone());
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let config = config.lock().clone();
                tokio::spawn(answer(stream, asked.clone(), config));
            }
        });
        server
    }

    fn was_asked(&self, route: &str) -> bool {
        self.asked.lock().iter().any(|asked| asked == route)
    }
}

async fn answer(mut stream: TcpStream, asked: Arc<Mutex<Vec<String>>>, config: Value) {
    let mut seen = [0; 16];
    let read = stream.peek(&mut seen).await.unwrap();
    if seen[..read].starts_with(b"GET /socket.io/") {
        return socket(stream).await;
    }
    let mut request = Vec::new();
    let text = loop {
        let mut part = [0; 4096];
        let read = stream.read(&mut part).await.unwrap();
        if read == 0 {
            return;
        }
        request.extend_from_slice(&part[..read]);
        let text = String::from_utf8_lossy(&request).to_lowercase();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .map_or(0, |length| length.trim().parse().unwrap());
        if body.len() >= length {
            break text;
        }
    };
    let mut words = text.split(' ');
    let route = format!(
        "{} {}",
        words.next().unwrap().to_uppercase(),
        words.next().unwrap()
    );
    asked.lock().push(route.clone());
    let user = json!({ "id": "u", "nickname": "Deniz", "role": "member", "bannedAt": null });
    let (body, cookie) = match route.as_str() {
        "GET /api/config" => (config, ""),
        "POST /api/devices/links/claim" => (json!({ "claimToken": "t", "confirmation": "42" }), ""),
        "POST /api/devices/links/collect" => (
            json!({ "status": "approved", "user": user }),
            "Set-Cookie: voxly_session=s; Path=/; HttpOnly\r\n",
        ),
        "GET /api/me" if text.contains("cookie: voxly_session=s") => (json!({ "user": user }), ""),
        "GET /api/rooms" => (
            json!({ "rooms": [], "categories": [], "uncategorizedPosition": 0 }),
            "",
        ),
        other => panic!("nobody should ask for {other}"),
    };
    let body = body.to_string();
    let answer = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{cookie}Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(answer.as_bytes()).await.unwrap();
}

/// Lets anyone in, and then only listens.
async fn socket(stream: TcpStream) {
    let mut socket = accept_async(stream).await.unwrap();
    let open = r#"0{"sid":"a","pingInterval":25000,"pingTimeout":20000}"#;
    socket.send(Message::text(open)).await.unwrap();
    while let Some(Ok(message)) = socket.next().await {
        if message.to_text().is_ok_and(|text| text == "40") {
            let entered = Message::text(r#"40{"sid":"b"}"#);
            socket.send(entered).await.unwrap();
        }
    }
}

async fn refused_by(config: Value) -> (Option<Outdated>, Server) {
    let server = Server::stating(config).await;
    let session = Session::new(&server.address).unwrap();
    let error = session.claim("ABCD-EFGH").await.err().unwrap();
    (error.downcast_ref().copied(), server)
}

#[tokio::test]
async fn signs_in_to_a_server_that_states_no_contract_version() {
    let server = Server::stating(json!({ "turnstileSiteKey": null })).await;
    let session = Session::new(&server.address).unwrap();
    let claim = session.claim("ABCD-EFGH").await.unwrap();
    assert_eq!(claim.confirmation, "42");
    assert_eq!(session.collect(claim).await.unwrap().id, "u");
    assert_eq!(session.me().await.unwrap().nickname, "Deniz");
}

#[tokio::test]
async fn a_newer_contract_is_the_apps_to_catch_up_with_and_spends_no_link_code() {
    let (outdated, server) = refused_by(json!({ "contractVersion": 2 })).await;
    assert_eq!(outdated, Some(Outdated::App));
    assert!(server.was_asked("GET /api/config"));
    assert!(!server.was_asked("POST /api/devices/links/claim"));
}

#[tokio::test]
async fn an_older_contract_is_the_servers_to_catch_up_with() {
    let (outdated, server) = refused_by(json!({ "contractVersion": 0 })).await;
    assert_eq!(outdated, Some(Outdated::Server));
    assert!(!server.was_asked("POST /api/devices/links/claim"));
}

/// The same code runs after every reconnect.
#[tokio::test]
async fn a_server_that_was_updated_since_the_sign_in_is_noticed_on_connecting() {
    let server = Server::stating(json!({ "contractVersion": 1 })).await;
    let session = Session::new(&server.address).unwrap();
    let claim = session.claim("ABCD-EFGH").await.unwrap();
    let user = session.collect(claim).await.unwrap();
    *server.config.lock() = json!({ "contractVersion": 2 });
    let (_commands, mut events) = Client::start(session, user, Devices::Synthetic);
    let told = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            if let ClientEvent::Outdated(which) = events.recv().await.unwrap() {
                return which;
            }
        }
    });
    assert_eq!(told.await.unwrap(), Outdated::App);
    assert!(!server.was_asked("GET /api/rooms"));
}
