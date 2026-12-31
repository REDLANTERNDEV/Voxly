//! Microphone in, everyone else out, and echo cancellation between the two.
//!
//! One processor sees both directions: what the speakers are about to play and
//! what the microphone then hears.

use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::Result;
use futures_util::{FutureExt, StreamExt};
use libwebrtc::{
    audio_frame::AudioFrame,
    audio_source::{AudioSourceOptions, native::NativeAudioSource},
    audio_stream::native::NativeAudioStream,
    audio_track::RtcAudioTrack,
    native::apm::AudioProcessingModule,
};
use parking_lot::Mutex;

use crate::{
    cue,
    devices::{self, Change, Devices, End, Handle, Noted, Picked, Pretend, Request},
    microphone::{Microphone, Wanted},
    mixer::{LOUDEST, Mixer},
};

pub const RATE: u32 = 48_000;
pub(crate) const MONO: usize = (RATE / 100) as usize;
pub(crate) const STEREO: usize = MONO * 2;

/// Straight through below about -2.5 dBFS, then bends instead of clipping.
pub(crate) fn soft_limit(value: f32) -> i16 {
    const KNEE: f32 = 24_576.0;
    const ROOM: f32 = 32_767.0 - KNEE;
    let size = value.abs();
    let limited = if size <= KNEE {
        size
    } else {
        KNEE + ROOM * (1.0 - (-(size - KNEE) / ROOM).exp())
    };
    limited.copysign(value) as i16
}

pub(crate) fn level(samples: &[i16]) -> f32 {
    let energy: f32 = samples
        .iter()
        .map(|sample| f32::from(*sample).powi(2))
        .sum();
    (energy / samples.len().max(1) as f32).sqrt() / 32_768.0
}

pub(crate) struct Shared {
    mixer: Mutex<Mixer>,
    processor: Mutex<AudioProcessingModule>,
    stages: Mutex<Microphone>,
    microphone: NativeAudioSource,
    /// Kept here and not with the device, so that another one starts as silent as the last.
    muted: AtomicBool,
    /// How loud the member made it, and whether Voxly suppresses its noise.
    gain: AtomicU32,
    suppressed: AtomicBool,
    level: AtomicU32,
    speaks: AtomicBool,
    next_source: AtomicU64,
    /// The streams that may be used: the microphone's and the speakers'. 0 is none.
    lines: [AtomicU64; 2],
}

impl Shared {
    pub fn line(&self, end: End) -> u64 {
        self.lines[end as usize].load(Ordering::Acquire)
    }

    pub fn begin_line(&self, end: End, number: u64) {
        // Held until the new one counts, or a last block of the old one could still come between.
        let mut stages = self.stages.lock();
        match end {
            End::Microphone if self.line(end) != 0 => stages.join(),
            End::Microphone => {}
            End::Speakers => self.mixer.lock().forget_late_cues(Instant::now()),
        }
        self.lines[end as usize].store(number, Ordering::Release);
    }

    pub fn end_line(&self, end: End) {
        self.lines[end as usize].store(0, Ordering::Release);
        match end {
            End::Microphone => {
                let mut stages = self.stages.lock();
                stages.end();
                self.level.store(0, Ordering::Relaxed);
                self.speaks.store(false, Ordering::Relaxed);
            }
            End::Speakers => self.mixer.lock().forget_what_is_over(),
        }
    }

    /// Everything about to be heard, which is also what the echo canceller must know.
    pub fn play_block(&self, out: &mut [i16; STEREO]) {
        self.mixer.lock().mix(out);
        let _ = self
            .processor
            .lock()
            .process_reverse_stream(out, RATE as i32, 2);
    }

    /// From the microphone's stream with that number.
    pub fn record_block(&self, block: &mut [i16; MONO], number: u64) {
        self.send_microphone(block, number, true);
    }

    /// `processed` by libwebrtc first, which only what a real microphone hears needs.
    pub fn send_microphone(&self, block: &mut [i16; MONO], number: u64, processed: bool) {
        // Held to the end, so that whoever ends the stream or mutes it, and then asks for the
        // same, knows that nothing is still on its way.
        let mut stages = self.stages.lock();
        if self.line(End::Microphone) != number {
            return;
        }
        // Two microphones run while one takes over from the other. It hears only the one in use.
        if processed {
            let _ = self.processor.lock().process_stream(block, RATE as i32, 1);
        }
        let muted = self.muted.load(Ordering::Acquire);
        let wanted = Wanted {
            gain: f32::from_bits(self.gain.load(Ordering::Relaxed)),
            suppressed: self.suppressed.load(Ordering::Relaxed),
            heard: !muted,
        };
        let speaks = stages.process(block, &wanted);
        self.speaks.store(speaks, Ordering::Relaxed);
        // The member may listen to it while nobody else does.
        self.mixer.lock().push_own(block);
        if muted {
            block.fill(0);
        }
        self.level.store(level(block).to_bits(), Ordering::Relaxed);
        send_block(&self.microphone, block, 1);
    }
}

