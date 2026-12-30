//! The microphone and the speakers of the computer: opened, followed when the member picks
//! others, and waited for when they are gone.
//!
//! One thread holds them, because opening one can take seconds and a stream may have to stay
//! where it was opened.

use std::{
    any::Any,
    fmt,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use parking_lot::Mutex;

use crate::audio::{MONO, RATE, STEREO, Shared};

mod system;

/// How long a device that did not open is left alone, unless something changes before.
const AGAIN: Duration = Duration::from_secs(10);

/// Where the sound of a call comes from and goes to.
#[derive(Clone, Default)]
pub enum Devices {
    /// The microphone and speakers the member chose for the computer.
    #[default]
    Default,
    /// A test tone in, and a clock instead of speakers.
    Synthetic,
    /// The same on a computer whose devices can be unplugged.
    Pretend(Pretend),
}

/// Why nobody hears the member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unheard {
    /// Windows keeps this app from it.
    Refused,
    Missing,
    /// It is there and does not start. Another app may be using it.
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Each request to open it is answered once, by this or the next.
    MicrophoneOpened,
    MicrophoneNotOpened(Unheard),
    /// It was lost, and is open again.
    MicrophoneBack,
    /// It was in use, and no other took its place.
    MicrophoneLost,
    /// Whether anything can be heard.
    Speakers(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Microphone,
    Speakers,
}

pub(crate) enum Request {
    Open,
    Close,
    /// That stream is over, and says so itself.
    Ended(End, u64),
    Quit,
}

/// What a stream is given. Only the newest of its end may use it, so that two are never
/// heard at once while one takes over from the other.
#[derive(Clone)]
pub(crate) struct Line {
    pub shared: Arc<Shared>,
    end: End,
    number: u64,
    requests: mpsc::Sender<Request>,
}

impl Line {
    pub fn is_current(&self) -> bool {
        self.shared.line(self.end) == self.number
    }

    pub fn ended(&self) {
        let _ = self.requests.send(Request::Ended(self.end, self.number));
    }
}

/// A computer with sound devices, or one that pretends.
pub(crate) trait Computer: Send + 'static {
    /// The device the member chose for the computer. `None` when there is none.
    fn chosen(&self, end: End) -> Option<String>;
    fn open(&self, line: Line) -> Result<Box<dyn Any>, Unheard>;
    /// How often to look whether the choice changed.
    fn every(&self) -> Duration;
}

#[derive(Default)]
struct Slot {
    wanted: bool,
    open: Option<(String, Box<dyn Any>)>,
    /// One that did not open, and when.
    tried: Option<(String, Instant)>,
}

struct Keeper<C> {
    computer: C,
    shared: Arc<Shared>,
    requests: mpsc::Sender<Request>,
    changed: Box<dyn Fn(Change) + Send>,
    microphone: Slot,
    speakers: Slot,
    numbers: u64,
}

pub(crate) fn keep(
    devices: Devices,
    shared: Arc<Shared>,
    changed: impl Fn(Change) + Send + 'static,
) -> Result<Handle> {
    match devices {
        Devices::Default => start(system::System, shared, changed),
        Devices::Synthetic => start(Pretend::default(), shared, changed),
        Devices::Pretend(pretend) => start(pretend, shared, changed),
    }
}

/// Dropping it closes the devices.
pub(crate) struct Handle(mpsc::Sender<Request>);

impl Handle {
    pub fn ask(&self, request: Request) {
        let _ = self.0.send(request);
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.ask(Request::Quit);
    }
}

fn start<C: Computer>(
    computer: C,
    shared: Arc<Shared>,
    changed: impl Fn(Change) + Send + 'static,
) -> Result<Handle> {
    let (requests, asked) = mpsc::channel();
    let answers = requests.clone();
    thread::Builder::new()
        .name("sound-devices".into())
        .spawn(move || {
            // Made here, because a stream may have to stay on this thread.
            let mut keeper = Keeper {
                computer,
                shared,
                requests: answers,
                changed: Box::new(changed),
                microphone: Slot::default(),
                speakers: Slot {
                    wanted: true,
                    ..Slot::default()
                },
                numbers: 0,
            };
            if keeper.look(End::Speakers) != Some(Ok(())) {
                (keeper.changed)(Change::Speakers(false));
            }
            let every = keeper.computer.every();
            let mut next = Instant::now() + every;
            loop {
                let wait = next.saturating_duration_since(Instant::now());
                match asked.recv_timeout(wait) {
                    Ok(Request::Quit) => return,
                    Ok(request) => keeper.request(request),
                    Err(_) => {
                        next = Instant::now() + every;
                        keeper.scan();
                    }
                }
            }
        })?;
    Ok(Handle(requests))
}

