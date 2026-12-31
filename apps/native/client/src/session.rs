//! One signed-in Device: its cookies and its HTTP requests.
//!
//! The app names the Installation in `Origin`, exactly as the Installation's own
//! page would, so the server's origin and cookie rules apply to it unchanged.
//!
//! The server replaces the session's token every quarter of an hour and has to learn
//! that the new one arrived (ADR-0033). A new token is written down before it is used,
//! and reported only later, so whatever a crash leaves behind still signs in.

use std::{
    sync::{Arc, Weak},
    time::Duration,
};

use anyhow::{Result, anyhow, bail};
use parking_lot::Mutex;
use reqwest::{
    Client, Method, StatusCode,
    header::{COOKIE, HeaderMap, ORIGIN, SET_COOKIE},
};
use rustls::ClientConfig;
use serde_json::Value;
use tokio::task::AbortHandle;
use url::Url;
use voxly_contract::{
    Refusal,
    people::PublicUser,
    requests::{
        AuthorizationSecret, CancelAuthorization, ClaimLink, ClaimToken, CollectAuthorization,
        CollectLink, ConfirmSession, DeviceSignInOutcome, GetConfig, GetHealth, GetInviteLaunch,
        GetMe, LaunchId, LinkCode, RequestAuthorization, Route, SignOut,
    },
    version::{Outdated, SPOKEN},
};

use crate::{
    address::Address,
    keep::{Cookies, Found, Keep, NotKept, Turn},
    link::OpenLink,
    trouble::{Answered, Trouble},
    trust,
};

const ROTATED_HEADER: &str = "x-voxly-session-rotated";
/// The server ignores a new token's return in its first five minutes. The browser
/// client waits as long.
const CONFIRM_AFTER: Duration = Duration::from_secs(5 * 60 + 10);
/// Collecting a Link code is limited to ten a minute, a browser sign-in to forty.
const COLLECT_LINK_EVERY: Duration = Duration::from_secs(7);
const COLLECT_LAUNCH_EVERY: Duration = Duration::from_millis(2500);
const PATIENCE: Duration = Duration::from_secs(15);
const OPENING_PATIENCE: Duration = Duration::from_secs(8);
const DISOWN_AGAIN: Duration = Duration::from_secs(1);
/// The server lets go of a sign-in long before. This is for one that never answers.
const APPROVAL_PATIENCE: Duration = Duration::from_secs(10 * 60);
const LARGEST_ANSWER: usize = 16 * 1024 * 1024;

/// Cookies by name. Holds the session token, so it never implements `Debug`.
#[derive(Clone, Default, PartialEq)]
struct Jar(Cookies);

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

    /// Without what a proxy in front of the server may have added.
    fn session(&self) -> Cookies {
        let ours = |name: &str| {
            let name = name.strip_prefix("__Host-").unwrap_or(name);
            name == "voxly_session" || name.starts_with("voxly_session_")
        };
        let cookies = self.0.iter().filter(|(name, _)| ours(name));
        cookies
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }
}

/// Why a member is signed out. Not said when nobody was signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Signed out on another Device, banned, or simply too old.
    Revoked,
    /// This copy of the session was replaced long ago.
    Reused,
    DeletionApproved,
    DeletedByOwner,
    ByMember,
    /// What was kept on this computer cannot be opened.
    Unreadable,
}

/// Whether the server still has this session.
pub enum Standing {
    SignedIn(PublicUser),
    Over(Why),
    /// Nobody could be asked. The session is as it was.
    Unknown(anyhow::Error),
}

/// What an address opens to.
pub enum Opened {
    SignedIn(Session, PublicUser),
    /// Ready for a sign-in.
    SignedOut {
        session: Session,
        /// Only when a kept session has just ended.
        why: Option<Why>,
        /// Whether a Link code can be typed into this app.
        codes: bool,
    },
}

