//! The microphone and the speakers of the computer: opened, followed when the member picks
//! others, and waited for when they are gone.
//!
//! One thread holds them, because opening one can take seconds and a stream may have to stay
//! where it was opened.

use std::{
    any::Any,
    collections::HashMap,
    fmt, mem,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use parking_lot::Mutex;

use crate::{
    audio::{MONO, RATE, STEREO, Shared},
    microphone::JOIN,
};

mod system;

/// How long a device that did not open is left alone, unless something changes before.
const AGAIN: Duration = Duration::from_secs(10);
/// How long speakers go on after others took over. What fades is already on its way to them.
const FADE: Duration = Duration::from_millis(60);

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

#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// Whether the one that was picked opened. Said when it did not, and the one before is
    /// still in use, and once it does after all.
    Picked(End, bool),
    /// Answers `Request::List`.
    Listed(There),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Microphone,
    Speakers,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// The same whenever it is plugged in.
    pub id: String,
    pub name: String,
}

/// The devices this computer has now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct There {
    pub microphones: Vec<Device>,
    pub speakers: Vec<Device>,
}

/// The devices the member picked in Voxly. Without one, it is the computer's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    pub microphone: Option<String>,
    pub speakers: Option<String>,
}

pub(crate) enum Request {
    Open,
    Close,
    Pick(End, Option<String>),
    List(bool),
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

    /// What the microphone heard. Of one that is no longer used, nothing goes out.
    pub fn record(&self, block: &mut [i16; MONO]) {
        self.shared.record_block(block, self.number);
    }

    pub fn ended(&self) {
        let _ = self.requests.send(Request::Ended(self.end, self.number));
    }
}

/// What speakers are to play, in blocks. They begin and end without a click.
#[derive(Default)]
pub(crate) struct Outlet {
    /// From 0, which is silent, to 1.
    open: f32,
    last: [f32; 2],
}

impl Outlet {
    pub fn play(&mut self, line: &Line, block: &mut [i16; STEREO]) {
        let step = 1.0 / JOIN as f32;
        if line.is_current() {
            line.shared.play_block(block);
            if self.open < 1.0 {
                for pair in block.as_chunks_mut::<2>().0 {
                    self.open = (self.open + step).min(1.0);
                    *pair = pair.map(|sample| (f32::from(sample) * self.open) as i16);
                }
            }
            self.last = [block[STEREO - 2], block[STEREO - 1]].map(f32::from);
        } else {
            // The next sound is for the others already, so the last sample fades.
            for pair in block.as_chunks_mut::<2>().0 {
                self.open = (self.open - step).max(0.0);
                *pair = self.last.map(|sample| (sample * self.open) as i16);
            }
        }
    }
}

/// A computer with sound devices, or one that pretends.
pub(crate) trait Computer: Send + 'static {
    /// The device the member chose for the computer. `None` when there is none.
    fn chosen(&self, end: End) -> Option<String>;
    fn is_there(&self, end: End, id: &str) -> bool;
    fn all(&self, end: End) -> Vec<Device>;
    fn open(&self, line: Line, id: &str) -> Result<Box<dyn Any>, Unheard>;
    /// How often to look whether the choice changed.
    fn every(&self) -> Duration;
}

#[derive(Default)]
struct Slot {
    wanted: bool,
    picked: Option<String>,
    open: Option<(String, Box<dyn Any>)>,
    /// One that did not open, and when.
    tried: Option<(String, Instant)>,
    /// The picked one was said not to have opened.
    is_refused: bool,
}

struct Keeper<C> {
    computer: C,
    shared: Arc<Shared>,
    requests: mpsc::Sender<Request>,
    changed: Box<dyn Fn(Change) + Send>,
    microphone: Slot,
    speakers: Slot,
    /// What was said last, while somebody wants to know.
    listed: Option<There>,
    numbers: u64,
}