impl<C: Computer> Keeper<C> {
    fn slot(&mut self, end: End) -> &mut Slot {
        match end {
            End::Microphone => &mut self.microphone,
            End::Speakers => &mut self.speakers,
        }
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::Open => {
                let was_wanted = self.microphone.wanted;
                self.microphone.tried = None;
                let opened = match self.microphone.open {
                    Some(_) => Ok(()),
                    None => self.look(End::Microphone).unwrap_or(Err(Unheard::Missing)),
                };
                // Whoever pressed for it presses again. Only one that was lost is waited for.
                self.microphone.wanted = was_wanted || opened.is_ok();
                (self.changed)(match opened {
                    Ok(()) => Change::MicrophoneOpened,
                    Err(why) => Change::MicrophoneNotOpened(why),
                });
            }
            Request::Close => {
                self.microphone = Slot::default();
                self.shared.end_line(End::Microphone);
            }
            Request::Ended(end, number) if self.shared.line(end) == number => self.lost(end),
            Request::Ended(..) | Request::Quit => {}
        }
    }

    /// Another device that takes over at once is nothing to speak of.
    fn lost(&mut self, end: End) {
        self.shared.end_line(end);
        let slot = self.slot(end);
        slot.open = None;
        slot.tried = None;
        if self.look(end) != Some(Ok(())) {
            (self.changed)(match end {
                End::Speakers => Change::Speakers(false),
                End::Microphone => Change::MicrophoneLost,
            });
        }
    }

    fn scan(&mut self) {
        for end in [End::Microphone, End::Speakers] {
            let was_open = self.slot(end).open.is_some();
            if !self.slot(end).wanted {
                continue;
            }
            if was_open && self.computer.chosen(end).is_none() {
                self.lost(end);
            } else if self.look(end) == Some(Ok(())) && !was_open {
                (self.changed)(match end {
                    End::Speakers => Change::Speakers(true),
                    End::Microphone => Change::MicrophoneBack,
                });
            }
        }
    }

    /// Opens the device the member chose, if that is not the one in use. `None` when there
    /// was nothing to open.
    fn look(&mut self, end: End) -> Option<Result<(), Unheard>> {
        let Some(chosen) = self.computer.chosen(end) else {
            self.slot(end).tried = None;
            return None;
        };
        let slot = self.slot(end);
        let in_use = slot.open.as_ref().map(|(name, _)| name);
        let is_resting = slot
            .tried
            .as_ref()
            .is_some_and(|(name, at)| *name == chosen && at.elapsed() < AGAIN);
        if in_use == Some(&chosen) || is_resting {
            return None;
        }
        self.numbers += 1;
        let line = Line {
            shared: self.shared.clone(),
            end,
            number: self.numbers,
            requests: self.requests.clone(),
        };
        let number = line.number;
        let opened = self.computer.open(line);
        let shared = self.shared.clone();
        let slot = self.slot(end);
        Some(match opened {
            Ok(stream) => {
                // The one before stays until the new one runs.
                shared.begin_line(end, number);
                slot.tried = None;
                slot.open = Some((chosen, stream));
                Ok(())
            }
            Err(why) => {
                log::warn!("{end:?}: not opened: {why:?}");
                slot.tried = Some((chosen, Instant::now()));
                Err(why)
            }
        })
    }
}

/// What a computer that pretends has seen, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noted {
    MicrophoneOpened,
    MicrophoneClosed,
    /// Whether what the microphone hears goes out, from this instant on.
    Heard(bool),
}

struct Pretended {
    /// The first is the one the member chose.
    microphones: Vec<String>,
    speakers: Vec<String>,
    refusal: Option<Unheard>,
    lines: Vec<(String, Line)>,
    noted: Vec<Noted>,
}

/// Devices that a test plugs in and out. They sound like a tone that comes and goes.
#[derive(Clone)]
pub struct Pretend(Arc<Mutex<Pretended>>);