struct Held {
    jar: Jar,
    /// From the first session cookie on.
    turn: Option<Turn>,
    /// What of this session is on disk, if anything.
    kept: Option<Cookies>,
    /// The Account's id, once the server has named it.
    whose: Option<String>,
    confirmation: Option<AbortHandle>,
    /// Late answers change nothing any more.
    over: Option<Why>,
    /// The member has not agreed to it yet, so it is nowhere but here.
    unasked: bool,
}

impl Held {
    fn nobody(unasked: bool) -> Self {
        Self {
            jar: Jar::default(),
            turn: None,
            kept: None,
            whose: None,
            confirmation: None,
            over: None,
            unasked,
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(confirmation) = self.confirmation.take() {
            confirmation.abort();
        }
    }
}

struct Inner {
    address: Address,
    http: Client,
    trust: Arc<ClientConfig>,
    keep: Arc<Keep>,
    held: Mutex<Held>,
    /// One question about the session's standing at a time.
    asking: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
pub struct Session(Arc<Inner>);

/// A sign-in the member did not start in this app, or the session it brought. It is on no
/// disk until they agree. Let go of before that, it ends on the server as well.
pub struct Unasked(Option<Session>, tokio::runtime::Handle);

impl Unasked {
    /// To sign in with, and for nothing else.
    pub fn session(&self) -> &Session {
        self.0.as_ref().expect("nobody has answered yet")
    }

    /// The member agreed. From here on it is like any other.
    pub fn accept(mut self) -> Session {
        let session = self.0.take().expect("nobody has answered yet");
        let mut held = session.0.held.lock();
        held.unasked = false;
        let cookies = held.jar.session();
        if !cookies.is_empty() {
            session.store(&mut held, cookies);
        }
        drop(held);
        session
    }

    /// Returns when the server knows, or cannot be told.
    pub async fn refuse(mut self) {
        if let Some(session) = self.0.take() {
            session.disown().await;
        }
    }
}

impl Drop for Unasked {
    fn drop(&mut self) {
        if let Some(session) = self.0.take() {
            self.1.spawn(async move { session.disown().await });
        }
    }
}

/// A sign-in that waits to be approved elsewhere. Holds a secret, so no `Debug`.
/// Dropped before its end, it tells the browser that nobody waits any more.
pub struct Claim {
    proof: Proof,
    pub confirmation: String,
    session: Session,
    runtime: tokio::runtime::Handle,
}

/// What collects the session once the other side approved.
enum Proof {
    Code(ClaimToken),
    Launch(String, AuthorizationSecret),
    Finished,
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Proof::Launch(id, secret) = std::mem::replace(&mut self.proof, Proof::Finished) {
            let session = self.session.clone();
            self.runtime.spawn(async move {
                let _ = session.ask_about::<CancelAuthorization>(&id, &secret).await;
            });
        }
    }
}

impl Session {
    /// Nobody is signed in, and a sign-in lasts until the program ends.
    pub fn new(address: &str) -> Result<Self> {
        Self::fresh(Address::typed(address)?, Keep::nowhere())
    }

    /// Nobody is signed in. A sign-in is kept in `keep`.
    pub fn fresh(address: Address, keep: Arc<Keep>) -> Result<Self> {
        Self::trusting(trust::of_the_system()?, address, keep)
    }

    pub(crate) fn trusting(trust: ClientConfig, address: Address, keep: Arc<Keep>) -> Result<Self> {
        let mut http = Client::builder()
            .tls_backend_preconfigured(trust.clone())
            .user_agent(user_agent())
            .timeout(PATIENCE)
            .redirect(reqwest::redirect::Policy::none());
        if address.url().scheme() == "http" {
            // Unencrypted, it must not leave this computer by way of a proxy.
            http = http.no_proxy();
        }
        let http = http.build()?;
        Ok(Self(Arc::new(Inner {
            address,
            http,
            trust: Arc::new(trust),
            keep,
            held: Mutex::new(Held::nobody(false)),
            asking: tokio::sync::Mutex::default(),
        })))
    }