pub(crate) fn keep(
    devices: Devices,
    picked: Picked,
    shared: Arc<Shared>,
    changed: impl Fn(Change) + Send + 'static,
) -> Result<Handle> {
    match devices {
        Devices::Default => start(system::System, picked, shared, changed),
        Devices::Synthetic => start(Pretend::default(), picked, shared, changed),
        Devices::Pretend(pretend) => start(pretend, picked, shared, changed),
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
    picked: Picked,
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
                microphone: Slot {
                    picked: picked.microphone,
                    ..Slot::default()
                },
                speakers: Slot {
                    wanted: true,
                    picked: picked.speakers,
                    ..Slot::default()
                },
                listed: None,
                numbers: 0,
            };
            keeper.look(End::Speakers);
            if keeper.speakers.open.is_none() {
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
                self.shared.end_line(End::Microphone);
                self.microphone = Slot {
                    picked: self.microphone.picked.take(),
                    ..Slot::default()
                };
            }
            Request::Pick(end, device) => self.pick(end, device),
            Request::List(on) => {
                self.listed = on.then(There::default);
                if on {
                    let there = self.there();
                    self.listed = Some(there.clone());
                    (self.changed)(Change::Listed(there));
                }
            }
            Request::Ended(end, number) if self.shared.line(end) == number => self.lost(end),
            Request::Ended(..) | Request::Quit => {}
        }
    }

    fn there(&self) -> There {
        There {
            microphones: self.computer.all(End::Microphone),
            speakers: self.computer.all(End::Speakers),
        }
    }

    /// The device to use now. Whoever picked a microphone is not heard through another one
    /// while theirs is away. What they hear goes to the computer's own speakers meanwhile.
    fn chosen(&mut self, end: End) -> Option<String> {
        let picked = self.slot(end).picked.clone();
        match picked {
            Some(picked) if self.computer.is_there(end, &picked) => Some(picked),
            Some(_) if end == End::Microphone => None,
            _ => self.computer.chosen(end),
        }
    }

    fn pick(&mut self, end: End, device: Option<String>) {
        let slot = self.slot(end);
        if slot.picked == device {
            return;
        }
        slot.picked = device;
        slot.tried = None;
        slot.is_refused = false;
        if !slot.wanted {
            return;
        }
        let was_open = slot.open.is_some();
        self.check(end);
        let slot = self.slot(end);
        if was_open && slot.open.is_some() && slot.tried.is_some() {
            slot.is_refused = true;
            (self.changed)(Change::Picked(end, false));
        }
    }

    /// Another device that takes over at once is nothing to speak of.
    fn lost(&mut self, end: End) {
        self.shared.end_line(end);
        let slot = self.slot(end);
        slot.open = None;
        slot.tried = None;
        self.look(end);
        if self.slot(end).open.is_none() {
            (self.changed)(match end {
                End::Speakers => Change::Speakers(false),
                End::Microphone => Change::MicrophoneLost,
            });
        }
    }

    fn scan(&mut self) {
        self.check(End::Microphone);
        self.check(End::Speakers);
        if self.listed.is_some() {
            let there = self.there();
            if self.listed.as_ref() != Some(&there) {
                self.listed = Some(there.clone());
                (self.changed)(Change::Listed(there));
            }
        }
    }

    fn check(&mut self, end: End) {
        if !self.slot(end).wanted {
            return;
        }
        let was_open = self.slot(end).open.is_some();
        if was_open && self.chosen(end).is_none() {
            return self.lost(end);
        }
        self.look(end);
        if !was_open && self.slot(end).open.is_some() {
            (self.changed)(match end {
                End::Speakers => Change::Speakers(true),
                End::Microphone => Change::MicrophoneBack,
            });
        }
    }

    /// Opens the device the member chose, if that is not the one in use. `None` when there
    /// was nothing to open.
    fn look(&mut self, end: End) -> Option<Result<(), Unheard>> {
        let Some(mut chosen) = self.chosen(end) else {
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
        let had_one = self.slot(end).open.is_some();
        let mut opened = self.open(end, &chosen);
        let mut tried = None;
        if let Err(why) = &opened {
            log::warn!("{end:?}: not opened: {why:?}");
            tried = Some((chosen.clone(), Instant::now()));
            // Better the computer's own speakers than none.
            if end == End::Speakers
                && !had_one
                && let Some(other) = self.computer.chosen(end).filter(|it| *it != chosen)
            {
                opened = self.open(end, &other);
                chosen = other;
            }
        }
        let slot = self.slot(end);
        slot.tried = tried;
        Some(match opened {
            Ok((number, stream)) => {
                let is_picked = slot.picked.as_ref() == Some(&chosen);
                let before = slot.open.replace((chosen, stream));
                if is_picked && mem::take(&mut slot.is_refused) {
                    (self.changed)(Change::Picked(end, true));
                }
                // The one before stays until the new one runs, and the speakers until they
                // have faded out.
                self.shared.begin_line(end, number);
                if end == End::Speakers && before.is_some() {
                    thread::sleep(FADE);
                }
                Ok(())
            }
            Err(why) => Err(why),
        })
    }

    fn open(&mut self, end: End, id: &str) -> Result<(u64, Box<dyn Any>), Unheard> {
        self.numbers += 1;
        let number = self.numbers;
        let line = Line {
            shared: self.shared.clone(),
            end,
            number,
            requests: self.requests.clone(),
        };
        let stream = self.computer.open(line, id)?;
        Ok((number, stream))
    }
}