impl Default for Pretend {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Pretended {
            microphones: vec!["microphone".into()],
            speakers: vec!["speakers".into()],
            refusal: None,
            lines: Vec::new(),
            noted: Vec::new(),
        })))
    }
}

impl Pretend {
    /// The first is the one the member chose for the computer.
    pub fn set_microphones(&self, names: &[&str]) {
        let gone = {
            let mut pretended = self.0.lock();
            pretended.microphones = names.iter().map(|name| (*name).into()).collect();
            pretended.take_gone(End::Microphone)
        };
        gone.iter().for_each(Line::ended);
    }

    pub fn set_speakers(&self, names: &[&str]) {
        let gone = {
            let mut pretended = self.0.lock();
            pretended.speakers = names.iter().map(|name| (*name).into()).collect();
            pretended.take_gone(End::Speakers)
        };
        gone.iter().for_each(Line::ended);
    }

    /// From now on no microphone opens, for that reason.
    pub fn refuse(&self, why: Option<Unheard>) {
        self.0.lock().refusal = why;
    }

    pub fn noted(&self) -> Vec<Noted> {
        self.0.lock().noted.clone()
    }

    pub fn forget(&self) {
        self.0.lock().noted.clear();
    }

    pub(crate) fn note(&self, noted: Noted) {
        self.0.lock().noted.push(noted);
    }
}

impl Pretended {
    fn there(&self, end: End) -> &[String] {
        match end {
            End::Microphone => &self.microphones,
            End::Speakers => &self.speakers,
        }
    }

    /// The streams of devices that are no longer there.
    fn take_gone(&mut self, end: End) -> Vec<Line> {
        let there = self.there(end).to_vec();
        let gone = self
            .lines
            .extract_if(.., |(name, line)| line.end == end && !there.contains(name));
        gone.map(|(_, line)| line).collect()
    }
}

struct PretendStream {
    _alive: mpsc::Sender<()>,
    computer: Pretend,
    end: End,
}

impl Drop for PretendStream {
    fn drop(&mut self) {
        if self.end == End::Microphone {
            self.computer.note(Noted::MicrophoneClosed);
        }
    }
}

impl Computer for Pretend {
    fn chosen(&self, end: End) -> Option<String> {
        self.0.lock().there(end).first().cloned()
    }

    fn open(&self, line: Line) -> Result<Box<dyn Any>, Unheard> {
        let end = line.end;
        let mut pretended = self.0.lock();
        let name = pretended.there(end).first().cloned();
        let name = name.ok_or(Unheard::Missing)?;
        if let Some(why) = pretended.refusal.filter(|_| end == End::Microphone) {
            return Err(why);
        }
        let (alive, ended) = mpsc::channel();
        pretended.lines.push((name, line.clone()));
        if end == End::Microphone {
            pretended.noted.push(Noted::MicrophoneOpened);
        }
        drop(pretended);
        thread::spawn(move || pretend_stream(&line, &ended));
        Ok(Box::new(PretendStream {
            _alive: alive,
            computer: self.clone(),
            end,
        }))
    }

    fn every(&self) -> Duration {
        Duration::from_millis(20)
    }
}

/// A 300 Hz tone that comes and goes twice a second, past the processor and straight to the
/// call. Or a clock that plays to nobody.
fn pretend_stream(line: &Line, ended: &mpsc::Receiver<()>) {
    let started = Instant::now();
    for block in 0_u32.. {
        if !matches!(ended.try_recv(), Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        if line.is_current() {
            match line.end {
                End::Speakers => line.shared.play_block(&mut [0; STEREO]),
                End::Microphone => {
                    let mut samples = [0_i16; MONO];
                    for (index, sample) in samples.iter_mut().enumerate() {
                        let time = (block as usize * MONO + index) as f32 / RATE as f32;
                        let swell = (time * 2.0 * std::f32::consts::TAU).sin().max(0.0);
                        let tone = (time * 300.0 * std::f32::consts::TAU).sin();
                        *sample = (tone * swell * 9_000.0) as i16;
                    }
                    line.shared.send_microphone(&mut samples);
                }
            }
        }
        let next = started + Duration::from_millis(10) * (block + 1);
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

impl fmt::Debug for Devices {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Default => "Default",
            Self::Synthetic => "Synthetic",
            Self::Pretend(_) => "Pretend",
        })
    }
}