    /// Another one at the same address, for a sign-in the member did not start.
    pub fn unasked(&self) -> Unasked {
        let Inner {
            address,
            http,
            trust,
            keep,
            ..
        } = &*self.0;
        let session = Self(Arc::new(Inner {
            address: address.clone(),
            http: http.clone(),
            trust: trust.clone(),
            keep: keep.clone(),
            held: Mutex::new(Held::nobody(true)),
            asking: tokio::sync::Mutex::default(),
        }));
        Unasked(Some(session), tokio::runtime::Handle::current())
    }

    /// Goes to an address as a member does: is it Voxly, does it speak this app's
    /// version, and is somebody signed in already. An error clears nothing.
    pub async fn open(address: Address, keep: Arc<Keep>) -> Result<Opened> {
        let session = Self::fresh(address, keep)?;
        let asking = async {
            let codes = session.takes_codes().await?;
            session.ask::<GetHealth>(&()).await?;
            anyhow::Ok(codes)
        };
        let codes = tokio::time::timeout(OPENING_PATIENCE, asking)
            .await
            .map_err(|_| Trouble::Unreachable)?
            .map_err(|error| match Trouble::of(&error) {
                Trouble::Outdated(which) => Trouble::Outdated(which),
                // An answer in another shape is another program's.
                _ => {
                    log::info!("{}", session.without_address(&format!("{error:#}")));
                    Trouble::Unreachable
                }
            })?;
        let signed_out = |session, why| Opened::SignedOut {
            session,
            why,
            codes,
        };
        let (address, keep) = (&session.0.address, &session.0.keep);
        let mut found = keep.read(address);
        for _ in 0..10 {
            if !matches!(found, Found::Busy) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            found = keep.read(address);
        }
        match found {
            Found::Busy => bail!("The saved session cannot be read right now"),
            Found::Nothing => return Ok(signed_out(session, None)),
            Found::Unreadable => return Ok(signed_out(session, Some(Why::Unreadable))),
            Found::Session(cookies) => {
                let turn = keep.begin(address);
                let mut held = session.0.held.lock();
                held.kept = Some(cookies.clone());
                held.jar = Jar(cookies);
                held.turn = Some(turn);
            }
        }
        match session.standing().await {
            Standing::SignedIn(user) => Ok(Opened::SignedIn(session, user)),
            Standing::Over(why) => {
                let (address, keep) = (session.0.address.clone(), session.0.keep.clone());
                Ok(signed_out(Self::fresh(address, keep)?, Some(why)))
            }
            Standing::Unknown(error) => Err(error),
        }
    }

    pub fn address(&self) -> &Address {
        &self.0.address
    }

    /// For the log and for messages people copy: a certificate error names the host.
    pub fn without_address(&self, text: &str) -> String {
        match self.0.address.url().host_str() {
            Some(host) => text.replace(host, "<server>"),
            None => text.into(),
        }
    }

    pub fn origin(&self) -> String {
        self.0.address.origin()
    }

    pub fn socket_url(&self) -> Url {
        let mut url = self.0.address.url().clone();
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme)
            .expect("http and ws are both special schemes");
        url.set_path("/socket.io/");
        url.set_query(Some("EIO=4&transport=websocket"));
        url
    }

    /// For the live connection, which has to accept what HTTP does.
    pub(crate) fn trust(&self) -> Arc<ClientConfig> {
        self.0.trust.clone()
    }

    pub fn cookie_header(&self) -> String {
        self.0.held.lock().jar.header()
    }

