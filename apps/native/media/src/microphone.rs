//! What Voxly itself does to the member's microphone, after the echo canceller: the filter,
//! the suppressor if they want it, and the input level. The web client has the same stages in
//! the same order, in `apps/web/src/lib/microphoneInput.ts`.
//!
//! Everything here changes while somebody speaks, so nothing changes from one sample to the
//! next: a level is climbed to, the suppressor fades in and out, and another device takes over
//! from the last sample of the one before.

use std::{collections::VecDeque, mem};

use crate::{
    audio::{MONO, soft_limit},
    speaking::Listening,
    suppressor::{BLOCK, HighPass, LATENCY, Suppressor},
};

/// The suppressor takes other blocks than a call has. So much waits, so that it never runs dry.
const SPARE: usize = 96;
/// How long another device takes to take over, in samples.
pub(crate) const JOIN: usize = MONO / 2;

pub(crate) struct Wanted {
    pub gain: f32,
    pub suppressed: bool,
    /// Whether what it hears goes out. The ring is for that alone.
    pub heard: bool,
}

pub(crate) struct Microphone {
    high_pass: HighPass,
    suppressor: Suppressor,
    waiting: [f32; BLOCK],
    waits: usize,
    ready: VecDeque<f32>,
    is_running: bool,
    /// Samples until the suppressor has something whole to give.
    warming: usize,
    /// How much of what goes out has been through it, from 0 to 1.
    suppressed: f32,
    gain: f32,
    last: f32,
    is_joining: bool,
    /// Nothing before this counts.
    is_new: bool,
    listening: Listening,
}

impl Default for Microphone {
    fn default() -> Self {
        Self {
            high_pass: HighPass::new(false),
            suppressor: Suppressor::default(),
            waiting: [0.0; BLOCK],
            waits: 0,
            ready: VecDeque::with_capacity(MONO * 2),
            is_running: false,
            warming: 0,
            suppressed: 0.0,
            gain: 1.0,
            last: 0.0,
            is_joining: false,
            is_new: true,
            listening: Listening::default(),
        }
    }
}

impl Microphone {
    /// The next block comes from another device, and goes on where this one ends. Its noise is
    /// another one too.
    pub fn join(&mut self) {
        self.is_joining = true;
        self.suppressor.learn_anew();
    }

    /// There is no device any more.
    pub fn end(&mut self) {
        self.suppressor.learn_anew();
        self.is_new = true;
        self.is_running = false;
        self.listening = Listening::default();
    }

    /// Whether the member speaks, as the others are to see it.
    pub fn process(&mut self, block: &mut [i16; MONO], wanted: &Wanted) -> bool {
        let suppressed = f32::from(u8::from(wanted.suppressed));
        if mem::take(&mut self.is_new) {
            self.high_pass = HighPass::new(wanted.suppressed);
            self.gain = wanted.gain;
            self.suppressed = suppressed;
            self.is_joining = false;
        }
        let mut samples = block.map(|sample| f32::from(sample) / 32_768.0);
        if mem::take(&mut self.is_joining) {
            for (index, sample) in samples.iter_mut().take(JOIN).enumerate() {
                let part = (index + 1) as f32 / JOIN as f32;
                *sample = self.last * (1.0 - part) + *sample * part;
            }
        }
        self.last = samples[MONO - 1];
        self.high_pass.process(&mut samples, wanted.suppressed);
        let level = wanted.heard.then_some(wanted.gain);
        let speaks = self.listening.hear(&samples, level);

        if wanted.suppressed && !self.is_running {
            self.begin();
        }
        if self.is_running {
            self.suppress(&samples);
        }
        let climb = (wanted.gain - self.gain) / MONO as f32;
        for (out, sample) in block.iter_mut().zip(samples) {
            let mut sample = sample;
            if self.is_running {
                if self.warming > 0 {
                    self.warming -= 1;
                } else {
                    let step = 1.0 / MONO as f32;
                    self.suppressed += (suppressed - self.suppressed).clamp(-step, step);
                }
                let through = self.ready.pop_front().unwrap_or_default();
                sample += (through - sample) * self.suppressed;
            }
            self.gain += climb;
            *out = soft_limit(sample * self.gain * 32_768.0);
        }
        self.gain = wanted.gain;
        self.is_running &= wanted.suppressed || self.suppressed > 0.0;
        speaks
    }

