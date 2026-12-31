//! The short sounds that say what happened, as the web client's files hold them.

use anyhow::{Context, Result, ensure};

use crate::audio::RATE;

/// The samples of a 16-bit WAV file with one channel, at the rate of a call.
pub(crate) fn decode(file: &[u8]) -> Result<Vec<i16>> {
    ensure!(file.get(..4) == Some(b"RIFF") && file.get(8..12) == Some(b"WAVE"));
    let mut rest = &file[12..];
    let mut rate = None;
    loop {
        let (head, more) = rest.split_first_chunk::<8>().context("no sound in it")?;
        let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let part = more.get(..length).context("cut short")?;
        match &head[..4] {
            b"fmt " => {
                let number = |at: usize| part.get(at..at + 2).map(|it| [it[0], it[1]]);
                let [format, channels, bits] =
                    [0, 2, 14].map(|at| number(at).map(u16::from_le_bytes));
                ensure!((format, channels, bits) == (Some(1), Some(1), Some(16)));
                let bytes = part.get(4..8).context("no rate")?.try_into()?;
                rate = Some(u32::from_le_bytes(bytes)).filter(|rate| *rate > 0);
            }
            b"data" => {
                let samples = part.as_chunks::<2>().0.iter();
                let samples: Vec<_> = samples.map(|it| i16::from_le_bytes(*it)).collect();
                return Ok(at_the_rate_of_a_call(&samples, rate.context("no format")?));
            }
            _ => {}
        }
        // Parts begin at even places.
        rest = more.get(length.next_multiple_of(2)..).unwrap_or_default();
    }
}

/// Along a curve through the four samples around each place. The cues have nothing high
/// enough to need more.
fn at_the_rate_of_a_call(samples: &[i16], rate: u32) -> Vec<i16> {
    let sample = |at: isize| {
        let at = usize::try_from(at).ok().and_then(|at| samples.get(at));
        at.map_or(0.0, |sample| f64::from(*sample))
    };
    let step = f64::from(rate) / f64::from(RATE);
    let length = (samples.len() as f64 / step) as usize;
    let between = |index: usize| {
        let place = index as f64 * step;
        let (at, part) = (place as isize, place.fract());
        let [a, b, c, d] = [-1, 0, 1, 2].map(|next| sample(at + next));
        let curve = [
            b,
            (c - a) / 2.0,
            a - 2.5 * b + 2.0 * c - d / 2.0,
            (d - a) / 2.0 + 1.5 * (b - c),
        ];
        let value = curve[0] + part * (curve[1] + part * (curve[2] + part * curve[3]));
        value.round().clamp(-32_768.0, 32_767.0) as i16
    };
    (0..length).map(between).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::tone;

    fn file(rate: u32, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|it| it.to_le_bytes()).collect();
        let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        file.extend(rate.to_le_bytes());
        file.extend((rate * 2).to_le_bytes());
        file.extend([2, 0, 16, 0]);
        // One that says nothing about the sound, of an odd length.
        file.extend(b"LIST\x03\0\0\0abc\0data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        file
    }

    #[test]
    fn a_file_keeps_its_length_and_its_pitch() {
        // 600 Hz at half the rate of a call is what 300 Hz is at the whole.
        let sound = decode(&file(24_000, &tone(600.0, 9000.0, 4800))).unwrap();
        assert_eq!(sound.len(), 9600);
        let expected = tone(300.0, 9000.0, 9600);
        // The curve has nothing to lean on at either end.
        let all = sound.iter().zip(expected).enumerate();
        for (index, (ours, theirs)) in all.take(9590).skip(4) {
            assert!((ours - theirs).abs() < 20, "{index}: {ours}, not {theirs}");
        }
    }

    #[test]
    fn what_is_no_such_file_is_refused() {
        assert!(decode(b"").is_err());
        assert!(decode(b"RIFF\0\0\0\0WAVE").is_err());
        let whole = file(24_000, &[1, 2, 3]);
        assert!(decode(&whole[..whole.len() - 1]).is_err());
    }
}
