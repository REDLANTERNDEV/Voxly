//! The suppressor and the speaking rule, against what the web client's own code answers.
//!
//! `web/heard.json` is written by `npm run export:native -w @voxly/web`, which runs the real
//! worklet and the real rule. The web's tests fail when it is out of date, and these fail
//! when the Rust copies answer differently.

use serde::Deserialize;
use voxly_media::{
    speaking::{Activity, Listening, WINDOW},
    suppressor::{BLOCK, HighPass, OFF_HZ, ON_HZ, Q, Suppressor},
};

const RATE: usize = 48_000;

#[derive(Deserialize)]
struct Heard {
    suppressor: Answers,
    #[serde(rename = "highPass")]
    high_pass: Values,
    speaking: Cases,
}

#[derive(Deserialize)]
struct Values {
    on: f64,
    off: f64,
    q: f64,
}

#[derive(Deserialize)]
struct Answers {
    every: usize,
    parts: Vec<Part>,
    answers: Vec<i32>,
}

#[derive(Deserialize)]
struct Part {
    blocks: usize,
    enabled: bool,
    #[serde(flatten)]
    signal: Signal,
}

#[derive(Deserialize)]
struct Signal {
    noise: Option<Noise>,
    speech: Option<f64>,
    hum: Option<f64>,
    whistle: Option<f64>,
}

#[derive(Deserialize)]
struct Noise {
    amplitude: f64,
    seed: i64,
}

#[derive(Deserialize)]
struct Cases {
    window: usize,
    rule: Vec<RuleCase>,
    signals: Vec<SignalCase>,
}

#[derive(Deserialize)]
struct RuleCase {
    name: String,
    levels: Vec<(u64, u64, f64)>,
    changes: Vec<(u64, bool)>,
}

#[derive(Deserialize)]
struct SignalCase {
    name: String,
    seconds: Vec<Option<Signal>>,
    volume: f32,
    changes: Vec<(u64, bool)>,
}

fn heard() -> Heard {
    serde_json::from_str(include_str!("web/heard.json")).unwrap()
}

/// `noise` and `speech` of the web's `test/suppressorSignals.ts`, and a hum. The
/// web's numbers are all 64-bit until a sample is stored.
fn signal(length: usize, signal: Option<&Signal>) -> Vec<f32> {
    let mut samples = vec![0_f32; length];
    let Some(signal) = signal else { return samples };
    if let Some(noise) = &signal.noise {
        let mut state = noise.seed;
        for sample in &mut samples {
            // Past 2^53 JavaScript rounds, before it takes the low bits.
            state = (state as f64 * 1_103_515_245.0 + 12_345.0) as i64 & 0x7fff_ffff;
            *sample = ((state as f64 / f64::from(0x7fff_ffff)) * 2.0 - 1.0) as f32
                * noise.amplitude as f32;
        }
    }
    let [speech, hum, whistle] =
        [signal.speech, signal.hum, signal.whistle].map(Option::unwrap_or_default);
    for (index, sample) in samples.iter_mut().enumerate() {
        let time = index as f64 / RATE as f64;
        let tone = |frequency: f64| (std::f64::consts::TAU * frequency * time).sin();
        let carrier = tone(220.0) + 0.6 * tone(440.0) + 0.3 * tone(880.0);
        *sample += (carrier * tone(3.0).max(0.0) * speech) as f32;
        *sample += (tone(150.0) * hum) as f32;
        *sample += (tone(2000.0) * whistle) as f32;
    }
    samples
}

/// In steps of 16-bit sound, the finest difference a call can carry. The answers are kept in
/// whole ones, which is half a step at most. Both sides store 32-bit numbers and calculate with
/// 64, so all that is left is the last digit of a sine: a hundredth covers it.
const TOLERANCE: f32 = 0.51;