/// A source without a queue takes its ten milliseconds at once, so nothing waits.
pub fn send_block(source: &NativeAudioSource, samples: &[i16], channels: u32) {
    let frame = AudioFrame {
        data: Cow::Borrowed(samples),
        sample_rate: RATE,
        num_channels: channels,
        samples_per_channel: samples.len() as u32 / channels,
    };
    if let Some(Err(error)) = source.capture_frame(&frame).now_or_never() {
        log::warn!("sound was not accepted: {error}");
    }
}

/// A short sound, ready to play.
#[derive(Clone)]
pub struct Cue {
    /// For the tests, which cannot hear it.
    name: &'static str,
    samples: Arc<[i16]>,
}

impl Cue {
    /// From a WAV file.
    pub fn read(name: &'static str, file: &[u8]) -> Result<Self> {
        let samples = cue::decode(file)?.into();
        Ok(Self { name, samples })
    }

    pub fn length(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(RATE))
    }
}

pub struct Audio {
    shared: Arc<Shared>,
    devices: Handle,
    /// Writes down when the member can be heard, for the tests.
    pretend: Option<Pretend>,
}

/// One member's sound. Dropping it takes them out of the mix.
pub struct Playing {
    id: u64,
    shared: Arc<Shared>,
    task: tokio::task::JoinHandle<()>,
    heard: Arc<AtomicU32>,
}

impl Playing {
    pub fn set_gain(&self, gain: f32) {
        self.shared.mixer.lock().set_gain(self.id, gain);
    }

    /// Not heard here, whatever still arrives.
    pub fn silence(&self, silenced: bool) {
        self.shared.mixer.lock().silence(self.id, silenced);
    }

    /// The last block's loudness, from 0 to 1. Nothing from whoever is silenced.
    pub fn level(&self) -> f32 {
        if self.shared.mixer.lock().is_silenced(self.id) {
            return 0.0;
        }
        f32::from_bits(self.heard.load(Ordering::Relaxed))
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.task.abort();
        let mut mixer = self.shared.mixer.lock();
        mixer.end(self.id);
        if self.shared.line(End::Speakers) == 0 {
            mixer.forget_what_is_over();
        }
    }
}

impl Audio {
    /// Speakers at once. The microphone stays closed, and silent once it opens, until
    /// somebody asks. `changed` hears from the devices for as long as this lives.
    pub fn open(devices: Devices, changed: impl Fn(Change) + Send + 'static) -> Result<Self> {
        Self::open_with(devices, Picked::default(), changed)
    }

    pub fn open_with(
        devices: Devices,
        picked: Picked,
        changed: impl Fn(Change) + Send + 'static,
    ) -> Result<Self> {
        let shared = Arc::new(Shared {
            mixer: Mutex::default(),
            processor: Mutex::new(AudioProcessingModule::new(true, true, true, true)),
            stages: Mutex::default(),
            microphone: NativeAudioSource::new(AudioSourceOptions::default(), RATE, 1, 0),
            muted: AtomicBool::new(true),
            gain: AtomicU32::new(1_f32.to_bits()),
            suppressed: AtomicBool::new(false),
            level: AtomicU32::new(0),
            speaks: AtomicBool::new(false),
            next_source: AtomicU64::new(1),
            lines: Default::default(),
        });
        let pretend = match &devices {
            Devices::Pretend(pretend) => Some(pretend.clone()),
            _ => None,
        };
        Ok(Self {
            devices: devices::keep(devices, picked, shared.clone(), changed)?,
            shared,
            pretend,
        })
    }

    /// Answered by a change: opened, or not and why.
    pub fn open_microphone(&self) {
        self.devices.ask(Request::Open);
    }

    pub fn close_microphone(&self) {
        self.devices.ask(Request::Close);
    }

    /// Without one, the device the member chose for the computer.
    pub fn pick(&self, end: End, device: Option<String>) {
        self.devices.ask(Request::Pick(end, device));
    }

    /// Whether to say which devices there are, now and whenever that changes.
    pub fn list_devices(&self, on: bool) {
        self.devices.ask(Request::List(on));
    }

    /// Up to 2, like every level here. 1 leaves it as it is.
    pub fn set_input_level(&self, level: f32) {
        let level = level.clamp(0.0, LOUDEST);
        self.shared.gain.store(level.to_bits(), Ordering::Relaxed);
    }

    pub fn suppress_noise(&self, on: bool) {
        self.shared.suppressed.store(on, Ordering::Relaxed);
    }

    /// For everyone and everything but the cues.
    pub fn set_output_level(&self, level: f32) {
        self.shared.mixer.lock().output = level.clamp(0.0, LOUDEST);
    }

