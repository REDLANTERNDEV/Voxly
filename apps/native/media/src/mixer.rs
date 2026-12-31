//! Everything the member hears, in one place: the others, shares, their own microphone while
//! they test it, and the cues. Volume above 100% is ordinary gain here, so no member's sound
//! ever moves to a different path to be louder.

use std::{
    array,
    collections::{HashMap, VecDeque},
    mem,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    audio::{MONO, STEREO, soft_limit},
    microphone::JOIN,
};

/// Buffered before a source is first heard, and what it returns to when it runs late.
const TARGET_BLOCKS: usize = 3;
const MAX_BLOCKS: usize = 10;
/// The most that anything is made louder, whatever its own level and the general one make.
pub(crate) const LOUDEST: f32 = 2.0;
/// Many boosted voices together are turned down to this, which leaves their shape alone. What
/// is above it is only what comes in the first instant of a loud sound.
const CEILING: f32 = 30_000.0;
/// How fast it is turned down, and up again, in samples.
const DOWN: f32 = 48.0;
const UP: f32 = 9_600.0;
/// How long a cue may wait for the speakers to open.
const LATE: Duration = Duration::from_secs(1);
/// The member's own microphone, while they listen to it. Others are numbered from 1.
const OWN: u64 = 0;

#[derive(Default)]
struct Source {
    samples: VecDeque<i16>,
    gain: f32,
    /// A member's microphone, which deafen silences. A share's sound is not.
    voice: bool,
    silenced: bool,
    playing: bool,
    /// The last of it, left and right.
    last: [f32; 2],
    /// What comes next does not follow what came last: sound was missing, or too much.
    is_torn: bool,
    /// What it was last heard with. A new one starts with what it is given.
    heard_with: Option<f32>,
    /// It fades out and is gone.
    is_over: bool,
}

struct Cue {
    asked: Instant,
    samples: Arc<[i16]>,
    next: usize,
    gain: f32,
}

pub(crate) struct Mixer {
    sources: HashMap<u64, Source>,
    cues: Vec<Cue>,
    pub deafened: bool,
    /// The general output level. Cues have a level of their own.
    pub output: f32,
    /// What everything is turned down by so that it fits.
    limit: f32,
}

impl Default for Mixer {
    fn default() -> Self {
        Self {
            sources: HashMap::new(),
            cues: Vec::new(),
            deafened: false,
            output: 1.0,
            limit: 1.0,
        }
    }
}

impl Mixer {
    pub fn add(&mut self, id: u64, voice: bool) {
        let source = Source {
            gain: 1.0,
            voice,
            ..Default::default()
        };
        self.sources.insert(id, source);
    }

    /// Whether the member hears their own microphone.
    pub fn listen(&mut self, on: bool) {
        if on {
            self.add(OWN, false);
        } else {
            self.end(OWN);
        }
    }

    pub fn end(&mut self, id: u64) {
        if let Some(source) = self.sources.get_mut(&id) {
            source.is_over = true;
        }
    }

    /// There are no speakers, so nothing fades.
    pub fn forget_what_is_over(&mut self) {
        self.sources.retain(|_, source| !source.is_over);
        self.cues.clear();
    }

    pub fn set_gain(&mut self, id: u64, gain: f32) {
        if let Some(source) = self.sources.get_mut(&id) {
            source.gain = gain.clamp(0.0, LOUDEST);
        }
    }

    pub fn silence(&mut self, id: u64, silenced: bool) {
        if let Some(source) = self.sources.get_mut(&id) {
            source.silenced = silenced;
        }
    }

    pub fn is_silenced(&self, id: u64) -> bool {
        self.sources.get(&id).is_some_and(|it| it.silenced)
    }

    pub fn cue(&mut self, samples: Arc<[i16]>, gain: f32) {
        self.cues.push(Cue {
            asked: Instant::now(),
            samples,
            next: 0,
            gain: gain.clamp(0.0, 1.0),
        });
    }

