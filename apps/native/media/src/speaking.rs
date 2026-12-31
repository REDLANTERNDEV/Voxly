//! Whether the ring around the member lights: the web client's rule for audible sound, in
//! `apps/web/src/lib/voiceActivity.ts`. It shows whose microphone carries sound, a steady
//! hiss included. `tests/heard.rs` compares the two.

use crate::audio::RATE;

const ENTER: f64 = 0.0008;
/// Lower, so that a syllable that fades does not flicker.
const EXIT: f64 = 0.0005;
const RELEASE: u64 = 320;
const EVERY: u64 = 25;
/// What one look covers, which is more than the time between two.
pub const WINDOW: usize = 2048;

/// The rule itself. Times are in milliseconds.
#[derive(Default)]
pub struct Activity {
    speaking: bool,
    last_audible: u64,
}

impl Activity {
    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    pub fn update(&mut self, level: f64, now: u64) -> bool {
        if level >= if self.speaking { EXIT } else { ENTER } {
            self.speaking = true;
            self.last_audible = now;
        } else if self.speaking && now - self.last_audible >= RELEASE {
            self.speaking = false;
        }
        self.speaking
    }
}

/// The rule on sound as it arrives.
pub struct Listening {
    /// The last samples, each times itself. The oldest is at `next`.
    window: [f32; WINDOW],
    next: usize,
    until_look: usize,
    now: u64,
    activity: Activity,
}

const LOOK: usize = RATE as usize / 1000 * EVERY as usize;

impl Default for Listening {
    fn default() -> Self {
        Self {
            window: [0.0; WINDOW],
            next: 0,
            until_look: LOOK,
            now: 0,
            activity: Activity::default(),
        }
    }
}

impl Listening {
    pub fn is_speaking(&self) -> bool {
        self.activity.is_speaking()
    }

    /// `gain` is what the sound is made louder by after this. While there is none, nobody
    /// hears it, and the member does not speak.
    pub fn hear(&mut self, samples: &[f32], gain: Option<f32>) -> bool {
        for sample in samples {
            self.window[self.next] = sample * sample;
            self.next = (self.next + 1) % WINDOW;
            self.until_look -= 1;
            if self.until_look == 0 {
                self.until_look = LOOK;
                self.now += EVERY;
                let Some(gain) = gain else {
                    self.activity = Activity::default();
                    continue;
                };
                let energy: f64 = self.window.iter().map(|it| f64::from(*it)).sum();
                let level = (energy / WINDOW as f64).sqrt() * f64::from(gain);
                self.activity.update(level, self.now);
            }
        }
        gain.is_some() && self.is_speaking()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_was_muted_while_speaking_does_not_speak_as_they_come_back() {
        let mut listening = Listening::default();
        assert!(listening.hear(&[0.1; LOOK * 4], Some(1.0)));
        assert!(!listening.hear(&[0.0; LOOK * 40], None));
        assert!(!listening.hear(&[0.0; LOOK / 2], Some(1.0)));
    }
}