    /// The member hears their own microphone, muted or not. It has to be open.
    pub fn listen_to_microphone(&self, on: bool) {
        self.shared.mixer.lock().listen(on);
        if let Some(pretend) = &self.pretend {
            pretend.note(Noted::Listening(on));
        }
    }

    /// Whether the others hear the member speak.
    pub fn is_speaking(&self) -> bool {
        self.shared.speaks.load(Ordering::Relaxed) && !self.shared.muted.load(Ordering::Acquire)
    }

    /// Plays a short sound once, whoever is deafened.
    pub fn play_cue(&self, cue: &Cue, level: f32) {
        self.shared.mixer.lock().cue(cue.samples.clone(), level);
        if let Some(pretend) = &self.pretend {
            pretend.note(Noted::Cue(cue.name));
        }
    }

    pub fn microphone(&self) -> &NativeAudioSource {
        &self.shared.microphone
    }

    pub fn set_muted(&self, muted: bool) {
        let was_muted = self.shared.muted.swap(muted, Ordering::AcqRel);
        drop(self.shared.stages.lock());
        if let Some(pretend) = &self.pretend
            && was_muted != muted
        {
            pretend.note(Noted::Heard(!muted));
        }
    }

    pub fn set_deafened(&self, deafened: bool) {
        self.shared.mixer.lock().deafened = deafened;
    }

    pub fn microphone_level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    pub fn play(&self, track: RtcAudioTrack, voice: bool) -> Playing {
        let id = self.shared.next_source.fetch_add(1, Ordering::Relaxed);
        self.shared.mixer.lock().add(id, voice);
        let heard = Arc::new(AtomicU32::new(0));
        let mut stream = NativeAudioStream::new(track, RATE as i32, 2);
        let task = tokio::spawn({
            let (shared, heard) = (self.shared.clone(), heard.clone());
            async move {
                while let Some(frame) = stream.next().await {
                    heard.store(level(&frame.data).to_bits(), Ordering::Relaxed);
                    shared.mixer.lock().push(id, &frame.data);
                }
            }
        });
        Playing {
            id,
            shared: self.shared.clone(),
            task,
            heard,
        }
    }
}

/// What the tests of sound measure with.
#[cfg(test)]
pub(crate) fn tone(hertz: f32, amplitude: f32, length: usize) -> Vec<i16> {
    let step = f64::from(hertz) * std::f64::consts::TAU / f64::from(RATE);
    let sample = |index: usize| (index as f64 * step).sin() * f64::from(amplitude);
    (0..length).map(|index| sample(index) as i16).collect()
}

/// A click is a jump between two samples. In a tone the way from one to the next changes
/// little, even where the tone begins, ends or gets louder.
#[cfg(test)]
#[track_caller]
pub(crate) fn is_smooth(samples: &[i16], hertz: f32, loudest: f32) {
    let steepest = loudest * hertz * std::f32::consts::TAU / RATE as f32;
    for (index, three) in samples.windows(3).enumerate() {
        let [a, b, c] = [three[0], three[1], three[2]].map(f32::from);
        let bend = (a - 2.0 * b + c).abs();
        assert!(bend < steepest * 1.5 + 4.0, "a click of {bend} at {index}");
    }
}

/// The least that is heard in any 10 ms.
#[cfg(test)]
pub(crate) fn quietest(samples: &[i16]) -> f32 {
    let parts = samples.windows(MONO).step_by(24);
    parts.map(level).fold(f32::INFINITY, f32::min) * 32_768.0
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    #[test]
    fn loud_sound_bends_and_quiet_sound_is_untouched() {
        assert_eq!(soft_limit(12_000.0), 12_000);
        assert!(soft_limit(60_000.0) > 30_000);
        assert_eq!(soft_limit(-60_000.0), -soft_limit(60_000.0));
    }

    /// The speakers play noise, the microphone hears it 40 ms later at half volume.
    #[test]
    fn the_speakers_are_removed_from_the_microphone() {
        let mut processor = AudioProcessingModule::new(true, false, false, false);
        let mut seed = 1_u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 16) as i16) / 6
        };
        let mut echo = VecDeque::from(vec![0_i16; MONO * 4]);
        let (mut before, mut after) = (0.0, 0.0);
        for block in 0..600 {
            let mut played = [0_i16; STEREO];
            for pair in played.as_chunks_mut::<2>().0 {
                *pair = [noise(); 2];
                echo.push_back(pair[0] / 2);
            }
            processor
                .process_reverse_stream(&mut played, RATE as i32, 2)
                .unwrap();
            let mut heard = [0_i16; MONO];
            heard
                .iter_mut()
                .for_each(|sample| *sample = echo.pop_front().unwrap());
            let raw = level(&heard);
            processor
                .process_stream(&mut heard, RATE as i32, 1)
                .unwrap();
            if block >= 300 {
                before += raw;
                after += level(&heard);
            }
        }
        assert!(
            after < before / 10.0,
            "echo only fell from {before} to {after}"
        );
    }
}