    fn begin(&mut self) {
        self.is_running = true;
        self.suppressor.enable(false);
        self.suppressor.enable(true);
        self.waits = 0;
        self.ready.clear();
        self.ready.extend([0.0; SPARE]);
        self.warming = LATENCY + SPARE;
    }

    fn suppress(&mut self, samples: &[f32]) {
        for sample in samples {
            self.waiting[self.waits] = *sample;
            self.waits += 1;
            if self.waits == BLOCK {
                self.waits = 0;
                self.ready.extend(self.suppressor.process(&self.waiting));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{is_smooth, level, quietest, tone};

    fn wanted(gain: f32, suppressed: bool) -> Wanted {
        Wanted {
            gain,
            suppressed,
            heard: true,
        }
    }

    /// The blocks of a sound, through what is wanted at each of them.
    fn through(
        microphone: &mut Microphone,
        sound: &[i16],
        want: impl Fn(usize) -> Wanted,
    ) -> Vec<i16> {
        let blocks = sound.as_chunks::<MONO>().0.iter().enumerate();
        blocks
            .flat_map(|(index, block)| {
                let mut block = *block;
                microphone.process(&mut block, &want(index));
                block
            })
            .collect()
    }

    /// Every multiple of a pitch, as a voice has them.
    fn voice(pitch: f32, blocks: usize) -> Vec<i16> {
        let mut all = vec![0; blocks * MONO];
        for multiple in 1..=8 {
            let part = tone(pitch * multiple as f32, 3000.0 / multiple as f32, all.len());
            all.iter_mut().zip(part).for_each(|(sum, it)| *sum += it);
        }
        all
    }

    /// One that has heard the room be quiet, so that a steady voice is no noise to it.
    fn in_a_quiet_room(suppressed: bool) -> Microphone {
        let mut microphone = Microphone::default();
        through(&mut microphone, &[0; 20 * MONO], |_| wanted(1.0, true));
        through(&mut microphone, &[0; 20 * MONO], |_| {
            wanted(1.0, suppressed)
        });
        microphone
    }

    #[test]
    fn a_level_is_climbed_to_and_reached() {
        let mut microphone = Microphone::default();
        let gains = |index: usize| [1.0, 2.0, 0.3, 1.0][index / 10];
        let sound = tone(300.0, 9000.0, 40 * MONO);
        let out = through(&mut microphone, &sound, |at| wanted(gains(at), false));
        is_smooth(&out, 300.0, 18_000.0);
        let loudest = |blocks: std::ops::Range<usize>| {
            let samples = &out[blocks.start * MONO..blocks.end * MONO];
            samples.iter().map(|it| i32::from(it.abs())).max().unwrap()
        };
        assert!((17_500..18_100).contains(&loudest(12..19)));
        assert!((2_600..2_800).contains(&loudest(22..29)));
        assert!((8_800..9_100).contains(&loudest(32..39)));
    }

    #[test]
    fn at_zero_nothing_goes_out_and_the_ring_stays_dark() {
        let mut microphone = Microphone::default();
        let mut block: [i16; MONO] = tone(300.0, 9000.0, MONO).try_into().unwrap();
        let sound = block;
        for _ in 0..50 {
            block = sound;
            assert!(!microphone.process(&mut block, &wanted(0.0, false)));
        }
        assert_eq!(block, [0; MONO]);
    }

    #[test]
    fn the_suppressor_comes_and_goes_without_a_click() {
        let turns = |index: usize| wanted(1.0, matches!(index, 10..30 | 35..36 | 40..60));
        for hertz in [110.0, 150.0, 220.0, 300.0, 1000.0] {
            let mut microphone = in_a_quiet_room(false);
            let sound = tone(hertz, 9000.0, 80 * MONO);
            let out = through(&mut microphone, &sound, turns);
            is_smooth(&out, hertz, 9000.0);
        }
    }

    /// What has been through it is 10 ms behind what has not. While one fades into the other,
    /// some parts of a voice add up and some take away from each other.
    #[test]
    fn a_voice_stays_as_the_suppressor_comes_and_goes() {
        let turns = |index: usize| wanted(1.0, matches!(index, 10..30 | 35..36 | 40..60));
        for pitch in [90.0, 110.0, 150.0, 220.0, 250.0] {
            let mut microphone = in_a_quiet_room(false);
            let sound = voice(pitch, 80);
            let out = through(&mut microphone, &sound, turns);
            let (usual, least) = (quietest(&sound[MONO..]), quietest(&out[MONO..]));
            assert!(least > usual / 3.0, "{pitch} Hz: from {usual} to {least}");
        }
    }

    #[test]
    fn with_the_suppressor_on_every_sample_has_been_through_it() {
        let mut microphone = Microphone::default();
        let sound = tone(300.0, 9000.0, 30 * MONO);
        let out = through(&mut microphone, &sound, |at| wanted(1.0, at >= 10));
        let mut alone = Suppressor::default();
        let mut filter = HighPass::new(false);
        let mut input: Vec<f32> = sound.iter().map(|it| f32::from(*it) / 32_768.0).collect();
        let (before, after) = input.split_at_mut(10 * MONO);
        filter.process(before, false);
        filter.process(after, true);
        let expected: Vec<f32> = after
            .as_chunks::<BLOCK>()
            .0
            .iter()
            .flat_map(|block| alone.process(block))
            .collect();
        for index in 3 * MONO..18 * MONO {
            let (out, expected) = (out[10 * MONO + index + SPARE], expected[index] * 32_768.0);
            assert!((f32::from(out) - expected).abs() <= 1.0, "{index}: {out}");
        }
    }

    #[test]
    fn another_device_takes_over_without_a_click() {
        for (hertz, suppressed) in [(310.0, false), (310.0, true), (710.0, false)] {
            let mut microphone = in_a_quiet_room(suppressed);
            let want = |_| wanted(1.0, suppressed);
            // It stops somewhere in a wave, and the next one begins at zero.
            let sound = tone(hertz, 9000.0, 21 * MONO);
            let mut all = through(&mut microphone, &sound, want);
            assert!(sound[21 * MONO - 1].abs() > 3000);
            microphone.join();
            all.extend(through(&mut microphone, &sound, want));
            is_smooth(&all, hertz, 9000.0);
            assert!(quietest(&all[2 * MONO..]) > 1000.0);
        }
    }

    /// The estimate waits while somebody seems to speak. Beside what it knew of a quieter
    /// microphone, the noise of this one would.
    #[test]
    fn the_noise_of_another_device_is_learned_anew() {
        let quiet = tone(150.0, 100.0, 400 * MONO);
        let loud = tone(150.0, 3000.0, 400 * MONO);
        let left = |out: &[i16]| level(&out[300 * MONO..]) / level(&loud[300 * MONO..]);
        let changes: [fn(&mut Microphone); 2] = [Microphone::join, Microphone::end];
        for change in changes {
            let mut microphone = Microphone::default();
            through(&mut microphone, &quiet, |_| wanted(1.0, true));
            change(&mut microphone);
            let out = through(&mut microphone, &loud, |_| wanted(1.0, true));
            assert!(left(&out) < 0.3, "{} of the noise is left", left(&out));
        }
    }

    #[test]
    fn a_device_that_comes_back_brings_nothing_old_with_it() {
        let mut microphone = Microphone::default();
        through(&mut microphone, &tone(300.0, 9000.0, 20 * MONO), |_| {
            wanted(1.0, true)
        });
        microphone.end();
        let mut block = [0; MONO];
        for _ in 0..5 {
            block.fill(0);
            assert!(!microphone.process(&mut block, &wanted(1.0, true)));
            assert_eq!(block, [0; MONO]);
        }
    }
}
