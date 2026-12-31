//! Voxly's own noise suppression, after what the computer and libwebrtc already do.
//!
//! The web client's worklet, `apps/web/src/worklets/noise-suppressor.worklet.js`, which says
//! why each number is what it is: a spectrum of the last 512 samples every 128, an estimate
//! of the noise in each band from its quietest moments, and less of every band that is not
//! well above it. What is kept is 32-bit and what is calculated 64-bit, as in the worklet, so
//! that both give the same sound. `tests/heard.rs` compares them.

use std::{array, f64::consts::TAU};

use crate::audio::RATE;

const FRAME: usize = 512;
/// What it takes and gives at once.
pub const BLOCK: usize = 128;
/// How much later a sample comes out than it went in.
pub const LATENCY: usize = FRAME - BLOCK;
const BINS: usize = FRAME / 2 + 1;
const POWER_SMOOTHING: f64 = 0.9;
const NOISE_WINDOW_FRAMES: u32 = 560;
/// How long the power of a band still has something of the device before in it.
const SETTLING_FRAMES: u32 = 40;
const PRIMING_FRAMES: usize = FRAME / BLOCK;
const NOISE_BIAS: f64 = 1.5;
const OVER_SUBTRACTION: f64 = 1.8;
const SPECTRAL_FLOOR: f64 = 0.12;
const GAIN_SMOOTHING: f64 = 0.82;
const SPEECH_PRESENCE_RATIO: f64 = 2.0;
const TINY: f64 = 1e-12;

struct Band {
    power: f32,
    noise: f32,
    /// The quietest of this window, and of the one before.
    lowest: f32,
    lowest_before: f32,
    /// The quietest since another device took over.
    fresh: f32,
    gain: f32,
}

pub struct Suppressor {
    enabled: bool,
    window: [f32; FRAME],
    scale: f64,
    input: [f32; FRAME],
    output: [f32; FRAME],
    re: [f32; FRAME],
    im: [f32; FRAME],
    bands: [Band; BINS],
    seeded: bool,
    /// For how many frames it has listened to another device.
    learned: Option<u32>,
    frames_seen: usize,
    window_frames: u32,
}

impl Default for Suppressor {
    fn default() -> Self {
        let window: [f32; FRAME] =
            array::from_fn(|index| (0.5 - 0.5 * (TAU * index as f64 / FRAME as f64).cos()) as f32);
        let overlapped: f64 = window
            .iter()
            .step_by(BLOCK)
            .map(|it| f64::from(*it).powi(2))
            .sum();
        Self {
            enabled: true,
            window,
            scale: 1.0 / (FRAME as f64 * overlapped),
            input: [0.0; FRAME],
            output: [0.0; FRAME],
            re: [0.0; FRAME],
            im: [0.0; FRAME],
            bands: array::from_fn(|_| Band {
                power: 0.0,
                noise: 0.0,
                lowest: f32::INFINITY,
                lowest_before: f32::INFINITY,
                fresh: f32::INFINITY,
                gain: 1.0,
            }),
            learned: None,
            seeded: false,
            frames_seen: 0,
            window_frames: 0,
        }
    }
}

impl Suppressor {
    /// Once disabled, sound goes straight through. What it knows of the noise stays.
    pub fn enable(&mut self, enabled: bool) {
        if enabled && !self.enabled {
            self.input.fill(0.0);
            self.output.fill(0.0);
            self.frames_seen = 0;
        }
        self.enabled = enabled;
    }

    /// The sound comes from another device now, with a noise of its own. The web client starts
    /// anew there, and then takes a voice that is speaking for noise. Here what was known serves
    /// until the quietest moments of a whole window say what the new noise is.
    pub fn learn_anew(&mut self) {
        if self.seeded {
            self.learned = Some(0);
            self.bands
                .iter_mut()
                .for_each(|it| it.fresh = f32::INFINITY);
        }
    }

    fn learn(&mut self) {
        let Some(frames) = self.learned.as_mut() else {
            return;
        };
        *frames += 1;
        let is_learned = *frames >= SETTLING_FRAMES + NOISE_WINDOW_FRAMES;
        if *frames > SETTLING_FRAMES {
            for band in &mut self.bands {
                band.fresh = band.fresh.min(band.power);
                if is_learned {
                    band.noise = band.fresh;
                    (band.lowest, band.lowest_before) = (band.fresh, band.fresh);
                }
            }
        }
        if is_learned {
            self.learned = None;
            self.window_frames = 0;
        }
    }

    pub fn process(&mut self, samples: &[f32; BLOCK]) -> [f32; BLOCK] {
        if !self.enabled {
            return *samples;
        }
        self.input.copy_within(BLOCK.., 0);
        self.input[LATENCY..].copy_from_slice(samples);
        for ((re, sample), window) in self.re.iter_mut().zip(self.input).zip(self.window) {
            *re = (f64::from(sample) * f64::from(window)) as f32;
        }
        self.im.fill(0.0);
        transform(&mut self.re, &mut self.im, -TAU);
        self.attenuate();
        transform(&mut self.re, &mut self.im, TAU);

        self.output.copy_within(BLOCK.., 0);
        self.output[LATENCY..].fill(0.0);
        for ((sum, re), window) in self.output.iter_mut().zip(self.re).zip(self.window) {
            *sum = (f64::from(*sum) + f64::from(re) * f64::from(window) * self.scale) as f32;
        }
        array::from_fn(|index| self.output[index])
    }