/// What a computer that pretends has seen, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Noted {
    MicrophoneOpened,
    MicrophoneClosed,
    /// Whether what the microphone hears goes out, from this instant on.
    Heard(bool),
    /// Whether the member hears it themselves.
    Listening(bool),
    Cue(&'static str),
}

/// What went through a computer that pretends, one channel of it.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    pub sent: Vec<i16>,
    /// Which stream each block of it came from, and which of its blocks it was.
    pub blocks: Vec<(u64, u32)>,
    /// By the name of the speakers.
    pub played: HashMap<String, Vec<i16>>,
}

struct Pretended {
    /// The first is the one the member chose.
    microphones: Vec<String>,
    speakers: Vec<String>,
    refusal: Option<Unheard>,
    /// One that is there and does not open.
    broken: Option<String>,
    recording: Option<Recording>,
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
            broken: None,
            recording: None,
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

    /// From now on that one does not open.
    pub fn break_device(&self, name: Option<&str>) {
        self.0.lock().broken = name.map(Into::into);
    }

    /// From now on everything is written down.
    pub fn record(&self) {
        self.0.lock().recording = Some(Recording::default());
    }

    pub fn recorded(&self) -> Recording {
        self.0.lock().recording.clone().unwrap_or_default()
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

    fn is_there(&self, end: End, id: &str) -> bool {
        self.0.lock().there(end).iter().any(|name| name == id)
    }

    fn all(&self, end: End) -> Vec<Device> {
        let pretended = self.0.lock();
        let device = |name: &String| Device {
            id: name.clone(),
            name: format!("The {name}"),
        };
        pretended.there(end).iter().map(device).collect()
    }

    fn open(&self, line: Line, id: &str) -> Result<Box<dyn Any>, Unheard> {
        let end = line.end;
        let mut pretended = self.0.lock();
        if !pretended.there(end).iter().any(|name| name == id) {
            return Err(Unheard::Missing);
        }
        if let Some(why) = pretended.refusal.filter(|_| end == End::Microphone) {
            return Err(why);
        }
        if pretended.broken.as_deref() == Some(id) {
            return Err(Unheard::Unavailable);
        }
        let (alive, ended) = mpsc::channel();
        pretended.lines.push((id.into(), line.clone()));
        if end == End::Microphone {
            pretended.noted.push(Noted::MicrophoneOpened);
        }
        drop(pretended);
        let (computer, name) = (self.clone(), id.to_owned());
        thread::spawn(move || pretend_stream(&line, &ended, &computer, name));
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
fn pretend_stream(line: &Line, ended: &mpsc::Receiver<()>, computer: &Pretend, name: String) {
    let started = Instant::now();
    let mut outlet = Outlet::default();
    for block in 0_u32.. {
        if !matches!(ended.try_recv(), Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        match line.end {
            End::Speakers => {
                let mut samples = [0; STEREO];
                outlet.play(line, &mut samples);
                if let Some(recording) = &mut computer.0.lock().recording {
                    let played = recording.played.entry(name.clone()).or_default();
                    played.extend(samples.iter().step_by(2));
                }
            }
            End::Microphone if line.is_current() => {
                let mut samples = [0_i16; MONO];
                for (index, sample) in samples.iter_mut().enumerate() {
                    let time = (block as usize * MONO + index) as f32 / RATE as f32;
                    let swell = (time * 2.0 * std::f32::consts::TAU).sin().max(0.0);
                    let tone = (time * 300.0 * std::f32::consts::TAU).sin();
                    *sample = (tone * swell * 9_000.0) as i16;
                }
                // Held meanwhile, so that they are written down in the order they went out.
                let mut pretended = computer.0.lock();
                let went_out = line
                    .shared
                    .send_microphone(&mut samples, line.number, false);
                if let Some(recording) = pretended.recording.as_mut().filter(|_| went_out) {
                    recording.sent.extend(samples);
                    recording.blocks.push((line.number, block));
                }
            }
            End::Microphone => {}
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
