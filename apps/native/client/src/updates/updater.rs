//! Looks for a new version, fetches it quietly, and holds it until the member wants it.

use std::{fs, path::PathBuf, pin::pin, sync::Arc, time::Duration};

use anyhow::Result;
use parking_lot::Mutex;
use reqwest::{Client, Url, redirect::Policy};
use serde_json::Value;
use tokio::sync::{Notify, watch};
use voxly_platform::files;

use super::{MOST, Trouble, UpdateChannel, Version, Waiting, file_name, is_plain};
use crate::trust;

/// How long the service has to say what there is.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long a download may stand still, and how long it may take.
const STANDSTILL: Duration = Duration::from_secs(30);
const LONGEST: Duration = Duration::from_secs(30 * 60);
/// What the service says there is fits in here many times.
const MOST_SAID: u64 = 64 * 1024;

const HOUR: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Nobody has asked yet, or nobody answered.
    #[default]
    Idle,
    Checking,
    /// This is the newest version.
    Current,
    /// There is a newer one, and it is not here.
    Available,
    /// How much of it is here, when the service says how long it is.
    Downloading {
        percent: Option<u8>,
    },
    /// It is here, and genuine.
    Ready,
    Installing,
    /// Nobody can tell whether there is a newer one.
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub phase: Phase,
    /// The newer one.
    pub version: Option<Version>,
    pub trouble: Option<Trouble>,
    /// The member does not want this version now.
    pub put_off: bool,
    /// The program has looked by itself since it started, whatever came of it.
    pub looked: bool,
}

/// Who wants to know. A member is told that nothing answered. What the program does by
/// itself fails quietly and is tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Member,
    Itself,
}

#[derive(Clone)]
pub struct Updater(Arc<Inner>);

struct Inner {
    channel: UpdateChannel,
    current: Version,
    folder: PathBuf,
    http: Option<Client>,
    state: watch::Sender<State>,
    held: Mutex<Held>,
    stop: Notify,
}

#[derive(Default)]
struct Held {
    offer: Option<Offer>,
    /// The member does not want this one now.
    put_off: Option<Version>,
    /// How often in a row nothing answered.
    failures: u32,
}

/// What the service says there is. None of it is believed before the file is checked.
#[derive(Clone)]
struct Offer {
    version: Version,
    address: Url,
    signature: String,
}

impl Updater {
    /// Updates wait in `folder`. What is left there from earlier versions goes.
    pub fn new(channel: UpdateChannel, current: Version, folder: PathBuf) -> Self {
        let http = client(&channel);
        if let Err(error) = &http {
            log::warn!("updates cannot be fetched: {error}");
        }
        let updater = Self(Arc::new(Inner {
            channel,
            current,
            folder,
            http: http.ok(),
            state: watch::Sender::default(),
            held: Mutex::default(),
            stop: Notify::new(),
        }));
        updater.keep_only(|version| version > current);
        updater
    }

    pub fn state(&self) -> State {
        self.0.state.borrow().clone()
    }

    pub fn states(&self) -> watch::Receiver<State> {
        self.0.state.subscribe()
    }

    /// Looks now and after every pause, until it is dropped. `pace` is the pause as it is:
    /// only tests are in a hurry.
    pub async fn keep_looking(self, pace: impl Fn(Duration) -> Duration) {
        loop {
            self.look(Asked::Itself).await;
            tokio::time::sleep(pace(self.pause())).await;
        }
    }

    /// Until the program looks again by itself: soon after a failure, and then every hour.
    pub fn pause(&self) -> Duration {
        match self.0.held.lock().failures {
            1 => HOUR / 30,
            2 => HOUR / 6,
            _ => HOUR,
        }
    }

    /// Asks what there is, and fetches a newer version unless the member put it off.
    pub async fn look(&self, asked: Asked) {
        self.check(asked).await;
        let State { phase, put_off, .. } = self.state();
        if phase == Phase::Available && !put_off {
            self.fetch(asked).await;
        }
        self.0.state.send_modify(|state| state.looked = true);
    }

