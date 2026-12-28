//! One signed-in Device: its cookies, its HTTP requests, and nothing written down.
//!
//! The app names the Installation in `Origin`, exactly as the Installation's own
//! page would, so the server's origin and cookie rules apply to it unchanged.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use parking_lot::Mutex;
use reqwest::{
    Client, Method, StatusCode,
    header::{COOKIE, HeaderMap, ORIGIN, SET_COOKIE},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use url::Url;

const ROTATED_HEADER: &str = "x-voxly-session-rotated";
/// Collecting is limited to ten a minute, so polling must stay under that.
const COLLECT_EVERY: Duration = Duration::from_secs(7);

/// Cookies by name. Holds the session token, so it never implements `Debug`.
#[derive(Default)]
struct Jar(BTreeMap<String, String>);

impl Jar {
    fn absorb(&mut self, headers: &HeaderMap) {
        for line in headers.get_all(SET_COOKIE) {
            let Ok(line) = line.to_str() else { continue };
            let mut parts = line.split(';').map(str::trim);
            let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
                continue;
            };
            let expired = value.is_empty()
                || parts.any(|part| {
                    let part = part.to_ascii_lowercase();
                    part == "max-age=0" || part.starts_with("expires=thu, 01 jan 1970")
                });
            if expired {
                self.0.remove(name);
            } else {
                self.0.insert(name.into(), value.into());
            }
        }
    }

    fn header(&self) -> String {
        self.0
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

#[derive(Clone)]
pub struct Session {
    base: Url,
    http: Client,
    jar: Arc<Mutex<Jar>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub is_afk: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub nickname: String,
}

pub struct LinkClaim {
    token: String,
    pub confirmation: String,
}

impl Session {
    /// HTTPS only, with loopback HTTP for development, as the current app requires.
    pub fn new(address: &str) -> Result<Self> {
        let address = address.trim();
        let address = if address.contains("://") {
            address.to_owned()
        } else {
            format!("https://{address}")
        };
        let base = Url::parse(&address).context("That address is not valid")?;
        let loopback = matches!(base.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        if base.scheme() != "https" && !(base.scheme() == "http" && loopback) {
            bail!("A Voxly address must use https");
        }
        if !base.username().is_empty() || base.password().is_some() {
            bail!("A Voxly address cannot contain a sign-in");
        }
        Ok(Self {
            base: Url::parse(&base.origin().ascii_serialization())?,
            http: Client::builder()
                .user_agent(user_agent())
                .timeout(Duration::from_secs(15))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            jar: Arc::default(),
        })
    }

    /// For the log and for messages people copy: a certificate error names the host.
    pub fn without_address(&self, text: &str) -> String {
        match self.base.host_str() {
            Some(host) => text.replace(host, "<server>"),
            None => text.into(),
        }
    }

    pub fn origin(&self) -> String {
        self.base.origin().ascii_serialization()
    }

    pub fn socket_url(&self) -> Url {
        let mut url = self.base.clone();
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme)
            .expect("http and ws are both special schemes");
        url.set_path("/socket.io/");
        url.set_query(Some("EIO=4&transport=websocket"));
        url
    }

    pub fn cookie_header(&self) -> String {
        self.jar.lock().header()
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(StatusCode, HeaderMap, Vec<u8>)> {
        let mut request = self
            .http
            .request(method, self.base.join(path)?)
            .header(ORIGIN, self.origin())
            .header(COOKIE, self.cookie_header());
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request.send().await.map_err(|error| error.without_url())?;
        let (status, headers) = (response.status(), response.headers().clone());
        self.jar.lock().absorb(&headers);
        let body = response
            .bytes()
            .await
            .map_err(|error| error.without_url())?;
        Ok((status, headers, body.to_vec()))
    }

    pub async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T> {
        let (status, headers, bytes) = self.send(method, path, body.as_ref()).await?;
        if headers.contains_key(ROTATED_HEADER) {
            // The browser client answers a rotation the same way (ADR-0033).
            let _ = self.send(Method::POST, "/api/session/confirm", None).await;
        }
        if !status.is_success() {
            // The status and the server's own code, never the body: it can hold a token.
            let code = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|value| value.get("error")?.as_str().map(str::to_owned))
                .unwrap_or_default();
            bail!("{path} answered {} {code}", status.as_u16());
        }
        serde_json::from_slice(&bytes)
            .with_context(|| format!("{path} answered with an unexpected shape"))
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.request(Method::GET, path, None).await
    }

    pub async fn post<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T> {
        self.request(Method::POST, path, Some(body)).await
    }

    /// Present a Link code from a signed-in Device; the member then approves there.
    pub async fn claim_link(&self, code: &str) -> Result<LinkClaim> {
        let answer: Value = self
            .post("/api/devices/links/claim", json!({ "code": code }))
            .await?;
        let field = |name: &str| {
            answer[name]
                .as_str()
                .map(str::to_owned)
                .context("The server's answer was incomplete")
        };
        Ok(LinkClaim {
            token: field("claimToken")?,
            confirmation: field("confirmation")?,
        })
    }

    /// Wait for the approval. The session arrives as a cookie, never in the body.
    pub async fn collect_link(&self, claim: LinkClaim) -> Result<User> {
        loop {
            let answer: Value = self
                .post(
                    "/api/devices/links/collect",
                    json!({ "claimToken": claim.token }),
                )
                .await?;
            match answer["status"].as_str() {
                Some("approved") => return Ok(serde_json::from_value(answer["user"].clone())?),
                Some("pending") => tokio::time::sleep(COLLECT_EVERY).await,
                Some("refused") => bail!("The other device refused this sign-in"),
                _ => bail!("That code has expired"),
            }
        }
    }

    pub async fn me(&self) -> Result<User> {
        #[derive(Deserialize)]
        struct Me {
            user: User,
        }
        Ok(self.get::<Me>("/api/me").await?.user)
    }

    pub async fn voice_rooms(&self) -> Result<Vec<Room>> {
        #[derive(Deserialize)]
        struct Rooms {
            rooms: Vec<Room>,
        }
        let mut rooms = self.get::<Rooms>("/api/rooms").await?.rooms;
        rooms.retain(|room| room.kind == "voice" && !room.is_afk);
        Ok(rooms)
    }
}

/// Generic on purpose: no version of the member's system, no name of the machine.
fn user_agent() -> &'static str {
    if cfg!(windows) {
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) VoxlyPreview/0"
    } else {
        "VoxlyPreview/0"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(lines: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for line in lines {
            headers.append(SET_COOKIE, line.parse().unwrap());
        }
        headers
    }

    #[test]
    fn a_rotated_cookie_replaces_and_an_expired_one_goes() {
        let mut jar = Jar::default();
        jar.absorb(&headers(&[
            "voxly_session=one; Path=/; HttpOnly",
            "voxly_session_ab=old; Path=/",
        ]));
        jar.absorb(&headers(&[
            "voxly_session=two; Path=/",
            "voxly_session_ab=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
        ]));
        assert_eq!(jar.header(), "voxly_session=two");
    }

    #[test]
    fn addresses_are_reduced_to_an_https_origin() {
        assert_eq!(
            Session::new("chat.example.test/app?x=1").unwrap().origin(),
            "https://chat.example.test"
        );
        assert_eq!(
            Session::new("https://chat.example.test")
                .unwrap()
                .socket_url()
                .as_str(),
            "wss://chat.example.test/socket.io/?EIO=4&transport=websocket"
        );
        assert!(Session::new("http://chat.example.test").is_err());
        assert!(Session::new("http://127.0.0.1:3000").is_ok());
        assert!(Session::new("https://me:secret@chat.example.test").is_err());
    }
}