    /// What was to be heard while there were no speakers would come all at once now.
    pub fn forget_late_cues(&mut self, now: Instant) {
        let is_late = |cue: &Cue| now.duration_since(cue.asked) > LATE;
        self.cues.retain(|cue| cue.next > 0 || !is_late(cue));
    }

    pub fn push_own(&mut self, samples: &[i16]) {
        if self.sources.contains_key(&OWN) {
            for sample in samples.as_chunks::<MONO>().0 {
                let both: [i16; STEREO] = array::from_fn(|index| sample[index / 2]);
                self.push(OWN, &both);
            }
        }
    }

    pub fn push(&mut self, id: u64, samples: &[i16]) {
        let Some(source) = self.sources.get_mut(&id).filter(|it| !it.is_over) else {
            return;
        };
        source.samples.extend(samples);
        // The sender's clock and this machine's drift apart; late sound is worse than a skip.
        if source.samples.len() > MAX_BLOCKS * STEREO {
            let extra = source.samples.len() - TARGET_BLOCKS * STEREO;
            source.samples.drain(..extra);
            source.is_torn |= source.playing;
        }
    }

    /// Ten milliseconds of everyone, stereo.
    pub fn mix(&mut self, out: &mut [i16; STEREO]) {
        let mut sum = [0_f32; STEREO];
        let (deafened, output) = (self.deafened, self.output);
        self.sources.retain(|_, source| {
            let gain = if source.silenced || source.is_over || (deafened && source.voice) {
                0.0
            } else {
                (source.gain * output).clamp(0.0, LOUDEST)
            };
            let from = source.heard_with.replace(gain).unwrap_or(gain);
            if !source.playing {
                source.playing = source.samples.len() >= TARGET_BLOCKS * STEREO;
            }
            let ran_dry = source.playing && source.samples.len() < STEREO;
            if ran_dry {
                source.playing = false;
                source.is_torn = true;
            }
            if source.playing || ran_dry {
                let is_torn = mem::replace(&mut source.is_torn, ran_dry);
                let before = source.last;
                for (index, sum) in sum.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let mut now = [0.0; 2];
                    if !ran_dry {
                        now = [(); 2].map(|()| source.samples.pop_front().map_or(0.0, f32::from));
                    }
                    source.last = now;
                    if is_torn && index < JOIN {
                        let part = (index + 1) as f32 / JOIN as f32;
                        now = [0, 1].map(|side| before[side] + (now[side] - before[side]) * part);
                    }
                    let part = (index + 1) as f32 / (STEREO / 2) as f32;
                    let gain = from + (gain - from) * part;
                    sum[0] += now[0] * gain;
                    sum[1] += now[1] * gain;
                }
            }
            !source.is_over
        });
        self.cues.retain_mut(|cue| {
            let samples = &cue.samples[cue.next..];
            for (pair, sample) in sum.as_chunks_mut::<2>().0.iter_mut().zip(samples) {
                let sample = f32::from(*sample) * cue.gain;
                pair[0] += sample;
                pair[1] += sample;
            }
            cue.next = (cue.next + STEREO / 2).min(cue.samples.len());
            cue.next < cue.samples.len()
        });
        self.limit(&mut sum);
        for (sample, total) in out.iter_mut().zip(sum) {
            *sample = soft_limit(total);
        }
    }

    fn limit(&mut self, sum: &mut [f32; STEREO]) {
        let loudest = sum.iter().fold(CEILING, |most, it| most.max(it.abs()));
        let fits = CEILING / loudest;
        let down = (self.limit - fits).max(0.0) / DOWN;
        for pair in sum.as_chunks_mut::<2>().0 {
            self.limit = if self.limit > fits {
                (self.limit - down).max(fits)
            } else {
                (self.limit + 1.0 / UP).min(fits)
            };
            pair[0] *= self.limit;
            pair[1] *= self.limit;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{is_smooth, tone};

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

    /// What is heard of `voices` tones on the left, with a change before each block.
    fn heard(
        mixer: &mut Mixer,
        voices: u64,
        amplitude: f32,
        blocks: usize,
        change: impl Fn(&mut Mixer, usize),
    ) -> Vec<i16> {
        (1..=voices).for_each(|id| mixer.add(id, true));
        let sound = tone(300.0, amplitude, (blocks + TARGET_BLOCKS) * MONO);
        let sound: Vec<_> = sound.iter().flat_map(|it| [*it; 2]).collect();
        let (first, rest) = sound.split_at((TARGET_BLOCKS - 1) * STEREO);
        (1..=voices).for_each(|id| mixer.push(id, first));
        let mut all = Vec::new();
        for (index, block) in rest.as_chunks::<STEREO>().0.iter().take(blocks).enumerate() {
            change(mixer, index);
            (1..=voices).for_each(|id| mixer.push(id, block));
            let mut out = [0; STEREO];
            mixer.mix(&mut out);
            assert!(out.as_chunks::<2>().0.iter().all(|pair| pair[0] == pair[1]));
            all.extend(out.iter().step_by(2));
        }
        all
    }

    fn loudest(samples: &[i16]) -> i32 {
        samples.iter().map(|it| i32::from(*it).abs()).max().unwrap()
    }

    #[test]
    fn levels_multiply_change_smoothly_and_end_at_twice() {
        let mut mixer = Mixer::default();
        let out = heard(&mut mixer, 1, 9000.0, 60, |mixer, block| match block {
            10 => mixer.set_gain(1, 2.0),
            20 => mixer.output = 0.5,
            30 => mixer.output = 2.0,
            40 => mixer.deafened = true,
            50 => (mixer.deafened, mixer.output) = (false, 0.0),
            _ => {}
        });
        is_smooth(&out, 300.0, 18_000.0);
        let at = |block: usize| loudest(&out[(block + 2) * MONO..(block + 9) * MONO]);
        let all = [0, 10, 20, 30, 40, 50].map(at);
        for (found, expected) in all.into_iter().zip([9000, 18_000, 9000, 18_000, 0, 0]) {
            assert!((found - expected).abs() < 30, "{all:?}");
        }
    }

    /// Cut off at the top, a sine would have the same sample many times in a row.
    #[test]
    fn many_boosted_people_never_clip() {
        let mut mixer = Mixer {
            output: 2.0,
            ..Default::default()
        };
        let out = heard(&mut mixer, 6, 20_000.0, 60, |mixer, _| {
            (1..=6).for_each(|id| mixer.set_gain(id, 2.0));
        });
        let settled = &out[MONO..];
        assert!((28_000..32_000).contains(&loudest(settled)));
        let same = settled.chunk_by(|a, b| a == b).map(<[i16]>::len).max();
        assert!(same <= Some(6), "{same:?} samples in a row are the same");
        // What is left of it once the best sine is taken away.
        let ideal: Vec<f32> = tone(300.0, 10_000.0, settled.len())
            .iter()
            .map(|it| f32::from(*it))
            .collect();
        let sum = |of: &dyn Fn(usize) -> f32| (0..ideal.len()).map(of).sum::<f32>();
        let scale = sum(&|at| f32::from(settled[at]) * ideal[at]) / sum(&|at| ideal[at].powi(2));
        let rest = sum(&|at| (f32::from(settled[at]) - ideal[at] * scale).powi(2));
        let all = sum(&|at| f32::from(settled[at]).powi(2));
        assert!((rest / all).sqrt() < 0.05, "{}", (rest / all).sqrt());
    }

    #[test]
    fn a_quiet_moment_after_a_loud_one_is_turned_up_without_a_click() {
        let mut mixer = Mixer::default();
        let out = heard(&mut mixer, 6, 9000.0, 60, |mixer, block| {
            let gain = if (20..30).contains(&block) { 2.0 } else { 0.2 };
            (1..=6).for_each(|id| mixer.set_gain(id, gain));
        });
        is_smooth(&out, 300.0, 30_000.0);
        assert!((10_700..10_900).contains(&loudest(&out[55 * MONO..])));
    }

    /// Its stream stops for a while, and then brings too much at once.
    #[test]
    fn sound_that_runs_dry_or_over_makes_no_click() {
        let mut mixer = Mixer::default();
        mixer.add(1, true);
        // In parts that are not whole waves.
        let sound = tone(310.0, 9000.0, 60 * MONO);
        let sound: Vec<_> = sound.iter().flat_map(|it| [*it; 2]).collect();
        let mut blocks = sound.as_chunks::<STEREO>().0.iter();
        let mut all = Vec::new();
        for arrives in [3, 1, 1, 0, 0, 0, 0, 0, 2, 2, 1, 1, 1, 9, 9, 1, 1, 1] {
            for block in blocks.by_ref().take(arrives) {
                mixer.push(1, block);
            }
            let mut out = [0; STEREO];
            mixer.mix(&mut out);
            all.extend(out.iter().step_by(2));
        }
        is_smooth(&all, 310.0, 9000.0);
        assert_eq!(loudest(&all[6 * MONO..8 * MONO]), 0);
        assert!(loudest(&all[17 * MONO..]) > 8900);
    }

    #[test]
    fn whoever_goes_fades_and_leaves_nothing() {
        let mut mixer = Mixer::default();
        let out = heard(&mut mixer, 1, 9000.0, 20, |mixer, block| {
            if block == 10 {
                mixer.end(1);
            }
        });
        is_smooth(&out, 300.0, 9000.0);
        assert!(mixer.sources.is_empty());
        assert_eq!(loudest(&out[11 * MONO..]), 0);
    }

    #[test]
    fn the_member_hears_themselves_only_while_they_listen() {
        let mut mixer = Mixer {
            deafened: true,
            ..Default::default()
        };
        let mut out = [0; STEREO];
        mixer.push_own(&[1000; MONO * TARGET_BLOCKS]);
        mixer.mix(&mut out);
        assert_eq!(out, [0; STEREO]);
        mixer.listen(true);
        mixer.push_own(&[1000; MONO * TARGET_BLOCKS]);
        mixer.mix(&mut out);
        assert_eq!(out, [1000; STEREO]);
        mixer.listen(false);
        mixer.mix(&mut out);
        mixer.mix(&mut out);
        assert_eq!(out, [0; STEREO]);
    }

    #[test]
    fn a_cue_that_waited_for_speakers_too_long_is_not_played() {
        let mut mixer = Mixer::default();
        let now = Instant::now();
        mixer.cue(vec![1000; MONO].into(), 1.0);
        // Opening them takes a moment, and that is no reason to miss it.
        mixer.forget_late_cues(now + LATE / 2);
        let mut out = [0; STEREO];
        mixer.mix(&mut out);
        assert_eq!(out, [1000; STEREO]);
        mixer.cue(vec![1000; MONO].into(), 1.0);
        mixer.forget_late_cues(Instant::now() + LATE * 2);
        mixer.mix(&mut out);
        assert_eq!(out, [0; STEREO]);
    }

    #[test]
    fn a_cue_has_its_own_level_whatever_else_is_heard() {
        let mut mixer = Mixer {
            deafened: true,
            output: 0.0,
            ..Default::default()
        };
        mixer.cue(vec![1000; MONO + 10].into(), 0.7);
        let mut out = [0; STEREO];
        mixer.mix(&mut out);
        assert_eq!(out, [700; STEREO]);
        mixer.mix(&mut out);
        assert_eq!((out[19], out[20]), (700, 0));
        assert!(mixer.cues.is_empty());
    }
}