    /// Asks what there is, unless something is under way. What waits already goes on waiting
    /// while the program asks by itself, and the member can take it.
    pub async fn check(&self, asked: Asked) {
        let mut before = self.state();
        let quiet = asked == Asked::Itself && before.phase == Phase::Ready;
        if !quiet {
            let begun = self.begin(|state| {
                before = state.clone();
                let busy = matches!(
                    state.phase,
                    Phase::Checking | Phase::Downloading { .. } | Phase::Installing
                );
                state.phase = Phase::Checking;
                state.trouble = None;
                (!busy).then_some(())
            });
            if begun.is_none() {
                return;
            }
        }
        let offered = self.ask().await;
        if let Err(trouble) = &offered {
            self.count(asked, Some(trouble));
        }
        if quiet {
            let nothing_new = match &offered {
                Ok(offer) => offer.as_ref().map(|offer| offer.version) == before.version,
                Err(trouble) => *trouble == Trouble::Unreachable,
            };
            let still_waits = |state: &mut State| {
                let waits = state.phase == Phase::Ready;
                state.phase = Phase::Checking;
                waits.then_some(())
            };
            if offered.is_ok() {
                self.count(asked, None);
            }
            if nothing_new || self.begin(still_waits).is_none() {
                return;
            }
        }
        match offered {
            Ok(offer) => {
                let version = offer.as_ref().map(|offer| offer.version);
                // The service has the last word: a version that was taken back is not kept.
                self.keep_only(|waiting| Some(waiting) == version);
                self.0.held.lock().offer = offer;
                let phase = match version {
                    None => Phase::Current,
                    Some(version) if self.whole(version).await.is_ok() => Phase::Ready,
                    Some(_) => Phase::Available,
                };
                self.settle(phase, version, None);
                // What is still to be fetched can fail as before.
                if phase != Phase::Available || self.state().put_off {
                    self.count(asked, None);
                }
            }
            Err(Trouble::Unreachable) if asked == Asked::Itself => {
                self.settle(before.phase, before.version, before.trouble);
            }
            Err(trouble) => {
                let phase = match before.phase {
                    Phase::Available | Phase::Ready => before.phase,
                    _ => Phase::Failed,
                };
                self.settle(phase, before.version, Some(trouble));
            }
        }
    }

    /// Fetches the version that was found. It waits only once it is whole and genuine.
    pub async fn fetch(&self, asked: Asked) {
        let offer = self.0.held.lock().offer.clone();
        // It listens before anybody can see that there is something to stop.
        let mut stopped = pin!(self.0.stop.notified());
        stopped.as_mut().enable();
        let Some(offer) = self.begin(|state| {
            let offer = offer.filter(|offer| Some(offer.version) == state.version);
            let offer = offer.filter(|_| state.phase == Phase::Available)?;
            state.phase = Phase::Downloading { percent: None };
            state.trouble = None;
            Some(offer)
        }) else {
            return;
        };
        if asked == Asked::Member {
            self.0.held.lock().put_off = None;
        }
        let fetched = tokio::select! {
            fetched = self.download(&offer) => Some(fetched),
            () = stopped => None,
        };
        let kept = match fetched {
            Some(Ok(bytes)) => Some(self.keep(&offer, bytes).await),
            Some(Err(trouble)) => Some(Err(trouble)),
            None => None,
        };
        // It may have been put off while it was written down.
        let put_off = self.0.held.lock().put_off == Some(offer.version);
        let trouble = match kept {
            Some(Ok(())) if !put_off => {
                self.count(asked, None);
                return self.settle(Phase::Ready, Some(offer.version), None);
            }
            Some(Err(trouble)) if !put_off => Some(trouble),
            _ => None,
        };
        self.keep_only(|_| false);
        self.count(asked, trouble.as_ref());
        let is_quiet = asked == Asked::Itself && trouble == Some(Trouble::Unreachable);
        let trouble = trouble.filter(|_| !is_quiet);
        self.settle(Phase::Available, Some(offer.version), trouble);
    }

