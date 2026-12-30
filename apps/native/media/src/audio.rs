//! Microphone in, everyone else out, and echo cancellation between the two.
//!
//! One processor sees both directions: what the speakers are about to play and
//! what the microphone then hears. Volume above 100% is ordinary gain in the
//! mixer, so no member's sound ever moves to a different path to be louder.

use std::{
    borrow::Cow,
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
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

use crate::devices::{self, Change, Devices, End, Handle, Noted, Pretend, Request};

pub const RATE: u32 = 48_000;
pub(crate) const MONO: usize = (RATE / 100) as usize;
pub(crate) const STEREO: usize = MONO * 2;
/// Buffered before a source is first heard, and what it returns to when it runs late.
const TARGET_BLOCKS: usize = 3;
const MAX_BLOCKS: usize = 10;

#[derive(Default)]
struct Source {
    samples: VecDeque<i16>,
    gain: f32,
    /// A member's microphone, which deafen silences. A share's sound is not.
    voice: bool,
    silenced: bool,
    playing: bool,
}

#[derive(Default)]
pub struct Mixer {
    sources: HashMap<u64, Source>,
    deafened: bool,
}

impl Mixer {
    fn push(&mut self, id: u64, samples: &[i16]) {
        let Some(source) = self.sources.get_mut(&id) else {
            return;
        };
        source.samples.extend(samples);
        // The sender's clock and this machine's drift apart; late sound is worse than a skip.
        if source.samples.len() > MAX_BLOCKS * STEREO {
            let extra = source.samples.len() - TARGET_BLOCKS * STEREO;
            source.samples.drain(..extra);
        }
    }

    /// Ten milliseconds of everyone, stereo.
    fn mix(&mut self, out: &mut [i16; STEREO]) {
        let mut sum = [0_f32; STEREO];
        for source in self.sources.values_mut() {
            if !source.playing {
                source.playing = source.samples.len() >= TARGET_BLOCKS * STEREO;
            }
            if !source.playing {
                continue;
            }
            if source.samples.len() < STEREO {
                source.playing = false;
                continue;
            }
            let gain = if source.silenced || (self.deafened && source.voice) {
                0.0
            } else {
                source.gain
            };
            for (total, sample) in sum.iter_mut().zip(source.samples.drain(..STEREO)) {
                *total += f32::from(sample) * gain;
            }
        }
        for (sample, total) in out.iter_mut().zip(sum) {
            *sample = soft_limit(total);
        }
    }
}

/// Straight through below about -2.5 dBFS, then bends instead of clipping.
fn soft_limit(value: f32) -> i16 {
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

fn level(samples: &[i16]) -> f32 {
    let energy: f32 = samples
        .iter()
        .map(|sample| f32::from(*sample).powi(2))
        .sum();
    (energy / samples.len().max(1) as f32).sqrt() / 32_768.0
}

pub(crate) struct Shared {
    mixer: Mutex<Mixer>,
    processor: Mutex<AudioProcessingModule>,
    microphone: NativeAudioSource,
    /// Kept here and not with the device, so that another one starts as silent as the last.
    muted: AtomicBool,
    level: AtomicU32,
    next_source: AtomicU64,
    /// The streams that may be used: the microphone's and the speakers'. 0 is none.
    lines: [AtomicU64; 2],
}

impl Shared {
    pub fn line(&self, end: End) -> u64 {
        self.lines[end as usize].load(Ordering::Acquire)
    }

    pub fn begin_line(&self, end: End, number: u64) {
        self.lines[end as usize].store(number, Ordering::Release);
    }

    pub fn end_line(&self, end: End) {
        self.begin_line(end, 0);
        if end == End::Microphone {
            self.level.store(0, Ordering::Relaxed);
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

    pub fn record_block(&self, block: &mut [i16; MONO]) {
        let _ = self.processor.lock().process_stream(block, RATE as i32, 1);
        self.send_microphone(block);
    }

    pub fn send_microphone(&self, block: &mut [i16; MONO]) {
        if self.muted.load(Ordering::Acquire) {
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
        if let Some(source) = self.shared.mixer.lock().sources.get_mut(&self.id) {
            source.gain = gain.clamp(0.0, 2.0);
        }
    }

    /// Not heard here, whatever still arrives.
    pub fn silence(&self, silenced: bool) {
        if let Some(source) = self.shared.mixer.lock().sources.get_mut(&self.id) {
            source.silenced = silenced;
        }
    }

    /// The last block's loudness, from 0 to 1. Nothing from whoever is silenced.
    pub fn level(&self) -> f32 {
        let mixer = self.shared.mixer.lock();
        if mixer.sources.get(&self.id).is_some_and(|it| it.silenced) {
            return 0.0;
        }
        f32::from_bits(self.heard.load(Ordering::Relaxed))
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.task.abort();
        self.shared.mixer.lock().sources.remove(&self.id);
    }
}

impl Audio {
    /// Speakers at once. The microphone stays closed, and silent once it opens, until
    /// somebody asks. `changed` hears from the devices for as long as this lives.
    pub fn open(devices: Devices, changed: impl Fn(Change) + Send + 'static) -> Result<Self> {
        let shared = Arc::new(Shared {
            mixer: Mutex::default(),
            processor: Mutex::new(AudioProcessingModule::new(true, true, true, true)),
            microphone: NativeAudioSource::new(AudioSourceOptions::default(), RATE, 1, 0),
            muted: AtomicBool::new(true),
            level: AtomicU32::new(0),
            next_source: AtomicU64::new(1),
            lines: Default::default(),
        });
        let pretend = match &devices {
            Devices::Pretend(pretend) => Some(pretend.clone()),
            _ => None,
        };
        Ok(Self {
            devices: devices::keep(devices, shared.clone(), changed)?,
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

    pub fn microphone(&self) -> &NativeAudioSource {
        &self.shared.microphone
    }

    pub fn set_muted(&self, muted: bool) {
        let was_muted = self.shared.muted.swap(muted, Ordering::AcqRel);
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
        self.shared.mixer.lock().sources.insert(
            id,
            Source {
                gain: 1.0,
                voice,
                ..Default::default()
            },
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_waits_for_its_buffer_and_never_grows_late() {
        let mut mixer = Mixer::default();
        mixer.sources.insert(
            1,
            Source {
                gain: 1.0,
                ..Default::default()
            },
        );
        let mut out = [0; STEREO];
        mixer.push(1, &[1000; STEREO]);
        mixer.mix(&mut out);
        assert_eq!(out, [0; STEREO]);
        for _ in 0..40 {
            mixer.push(1, &[1000; STEREO]);
        }
        assert!(mixer.sources[&1].samples.len() <= MAX_BLOCKS * STEREO);
        mixer.mix(&mut out);
        assert_eq!(out, [1000; STEREO]);
    }

    #[test]
    fn deafen_silences_members_and_not_a_share() {
        let mut mixer = Mixer {
            deafened: true,
            ..Default::default()
        };
        for (id, voice) in [(1, true), (2, false)] {
            let source = Source {
                gain: 1.0,
                voice,
                ..Default::default()
            };
            mixer.sources.insert(id, source);
            mixer.push(id, &[1000 * id as i16; STEREO * TARGET_BLOCKS]);
        }
        let mut out = [0; STEREO];
        mixer.mix(&mut out);
        assert_eq!(out, [2000; STEREO]);
    }

    #[test]
    fn whoever_an_owner_muted_is_not_heard_whatever_arrives() {
        let mut mixer = Mixer::default();
        for (id, silenced) in [(1, true), (2, false)] {
            let source = Source {
                gain: 1.0,
                voice: true,
                silenced,
                ..Default::default()
            };
            mixer.sources.insert(id, source);
            mixer.push(id, &[1000 * id as i16; STEREO * TARGET_BLOCKS]);
        }
        let mut out = [0; STEREO];
        mixer.mix(&mut out);
        assert_eq!(out, [2000; STEREO]);
    }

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