    fn attenuate(&mut self) {
        self.frames_seen += 1;
        if self.frames_seen <= PRIMING_FRAMES {
            return;
        }
        let (mut power, mut noise) = (0.0, 0.0);
        for ((band, re), im) in self.bands.iter_mut().zip(self.re).zip(self.im) {
            let now = f64::from(re).powi(2) + f64::from(im).powi(2);
            band.power = if self.seeded {
                POWER_SMOOTHING * f64::from(band.power) + (1.0 - POWER_SMOOTHING) * now
            } else {
                now
            } as f32;
            power += f64::from(band.power);
            noise += f64::from(band.noise);
        }
        self.learn();
        // Somebody speaks: the estimate stays what it was before.
        let hold = self.seeded && power > noise * SPEECH_PRESENCE_RATIO;
        let mut rotate = false;
        if !hold {
            self.window_frames += 1;
            rotate = self.window_frames >= NOISE_WINDOW_FRAMES;
        }
        for band in &mut self.bands {
            if !hold {
                band.lowest = band.lowest.min(band.power);
                band.noise = band.lowest_before.min(band.lowest);
                if rotate {
                    band.lowest_before = band.lowest;
                    band.lowest = band.power;
                }
            }
            let above = f64::from(band.power) / (f64::from(band.noise) * NOISE_BIAS).max(TINY);
            let target = if above <= OVER_SUBTRACTION {
                SPECTRAL_FLOOR
            } else {
                SPECTRAL_FLOOR.max((above - OVER_SUBTRACTION) / above)
            };
            band.gain =
                (GAIN_SMOOTHING * f64::from(band.gain) + (1.0 - GAIN_SMOOTHING) * target) as f32;
        }
        self.seeded = true;
        if rotate {
            self.window_frames = 0;
        }
        for bin in 0..BINS {
            let gain = |bin: usize| f64::from(self.bands[bin].gain);
            let around = gain(bin.saturating_sub(1)) + gain(bin) + gain((bin + 1).min(BINS - 1));
            let gain = f64::from((around / 3.0) as f32);
            let mirror = (FRAME - bin) % FRAME;
            for one in [Some(bin), Some(mirror).filter(|it| *it != bin)] {
                let Some(one) = one else { continue };
                self.re[one] = (f64::from(self.re[one]) * gain) as f32;
                self.im[one] = (f64::from(self.im[one]) * gain) as f32;
            }
        }
    }
}

/// A Fourier transform in place, not scaled. `turn` is -τ, or τ to go back.
fn transform(re: &mut [f32; FRAME], im: &mut [f32; FRAME], turn: f64) {
    for index in 0..FRAME {
        let target = index.reverse_bits() >> (usize::BITS - FRAME.ilog2());
        if target > index {
            re.swap(index, target);
            im.swap(index, target);
        }
    }
    let mut span = 2;
    while span <= FRAME {
        let (step_im, step_re) = (turn / span as f64).sin_cos();
        for start in (0..FRAME).step_by(span) {
            let (mut turned_re, mut turned_im) = (1.0, 0.0);
            for a in start..start + span / 2 {
                let b = a + span / 2;
                let (b_re, b_im) = (f64::from(re[b]), f64::from(im[b]));
                let product_re = b_re * turned_re - b_im * turned_im;
                let product_im = b_re * turned_im + b_im * turned_re;
                re[b] = (f64::from(re[a]) - product_re) as f32;
                im[b] = (f64::from(im[a]) - product_im) as f32;
                re[a] = (f64::from(re[a]) + product_re) as f32;
                im[a] = (f64::from(im[a]) + product_im) as f32;
                (turned_re, turned_im) = (
                    turned_re * step_re - turned_im * step_im,
                    turned_re * step_im + turned_im * step_re,
                );
            }
        }
        span *= 2;
    }
}

/// The filter in front of it, which takes away rumble. With the suppressor off it stays,
/// below what anybody can hear.
pub struct HighPass {
    frequency: f64,
    /// The last two samples in, and the last two out.
    before: [f64; 4],
    factors: [f64; 3],
}

pub const ON_HZ: f64 = 90.0;
pub const OFF_HZ: f64 = 10.0;
/// In decibels, as Web Audio has it.
pub const Q: f64 = 0.7;
/// How fast the frequency nears its new value, in seconds.
const GLIDE: f64 = 0.05;
/// The filter is worked out again after so many samples while its frequency moves.
const STEP: usize = 16;

const fn hertz(on: bool) -> f64 {
    if on { ON_HZ } else { OFF_HZ }
}

impl HighPass {
    pub fn new(on: bool) -> Self {
        Self {
            frequency: hertz(on),
            before: [0.0; 4],
            factors: factors(hertz(on)),
        }
    }

    pub fn process(&mut self, samples: &mut [f32], on: bool) {
        let target = hertz(on);
        for samples in samples.chunks_mut(STEP) {
            if self.frequency != target {
                let left = (-(samples.len() as f64) / (GLIDE * f64::from(RATE))).exp();
                self.frequency = target + (self.frequency - target) * left;
                if (self.frequency - target).abs() < 0.01 {
                    self.frequency = target;
                }
                self.factors = factors(self.frequency);
            }
            let [b, a1, a2] = self.factors;
            for sample in samples {
                let [x1, x2, y1, y2] = self.before;
                let x = f64::from(*sample);
                let y = b * (x - 2.0 * x1 + x2) - a1 * y1 - a2 * y2;
                self.before = [x, x1, y, y1];
                *sample = y as f32;
            }
        }
    }
}

/// From the Web Audio specification: `b0`, `a1` and `a2`. The others follow from `b0`.
fn factors(frequency: f64) -> [f64; 3] {
    let (sin, cos) = (TAU * frequency / f64::from(RATE)).sin_cos();
    let alpha = sin / (2.0 * 10_f64.powf(Q / 20.0));
    let a0 = 1.0 + alpha;
    [(1.0 + cos) / 2.0 / a0, -2.0 * cos / a0, (1.0 - alpha) / a0]
}