    /// The member does not want it now. The program does not fetch this version again by
    /// itself until it is started again.
    pub fn cancel(&self) {
        let State { phase, version, .. } = self.state();
        match phase {
            Phase::Downloading { .. } => {
                self.0.held.lock().put_off = version;
                self.0.stop.notify_waiters();
            }
            Phase::Ready => {
                self.0.held.lock().put_off = version;
                self.keep_only(|_| false);
                self.settle(Phase::Available, version, None);
            }
            _ => {}
        }
    }

    /// Hands over what waits, for the installer to be started. From here on nothing else
    /// happens until [`Self::not_installed`].
    pub async fn take(&self) -> Option<Waiting> {
        let version = self.begin(|state| {
            let version = state.version.filter(|_| state.phase == Phase::Ready)?;
            state.phase = Phase::Installing;
            state.trouble = None;
            Some(version)
        })?;
        match self.whole(version).await {
            Ok(waiting) => Some(waiting),
            Err(trouble) => {
                self.keep_only(|_| false);
                self.settle(Phase::Available, Some(version), Some(trouble));
                None
            }
        }
    }

    /// It is still this version that runs. `failed` when that is not what the member chose.
    pub fn not_installed(&self, failed: bool) {
        let State { phase, version, .. } = self.state();
        if phase == Phase::Installing {
            let trouble = failed.then_some(Trouble::NotInstalled);
            self.settle(Phase::Ready, version, trouble);
        }
    }

    /// Changes the state in one step, or leaves it when there is nothing to begin.
    fn begin<T>(&self, change: impl FnOnce(&mut State) -> Option<T>) -> Option<T> {
        let mut begun = None;
        self.0.state.send_if_modified(|state| {
            let mut next = state.clone();
            begun = change(&mut next);
            if begun.is_some() {
                *state = next;
            }
            begun.is_some()
        });
        begun
    }

    fn settle(&self, phase: Phase, version: Option<Version>, trouble: Option<Trouble>) {
        let put_off = version.is_some() && self.0.held.lock().put_off == version;
        self.0.state.send_modify(|state| {
            state.phase = phase;
            state.version = version;
            state.trouble = trouble;
            state.put_off = put_off;
        });
    }

    fn count(&self, asked: Asked, trouble: Option<&Trouble>) {
        if let Some(trouble) = trouble {
            log::warn!("no update: {trouble:?}");
        }
        let failures = &mut self.0.held.lock().failures;
        match (trouble, asked) {
            (Some(Trouble::Unreachable), Asked::Itself) => *failures = failures.saturating_add(1),
            (Some(Trouble::Unreachable), Asked::Member) => {}
            _ => *failures = 0,
        }
    }

    /// The newer version there is, or none.
    async fn ask(&self) -> Result<Option<Offer>, Trouble> {
        let Inner { channel, http, .. } = &*self.0;
        let http = http.as_ref().ok_or(Trouble::Unreachable)?;
        let request = http.get(channel.endpoint.clone()).timeout(PATIENCE);
        let said = self.receive(request, MOST_SAID, |_| {}).await?;
        let said: Value = serde_json::from_slice(&said).map_err(|_| Trouble::NotForThis)?;
        let version = said["version"].as_str().and_then(|text| text.parse().ok());
        let version: Version = version.ok_or(Trouble::NotForThis)?;
        if version <= self.0.current {
            return Ok(None);
        }
        let file = &said["platforms"]["windows-x86_64"];
        let address = file["url"].as_str().and_then(|text| text.parse().ok());
        let address = address.filter(|address| is_plain(address, channel.endpoint.scheme()));
        Ok(Some(Offer {
            version,
            address: address.ok_or(Trouble::NotForThis)?,
            signature: file["signature"].as_str().unwrap_or_default().to_owned(),
        }))
    }

    async fn download(&self, offer: &Offer) -> Result<Vec<u8>, Trouble> {
        let http = self.0.http.as_ref().ok_or(Trouble::Unreachable)?;
        let request = http.get(offer.address.clone()).timeout(LONGEST);
        let arrives = |percent| {
            self.0.state.send_if_modified(|state| {
                let phase = Phase::Downloading { percent };
                std::mem::replace(&mut state.phase, phase) != phase
            });
        };
        self.receive(request, MOST, arrives).await
    }