    /// Whether the member is still signed in after closing the program.
    pub fn is_kept(&self) -> bool {
        self.0.held.lock().kept.is_some()
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(StatusCode, Vec<u8>)> {
        let mut request = self
            .0
            .http
            .request(method, self.0.address.url().join(path)?)
            .header(ORIGIN, self.origin())
            .header(COOKIE, self.cookie_header());
        if let Some(body) = body {
            request = request.json(body);
        }
        let mut response = request.send().await.map_err(reqwest::Error::without_url)?;
        let status = response.status();
        // A refusal is asked about again before anything goes, its cookies included.
        if status != StatusCode::UNAUTHORIZED {
            self.adopt(response.headers());
        }
        let mut body = Vec::new();
        while let Some(part) = response
            .chunk()
            .await
            .map_err(reqwest::Error::without_url)?
        {
            if body.len() + part.len() > LARGEST_ANSWER {
                bail!("The server's answer is too long");
            }
            body.extend_from_slice(&part);
        }
        Ok((status, body))
    }

    /// Takes over the cookies of an answer. A new token is on disk before it is used:
    /// from its first use on, the server may count its predecessor as gone.
    fn adopt(&self, headers: &HeaderMap) {
        let mut held = self.0.held.lock();
        if held.over.is_some() {
            return;
        }
        let mut next = held.jar.clone();
        next.absorb(headers);
        let session = next.session();
        let is_new = session != held.jar.session() && !session.is_empty();
        if is_new && !held.unasked && !self.store(&mut held, session) {
            return;
        }
        held.jar = next;
        if headers.contains_key(ROTATED_HEADER) {
            self.confirm_later(&mut held);
        }
    }

    /// Whether the token can be used from now on, on disk or not.
    fn store(&self, held: &mut Held, session: Cookies) -> bool {
        let Inner { address, keep, .. } = &*self.0;
        let turn = *held.turn.get_or_insert_with(|| keep.begin(address));
        match keep.write(address, turn, &session) {
            Ok(()) => held.kept = Some(session),
            // Written by nobody, a new token must not make the kept one worthless.
            // The server sends another when the kept one comes back.
            Err(NotKept::Failed(why)) if held.kept.is_some() => {
                log::warn!("a new session token was {why}, so the old one stays");
                return false;
            }
            Err(NotKept::Failed(why)) => log::warn!("the session was {why}"),
            Err(NotKept::Nowhere) => {}
            Err(NotKept::Superseded) => held.kept = None,
        }
        true
    }

    /// Tells the server that the new token arrived, once it will believe it. Until then
    /// the old one still signs in. A newer token starts the wait again.
    fn confirm_later(&self, held: &mut Held) {
        let session = Arc::downgrade(&self.0);
        let long_enough = tokio::time::sleep(CONFIRM_AFTER);
        let waiting = tokio::spawn(async move {
            long_enough.await;
            if let Some(session) = Weak::upgrade(&session).map(Self) {
                // Lost, the next request says the same.
                let _ = session.ask::<ConfirmSession>(&()).await;
            }
        });
        if let Some(earlier) = held.confirmation.replace(waiting.abort_handle()) {
            earlier.abort();
        }
    }

    /// Asks for a route that names nothing in its path.
    pub async fn ask<R: Route>(&self, body: &R::Body) -> Result<R::Answer> {
        self.ask_about::<R>("", body).await
    }

    /// `id` goes where the route's path has `:id`. An error names the path without it.
    pub(crate) async fn ask_about<R: Route>(&self, id: &str, body: &R::Body) -> Result<R::Answer> {
        self.ask_about_member::<R>(id, "", body).await
    }

    /// The same for somebody in a Server: `member` goes where the path has `:member`.
    pub(crate) async fn ask_about_member<R: Route>(
        &self,
        id: &str,
        member: &str,
        body: &R::Body,
    ) -> Result<R::Answer> {
        let method = Method::from_bytes(R::METHOD.as_bytes())?;
        let body = Some(serde_json::to_value(body)?).filter(|body| !body.is_null());
        let path = R::PATH.replace(":id", id).replace(":member", member);
        let (status, bytes) = self.send(method, &path, body.as_ref()).await?;
        if !status.is_success() {
            // The status and the server's own code, never the body: it can hold a token.
            let code = serde_json::from_slice::<Refusal<String>>(&bytes)
                .map(|refusal| refusal.error)
                .unwrap_or_default();
            return Err(Answered {
                path: R::PATH,
                status: status.as_u16(),
                code,
            }
            .into());
        }
        // Without the parser's words, which can quote what was in it.
        let bytes = if bytes.is_empty() {
            b"null"
        } else {
            &bytes[..]
        };
        serde_json::from_slice(bytes)
            .map_err(|_| anyhow!("{} answered with an unexpected shape", R::PATH))
    }

    /// Asks whether the server still has this session, and ends it here when it does
    /// not. One refusal may be an accident, so it takes two in a row to the same token.
    pub async fn standing(&self) -> Standing {
        let _one_at_a_time = self.0.asking.lock().await;
        let mut refusals = 0;
        let mut looked = false;
        loop {
            if let Some(why) = self.0.held.lock().over {
                return Standing::Over(why);
            }
            let presented = self.cookie_header();
            let error = match self.me().await {
                Ok(user) if self.is_whose(&user) => return Standing::SignedIn(user),
                Ok(_) => {
                    // Another copy of this program has signed somebody else in.
                    self.let_go(Why::Revoked);
                    return Standing::Over(Why::Revoked);
                }
                Err(error) => error,
            };
            let Some(why) = refused(&error) else {
                return Standing::Unknown(error);
            };
            // Another request brought a newer token meanwhile, so that was about an old one.
            if self.cookie_header() != presented {
                refusals = 0;
                continue;
            }
            refusals += 1;
            if refusals < 2 {
                continue;
            }
            // A second copy of this program may have replaced the token on disk.
            match self.take_kept() {
                Found::Session(_) if !looked => {
                    looked = true;
                    refusals = 0;
                    continue;
                }
                Found::Busy => return Standing::Unknown(error),
                _ => {}
            }
            self.end(why);
            return Standing::Over(why);
        }
    }

    /// Whether this session is that member's. The first one to be named is.
    fn is_whose(&self, user: &PublicUser) -> bool {
        let mut held = self.0.held.lock();
        *held.whose.get_or_insert_with(|| user.id.clone()) == user.id
    }

    /// Takes another token than this one from the disk, if there is one.
    fn take_kept(&self) -> Found {
        let mut held = self.0.held.lock();
        let Inner { address, keep, .. } = &*self.0;
        // What a newer sign-in put there belongs to that one.
        if held.kept.is_none() || !held.turn.is_some_and(|turn| keep.is_newest(address, turn)) {
            return Found::Nothing;
        }
        match keep.read(address) {
            Found::Session(cookies) if held.kept.as_ref() == Some(&cookies) => Found::Nothing,
            Found::Session(cookies) => {
                held.kept = Some(cookies.clone());
                held.jar = Jar(cookies.clone());
                Found::Session(cookies)
            }
            other => other,
        }
    }

    /// The server has ended this session: nothing of it stays here.
    pub fn end(&self, why: Why) {
        if let Some((turn, kept)) = self.let_go(why) {
            self.0.keep.forget(&self.0.address, turn, &kept);
        }
    }

    /// Ends it in this program only, and says what is still on disk.
    fn let_go(&self, why: Why) -> Option<(Turn, Cookies)> {
        let mut held = self.0.held.lock();
        held.over = Some(why);
        held.jar = Jar::default();
        if let Some(confirmation) = held.confirmation.take() {
            confirmation.abort();
        }
        held.turn.zip(held.kept.take())
    }

    /// Ends the session on the server, and then here. When the server cannot be asked,
    /// the member is still signed in: only the server can end a session.
    ///
    /// It says yes to a token it no longer accepts too, and ends nothing. So this makes
    /// sure of the token first, and looks for one that another copy of this program left.
    pub async fn sign_out(&self) -> Result<()> {
        loop {
            match self.standing().await {
                Standing::SignedIn(_) => self.ask::<SignOut>(&()).await?,
                Standing::Over(_) => return Ok(()),
                Standing::Unknown(error) => return Err(error),
            }
            if !matches!(self.take_kept(), Found::Session(_)) {
                self.end(Why::ByMember);
                return Ok(());
            }
        }
    }

    /// Ends a session that was never used, as well as that goes. Nothing of it is here.
    async fn disown(&self) {
        let has_one = !self.0.held.lock().jar.session().is_empty();
        for again in [Some(DISOWN_AGAIN), Some(DISOWN_AGAIN), None] {
            if !has_one {
                break;
            }
            let Err(error) = self.ask::<SignOut>(&()).await else {
                break;
            };
            match again {
                Some(pause) if Trouble::of(&error).may_pass() => tokio::time::sleep(pause).await,
                _ => {
                    log::warn!("a refused sign-in could not be ended on the server");
                    break;
                }
            }
        }
        self.let_go(Why::ByMember);
    }

    /// Fails with an [`Outdated`] when this app and the server cannot work together.
    /// Anything asked before this may already have changed its meaning.
    pub async fn check_version(&self) -> Result<()> {
        self.takes_codes().await.map(|_| ())
    }

    /// Checks the version, and says whether a Link code can be typed into this app: the
    /// server may ask for Turnstile, which only a browser can answer.
    pub async fn takes_codes(&self) -> Result<bool> {
        let stated = self.ask::<GetConfig>(&()).await?;
        match Outdated::between(&SPOKEN, stated.contract_version) {
            Some(outdated) => Err(outdated.into()),
            None => Ok(stated.turnstile.is_none()),
        }
    }

    /// Present a Link code from a signed-in Device, or the `voxly:` link a signed-in
    /// browser opens. The member then approves there.
    pub async fn claim(&self, code: &str) -> Result<Claim> {
        let code = code.trim();
        // Any page can open a link, so the server is asked nothing for one that is not meant.
        let launch_id = code
            .starts_with("voxly:")
            .then(|| self.launch_in(code))
            .transpose()?;
        // A Link code works once, so it is not spent on a server that cannot be used.
        self.check_version().await?;
        let (proof, confirmation) = if let Some(launch_id) = launch_id {
            let launch = LaunchId { launch_id };
            let answer = match self.ask::<RequestAuthorization>(&launch).await {
                Err(error) if is_reason(&error, "authorization_invalid") => {
                    let is_invite = self.is_invite(&launch.launch_id).await?;
                    return Err(if is_invite {
                        Trouble::OpenLinkInvite.into()
                    } else {
                        Trouble::OpenLinkUsed.into()
                    });
                }
                answer => answer?,
            };
            let secret = AuthorizationSecret {
                secret: answer.secret,
            };
            (Proof::Launch(answer.id, secret), answer.confirmation)
        } else {
            let answer = self
                .ask::<ClaimLink>(&LinkCode { code: code.into() })
                .await
                .map_err(|error| when(error, "turnstile_failed", Trouble::NeedsBrowser))
                .map_err(|error| when(error, "link_invalid", Trouble::CodeInvalid))?;
            let token = ClaimToken {
                claim_token: answer.claim_token,
            };
            (Proof::Code(token), answer.confirmation)
        };
        Ok(Claim {
            proof,
            confirmation,
            session: self.clone(),
            runtime: tokio::runtime::Handle::current(),
        })
    }

    /// Whether a link with that `launch` carries an Invite. It looks like one that signs
    /// somebody in, and this app cannot join with one yet. An error when nobody could say.
    pub async fn is_invite(&self, launch: &str) -> Result<bool> {
        match self.ask_about::<GetInviteLaunch>(launch, &()).await {
            Ok(_) => Ok(true),
            Err(error) if Trouble::of(&error).may_pass() => Err(error),
            Err(_) => Ok(false),
        }
    }

    /// Such a link only counts for the address the member chose. It carries no
    /// authority: the approval belongs to the browser.
    fn launch_in(&self, link: &str) -> Result<String, Trouble> {
        let link = OpenLink::read(link).ok_or(Trouble::OpenLinkInvalid)?;
        if link.address != self.0.address {
            return Err(Trouble::OpenLinkElsewhere);
        }
        link.launch.ok_or(Trouble::OpenLinkInvalid)
    }

    /// Wait for the approval. The session arrives as a cookie, never in the body. A lost
    /// connection must not cost the member what they are about to approve.
    pub async fn collect(&self, mut claim: Claim) -> Result<PublicUser> {
        let end = tokio::time::Instant::now() + APPROVAL_PATIENCE;
        loop {
            let (outcome, every) = match &claim.proof {
                Proof::Code(token) => (self.ask::<CollectLink>(token).await, COLLECT_LINK_EVERY),
                Proof::Launch(id, secret) => (
                    self.ask_about::<CollectAuthorization>(id, secret).await,
                    COLLECT_LAUNCH_EVERY,
                ),
                Proof::Finished => return Err(Trouble::Expired.into()),
            };
            let outcome = outcome
                .map_err(|error| when(error, "link_invalid", Trouble::Expired))
                .map_err(|error| when(error, "authorization_invalid", Trouble::Expired));
            let outcome = match outcome {
                Err(error)
                    if tokio::time::Instant::now() < end && Trouble::of(&error).may_pass() =>
                {
                    DeviceSignInOutcome::Pending
                }
                outcome => outcome?,
            };
            if !matches!(outcome, DeviceSignInOutcome::Pending) {
                claim.proof = Proof::Finished;
            }
            match outcome {
                DeviceSignInOutcome::Approved { user } => {
                    self.is_whose(&user);
                    return Ok(user);
                }
                DeviceSignInOutcome::Pending => tokio::time::sleep(every).await,
                DeviceSignInOutcome::Refused => return Err(Trouble::Refused.into()),
                DeviceSignInOutcome::Expired => return Err(Trouble::Expired.into()),
            }
        }
    }

    pub async fn me(&self) -> Result<PublicUser> {
        Ok(self.ask::<GetMe>(&()).await?.user)
    }
}

/// Whether Voxly itself refused the session. A proxy's own 401 has none of these words.
pub(crate) fn refused(error: &anyhow::Error) -> Option<Why> {
    let answered = error.downcast_ref::<Answered>()?;
    match (answered.status, answered.code.as_str()) {
        (401, "session_reused") => Some(Why::Reused),
        (401, "unauthorized") => Some(Why::Revoked),
        _ => None,
    }
}

/// Whether the server knows this member and still keeps what was asked from them.
pub(crate) fn is_forbidden(error: &anyhow::Error) -> bool {
    let answered = error.downcast_ref::<Answered>();
    answered.is_some_and(|answered| matches!(answered.status, 403 | 404))
}

/// Whether that is what the server gave as its reason.
pub(crate) fn is_reason(error: &anyhow::Error, code: &str) -> bool {
    let answered = error.downcast_ref::<Answered>();
    answered.is_some_and(|answered| answered.code == code)
}

fn when(error: anyhow::Error, code: &str, trouble: Trouble) -> anyhow::Error {
    if is_reason(&error, code) {
        trouble.into()
    } else {
        error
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
    fn a_browser_link_counts_only_for_the_typed_address() {
        let session = Session::new("chat.example.com").unwrap();
        let id = "0b0e7a52-6c1f-4f0e-9d0a-3f6b0c1d2e3f";
        let good = format!("voxly://open/?origin=https%3A%2F%2Fchat.example.com&launch={id}");
        assert_eq!(session.launch_in(&good).unwrap(), id);
        for bad in [
            good.replace("chat.", "other."),
            good.replace("voxly:", "https:"),
            good.replace(id, "../../me"),
            "voxly://open?origin=https%3A%2F%2Fchat.example.com".into(),
        ] {
            assert!(session.launch_in(&bad).is_err(), "{bad}");
        }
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