#[test]
fn the_suppressor_gives_what_the_web_worklet_gives() {
    let Answers {
        every,
        parts,
        answers,
    } = heard().suppressor;
    let mut suppressor = Suppressor::default();
    let (mut kept, mut answers) = (0, answers.as_chunks::<BLOCK>().0.iter());
    let (mut block, mut furthest) = (0, 0_f32);
    for part in &parts {
        suppressor.enable(part.enabled);
        let input = signal(part.blocks * BLOCK, Some(&part.signal));
        for samples in input.as_chunks::<BLOCK>().0 {
            let output = suppressor.process(samples);
            block += 1;
            if block % every != 0 {
                continue;
            }
            for (ours, theirs) in output.iter().zip(answers.next().unwrap()) {
                furthest = furthest.max((ours * 32_768.0 - *theirs as f32).abs());
            }
            kept += 1;
        }
    }
    assert!(kept > 80 && answers.next().is_none());
    assert!(
        furthest <= TOLERANCE,
        "{furthest} steps of 16-bit sound apart"
    );
}

#[test]
fn speaking_starts_and_stops_when_the_web_says() {
    for case in heard().speaking.rule {
        let (mut activity, mut changes) = (Activity::default(), Vec::new());
        for (from, to, level) in case.levels {
            for now in (from..to).step_by(25) {
                let was = activity.is_speaking();
                if activity.update(level, now) != was {
                    changes.push((now, !was));
                }
            }
        }
        assert_eq!(changes, case.changes, "{}", case.name);
    }
}

#[test]
fn speaking_follows_real_sound_as_the_web_does() {
    let cases = heard().speaking.signals;
    assert!(cases.iter().any(|case| case.volume == 0.0));
    for case in cases {
        let (mut listening, mut changes) = (Listening::default(), Vec::new());
        let mut milliseconds = 0;
        for part in &case.seconds {
            // Blocks as long as a call's, which are not as long as the web's.
            for block in signal(RATE, part.as_ref()).chunks(RATE / 200) {
                let was = listening.is_speaking();
                milliseconds += 5;
                if listening.hear(block, Some(case.volume / 100.0)) != was {
                    changes.push((milliseconds, !was));
                }
            }
        }
        assert_eq!(changes, case.changes, "{}", case.name);
    }
}

/// What else the two have to agree on.
#[test]
fn the_high_pass_and_the_window_are_set_as_on_the_web() {
    let Heard {
        high_pass,
        speaking,
        ..
    } = heard();
    assert_eq!(
        (high_pass.on, high_pass.off, high_pass.q),
        (ON_HZ, OFF_HZ, Q)
    );
    assert_eq!(speaking.window, WINDOW);
}

/// Read back from an `OfflineAudioContext` in Chromium: a wave from 0.5 to -0.25, 240 times a
/// second, through a high-pass with the web client's Q. The numbers are samples and what they
/// were.
#[test]
fn the_high_pass_is_the_web_audio_one() {
    let turned = 4800;
    let run = |from: bool, to: bool| {
        let mut filter = HighPass::new(from);
        let mut samples: Vec<f32> = (0..24_000)
            .map(|index| if index % 200 < 100 { 0.5 } else { -0.25 })
            .collect();
        filter.process(&mut samples[..turned], from);
        filter.process(&mut samples[turned..], to);
        samples
    };
    let near = |found: &[f32], expected: &[(usize, f32)], by: f32| {
        for (index, value) in expected {
            let found = found[*index];
            assert!((found - value).abs() < by, "{index}: {found}, not {value}");
        }
    };
    let on = [
        (0, 0.497_280_3),
        (99, 0.016_832),
        (100, -0.732_587_6),
        (1000, 0.605_432_6),
        (5500, -0.604_470_3),
        (23_999, -0.145_615_9),
    ];
    near(&run(true, true), &on, 1e-4);
    let off = [
        (0, 0.499_698),
        (99, 0.439_478_6),
        (100, -0.310_679_3),
        (1000, 0.379_131_7),
        (5500, -0.394_089),
        (23_999, -0.352_548_4),
    ];
    near(&run(false, false), &off, 1e-4);
    // The change takes the same time. Chromium works it out for every sample, and this one
    // less often.
    let on_later = [
        (4900, -0.391_166_1),
        (7000, 0.512_249_35),
        (12_000, 0.591_962_8),
    ];
    near(&run(false, true), &on_later, 5e-3);
    let off_later = [
        (4900, -0.602_364_3),
        (7000, 0.471_978_3),
        (12_000, 0.406_453_1),
    ];
    near(&run(true, false), &off_later, 5e-3);
}