    /// An answer to its end. `arrives` hears how much of it is here, in percent.
    async fn receive(
        &self,
        request: reqwest::RequestBuilder,
        most: u64,
        arrives: impl Fn(Option<u8>),
    ) -> Result<Vec<u8>, Trouble> {
        let unreachable = |_: reqwest::Error| Trouble::Unreachable;
        let answer = request.send().await.map_err(unreachable)?;
        let mut answer = answer.error_for_status().map_err(unreachable)?;
        let length = answer.content_length().filter(|length| *length > 0);
        if length.is_some_and(|length| length > most) {
            return Err(Trouble::NotForThis);
        }
        let mut bytes = Vec::new();
        while let Some(part) = answer.chunk().await.map_err(unreachable)? {
            bytes.extend_from_slice(&part);
            let here = bytes.len() as u64;
            if here > most {
                return Err(Trouble::NotForThis);
            }
            arrives(length.map(|length| (here * 100 / length).min(100) as u8));
        }
        Ok(bytes)
    }

    fn waiting(&self, version: Version) -> Waiting {
        let file = self.0.folder.join(file_name(version));
        Waiting { version, file }
    }

    /// Writes it down only if it is genuine.
    async fn keep(&self, offer: &Offer, bytes: Vec<u8>) -> Result<(), Trouble> {
        let waiting = self.waiting(offer.version);
        let (inner, signature) = (self.0.clone(), offer.signature.clone());
        let keeping = tokio::task::spawn_blocking(move || {
            inner.channel.check(&bytes, &signature, waiting.version)?;
            let written = files::replace(&waiting.signature(), signature.as_bytes())
                .and_then(|()| files::replace(&waiting.file, &bytes));
            written.map_err(|error| {
                log::warn!("an update could not be saved: {error}");
                Trouble::NotInstalled
            })
        });
        keeping.await.unwrap_or(Err(Trouble::NotInstalled))
    }

    /// The version that waits, if every byte of it is still genuine.
    async fn whole(&self, version: Version) -> Result<Waiting, Trouble> {
        let (inner, waiting) = (self.0.clone(), self.waiting(version));
        let reading = tokio::task::spawn_blocking(move || {
            inner.channel.read_whole(&waiting)?;
            Ok(waiting)
        });
        reading.await.unwrap_or(Err(Trouble::NotGenuine))
    }

    /// Clears its folder of every other version and of what was never whole. A file that is
    /// still open stays until the next time.
    fn keep_only(&self, wanted: impl Fn(Version) -> bool) {
        let files = fs::read_dir(&self.0.folder).into_iter().flatten().flatten();
        for file in files {
            let name = file.file_name();
            let name = name.to_string_lossy();
            let Some(rest) = name.strip_prefix("voxly-preview-") else {
                continue;
            };
            let version = rest
                .split_once("-x64-setup.exe")
                .and_then(|(version, end)| {
                    let is_whole = end.is_empty() || end == ".sig";
                    version.parse().ok().filter(|_| is_whole)
                });
            if !version.is_some_and(&wanted) {
                let _ = fs::remove_file(file.path());
            }
        }
    }
}

/// Says nothing about the member or the computer, and keeps nothing it is told.
fn client(channel: &UpdateChannel) -> Result<Client> {
    let scheme = channel.endpoint.scheme().to_owned();
    let mut http = Client::builder()
        .tls_backend_preconfigured(trust::of_the_system()?)
        .connect_timeout(PATIENCE)
        .read_timeout(STANDSTILL)
        .referer(false)
        .redirect(Policy::custom(move |next| {
            // Where releases are published, a file has another address than its name.
            if next.previous().len() <= 5 && is_plain(next.url(), &scheme) {
                next.follow()
            } else {
                next.error("an unexpected address")
            }
        }));
    if channel.endpoint.scheme() == "http" {
        http = http.no_proxy();
    }
    Ok(http.build()?)
}
