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
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use cpal::{
    SampleFormat,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use futures_util::{FutureExt, StreamExt};
use libwebrtc::{
    audio_frame::AudioFrame,
    audio_source::{AudioSourceOptions, native::NativeAudioSource},
    audio_stream::native::NativeAudioStream,
    audio_track::RtcAudioTrack,
    native::{apm::AudioProcessingModule, audio_resampler::AudioResampler},
};
use parking_lot::Mutex;

pub const RATE: u32 = 48_000;
const MONO: usize = (RATE / 100) as usize;
const STEREO: usize = MONO * 2;
/// Buffered before a source is first heard, and what it returns to when it runs late.
const TARGET_BLOCKS: usize = 3;
const MAX_BLOCKS: usize = 10;

#[derive(Default)]
struct Source {
    samples: VecDeque<i16>,
    gain: f32,
    /// A member's microphone, which deafen silences. A share's sound is not.
    voice: bool,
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
            let gain = if self.deafened && source.voice {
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

struct Shared {
    mixer: Mutex<Mixer>,
    processor: Mutex<AudioProcessingModule>,
    microphone: NativeAudioSource,
    muted: AtomicBool,
    level: AtomicU32,
    next_source: AtomicU64,
}

impl Shared {
    /// Everything about to be heard, which is also what the echo canceller must know.
    fn play_block(&self, out: &mut [i16; STEREO]) {
        self.mixer.lock().mix(out);
        let _ = self
            .processor
            .lock()
            .process_reverse_stream(out, RATE as i32, 2);
    }

    fn record_block(&self, block: &mut [i16; MONO]) {
        let _ = self.processor.lock().process_stream(block, RATE as i32, 1);
        if self.muted.load(Ordering::Relaxed) {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Devices {
    /// The system's default microphone and speakers.
    Default,
    /// A test tone in, and a clock instead of speakers.
    Synthetic,
}

pub struct Audio {
    shared: Arc<Shared>,
    /// Why there is no microphone, when there is none.
    pub no_microphone: Option<String>,
    /// Dropping it ends the device threads.
    _alive: Vec<mpsc::Sender<()>>,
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

    /// The last block's loudness, from 0 to 1.
    pub fn level(&self) -> f32 {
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
    pub fn open(devices: Devices) -> Result<Self> {
        let shared = Arc::new(Shared {
            mixer: Mutex::default(),
            processor: Mutex::new(AudioProcessingModule::new(true, true, true, true)),
            microphone: NativeAudioSource::new(AudioSourceOptions::default(), RATE, 1, 0),
            muted: AtomicBool::new(false),
            level: AtomicU32::new(0),
            next_source: AtomicU64::new(1),
        });
        let mut no_microphone = None;
        let alive = match devices {
            Devices::Synthetic => vec![synthetic(shared.clone())?],
            Devices::Default => {
                let output = device_thread("speakers", {
                    let shared = shared.clone();
                    move || open_output(shared)
                })?;
                let input = device_thread("microphone", {
                    let shared = shared.clone();
                    move || open_input(shared)
                });
                // Listening without a microphone is still a call.
                let input = input.inspect_err(|error| no_microphone = Some(format!("{error:#}")));
                std::iter::once(output).chain(input).collect()
            }
        };
        Ok(Self {
            shared,
            no_microphone,
            _alive: alive,
        })
    }

    pub fn microphone(&self) -> &NativeAudioSource {
        &self.shared.microphone
    }

    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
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

/// Device streams stay on the thread that opened them.
fn device_thread(
    name: &str,
    open: impl FnOnce() -> Result<cpal::Stream> + Send + 'static,
) -> Result<mpsc::Sender<()>> {
    let (alive, ended) = mpsc::channel::<()>();
    let (opened, answer) = mpsc::channel();
    thread::Builder::new()
        .name(name.into())
        .spawn(move || match open() {
            Ok(stream) => {
                let _ = opened.send(Ok(()));
                let _ = ended.recv();
                drop(stream);
            }
            Err(error) => drop(opened.send(Err(error))),
        })?;
    answer.recv().context("The sound device thread ended")??;
    Ok(alive)
}

fn open_output(shared: Arc<Shared>) -> Result<cpal::Stream> {
    let device = cpal::default_host()
        .default_output_device()
        .context("There are no speakers")?;
    let supported = device.default_output_config()?;
    let config = supported.config();
    let (channels, rate) = (usize::from(config.channels), config.sample_rate);
    let mut resampler = AudioResampler::default();
    let mut ready = VecDeque::<i16>::new();
    let mut block = [0_i16; STEREO];
    let stream = device.build_output_stream::<f32, _, _>(
        config,
        move |out, _| {
            for frame in out.chunks_mut(channels) {
                if ready.is_empty() {
                    shared.play_block(&mut block);
                    ready.extend(resampler.remix_and_resample(
                        &block,
                        MONO as u32,
                        2,
                        RATE,
                        2,
                        rate,
                    ));
                }
                let left = ready.pop_front().unwrap_or_default();
                let right = ready.pop_front().unwrap_or_default();
                match frame {
                    [only] => *only = (f32::from(left) + f32::from(right)) / 65_536.0,
                    [first, second, rest @ ..] => {
                        *first = f32::from(left) / 32_768.0;
                        *second = f32::from(right) / 32_768.0;
                        rest.fill(0.0);
                    }
                    [] => {}
                }
            }
        },
        |error| log::warn!("speakers: {error}"),
        Some(Duration::from_secs(2)),
    )?;
    stream.play()?;
    Ok(stream)
}

fn open_input(shared: Arc<Shared>) -> Result<cpal::Stream> {
    let device = cpal::default_host()
        .default_input_device()
        .context("There is no microphone")?;
    let supported = device.default_input_config()?;
    log::info!(
        "microphone opens at {} Hz, {:?}",
        supported.sample_rate(),
        supported.sample_format()
    );
    let config = supported.config();
    let (channels, rate) = (usize::from(config.channels), config.sample_rate);
    let chunk = (rate / 100) as usize;
    let mut resampler = AudioResampler::default();
    let mut held = Vec::<i16>::with_capacity(chunk * 2);
    let mut block = [0_i16; MONO];
    // Microphones report in many layouts, so the frame is folded to one channel first.
    let mut take = move |mono: f32| {
        held.push((mono.clamp(-1.0, 1.0) * 32_767.0) as i16);
        if held.len() == chunk {
            let resampled = resampler.remix_and_resample(&held, chunk as u32, 1, rate, 1, RATE);
            let count = resampled.len().min(MONO);
            block[..count].copy_from_slice(&resampled[..count]);
            shared.record_block(&mut block);
            held.clear();
        }
    };
    let failed = |error| log::warn!("microphone: {error}");
    let wait = Some(Duration::from_secs(2));
    let stream = match supported.sample_format() {
        SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
            config,
            move |data, _| {
                for frame in data.chunks(channels) {
                    take(
                        frame
                            .iter()
                            .map(|sample| f32::from(*sample) / 32_768.0)
                            .sum::<f32>()
                            / channels as f32,
                    );
                }
            },
            failed,
            wait,
        )?,
        _ => device.build_input_stream::<f32, _, _>(
            config,
            move |data, _| {
                for frame in data.chunks(channels) {
                    take(frame.iter().sum::<f32>() / channels as f32);
                }
            },
            failed,
            wait,
        )?,
    };
    stream.play()?;
    Ok(stream)
}

/// A 300 Hz tone that comes and goes twice a second, past the processor and
/// straight to the call.
fn synthetic(shared: Arc<Shared>) -> Result<mpsc::Sender<()>> {
    let (alive, ended) = mpsc::channel::<()>();
    thread::Builder::new()
        .name("synthetic-sound".into())
        .spawn(move || {
            let started = Instant::now();
            let mut out = [0_i16; STEREO];
            for block in 0_u32.. {
                if !matches!(ended.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                    return;
                }
                shared.play_block(&mut out);
                let mut samples = [0_i16; MONO];
                for (index, sample) in samples.iter_mut().enumerate() {
                    let time = (block as usize * MONO + index) as f32 / RATE as f32;
                    let swell = (time * 2.0 * std::f32::consts::TAU).sin().max(0.0);
                    *sample =
                        ((time * 300.0 * std::f32::consts::TAU).sin() * swell * 9_000.0) as i16;
                }
                if shared.muted.load(Ordering::Relaxed) {
                    samples.fill(0);
                }
                shared
                    .level
                    .store(level(&samples).to_bits(), Ordering::Relaxed);
                send_block(&shared.microphone, &samples, 1);
                let next = started + Duration::from_millis(10) * (block + 1);
                thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        })?;
    Ok(alive)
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
