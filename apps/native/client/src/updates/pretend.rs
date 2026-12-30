//! Somewhere for updates to come from, for tests. Its keys last as long as the test.

use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use minisign::{KeyPair, PublicKey, SecretKey};
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

use super::{UpdateChannel, Version, file_name};

/// Who signs. Nobody else has this key.
pub struct Signer {
    public: PublicKey,
    secret: SecretKey,
}

impl Signer {
    pub fn new() -> Self {
        let pair = KeyPair::generate_unencrypted_keypair().unwrap();
        Self {
            public: pair.pk,
            secret: pair.sk,
        }
    }

    /// As the release tool writes it, and as it is built into the program.
    pub fn key(&self) -> String {
        STANDARD.encode(self.public.to_box().unwrap().to_string())
    }

    /// With any words of the signer's own, which the signature covers too.
    pub fn sign(&self, bytes: &[u8], says: &str) -> String {
        let signed = minisign::sign(None, &self.secret, bytes, Some(says), None).unwrap();
        STANDARD.encode(signed.into_string())
    }

    /// What the release tool has it say.
    pub fn sign_as(&self, bytes: &[u8], version: Version) -> String {
        self.sign(bytes, &says(&file_name(version), &version.to_string()))
    }
}

impl Default for Signer {
    fn default() -> Self {
        Self::new()
    }
}

pub fn says(file: &str, version: &str) -> String {
    format!("timestamp:1798636763\tfile:{file}\tversion:{version}")
}

#[derive(Clone)]
pub enum Answer {
    Say(Vec<u8>),
    /// It says how long the whole is, and stops before that.
    CutShort(Vec<u8>),
    /// Without a length, and without its end.
    CutShortInParts(Vec<u8>),
    Claims(u64),
    Refuse,
    /// The beginning, and then nothing for as long as anybody waits.
    Stall(Vec<u8>),
}

#[derive(Default)]
struct Inside {
    answers: HashMap<String, Answer>,
    /// Every request, whole.
    heard: Vec<String>,
}

/// On this computer, and without encryption.
#[derive(Clone)]
pub struct Service {
    at: SocketAddr,
    inside: Arc<Mutex<Inside>>,
}

impl Service {
    pub async fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let at = listener.local_addr().unwrap();
        let inside = Arc::<Mutex<Inside>>::default();
        let shared = inside.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, shared.clone()));
            }
        });
        Self { at, inside }
    }

    /// A program that was built for this place and this signer.
    pub fn channel(&self, signer: &Signer) -> UpdateChannel {
        let endpoint = self.address("latest.json").parse().unwrap();
        UpdateChannel::pretend(endpoint, &signer.key())
    }

    pub fn address(&self, file: &str) -> String {
        format!("http://{}/{file}", self.at)
    }

    pub fn put(&self, file: &str, answer: Answer) {
        let path = format!("/{file}");
        self.inside.lock().answers.insert(path, answer);
    }

    pub fn offer(&self, manifest: &Value) {
        let text = manifest.to_string().into_bytes();
        self.put("latest.json", Answer::Say(text));
    }

    /// The manifest and the file, as a release has them.
    pub fn publish(&self, signer: &Signer, version: &str, bytes: &[u8]) {
        let version = version.parse().unwrap();
        self.offer(&self.manifest(version, &signer.sign_as(bytes, version)));
        self.put(&file_name(version), Answer::Say(bytes.to_vec()));
    }

    pub fn manifest(&self, version: Version, signature: &str) -> Value {
        json!({
            "version": version.to_string(),
            "platforms": {
                "windows-x86_64": {
                    "url": self.address(&file_name(version)),
                    "signature": signature,
                },
            },
        })
    }

    pub fn heard(&self) -> Vec<String> {
        self.inside.lock().heard.clone()
    }

    pub fn times_asked(&self, file: &str) -> usize {
        let line = format!("GET /{file} ");
        let heard = self.heard().into_iter();
        heard.filter(|request| request.starts_with(&line)).count()
    }
}

async fn answer(mut stream: TcpStream, inside: Arc<Mutex<Inside>>) {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        match stream.read_u8().await {
            Ok(byte) => request.push(byte),
            Err(_) => return,
        }
    }
    let request = String::from_utf8_lossy(&request).into_owned();
    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
    let answer = {
        let mut inside = inside.lock();
        inside.heard.push(request);
        inside.answers.get(&path).cloned()
    };
    let whole = |length: u64| {
        format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n")
    };
    let (head, body, stalls) = match answer.unwrap_or(Answer::Refuse) {
        Answer::Say(bytes) => (whole(bytes.len() as u64), bytes, false),
        Answer::CutShort(bytes) => (whole(bytes.len() as u64 + 100), bytes, false),
        Answer::CutShortInParts(bytes) => {
            let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
            let head = format!("{head}{:x}\r\n", bytes.len());
            (head, [bytes, b"\r\n".to_vec()].concat(), false)
        }
        Answer::Claims(length) => (whole(length), Vec::new(), false),
        Answer::Refuse => {
            let head = "HTTP/1.1 503 Unavailable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
            (head.to_owned(), Vec::new(), false)
        }
        Answer::Stall(bytes) => (whole(bytes.len() as u64 + 100), bytes, true),
    };
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(&body).await;
    let _ = stream.flush().await;
    if stalls {
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}
