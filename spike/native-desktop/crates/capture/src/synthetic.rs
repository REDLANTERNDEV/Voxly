//! A moving test picture and a tone, so sharing can be tried without Windows.

use std::{
    f32::consts::TAU,
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;

use crate::{OnEnd, OnPicture, OnSamples, Picture, Running, SOUND_RATE, Sound, Source, SourceKind};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;

pub fn sources() -> Vec<Source> {
    vec![
        Source {
            kind: SourceKind::Screen,
            handle: 1,
            name: "Test picture".into(),
            program: None,
            process_id: None,
            minimized: false,
        },
        Source {
            kind: SourceKind::Window,
            handle: 2,
            name: "Test game".into(),
            program: Some("game.exe".into()),
            process_id: Some(1),
            minimized: false,
        },
    ]
}

pub fn start_preview(source: &Source, on_picture: OnPicture) -> Result<Running> {
    start(source, on_picture, Box::new(|| {}))
}

pub fn start(_: &Source, mut on_picture: OnPicture, _: OnEnd) -> Result<Running> {
    let (running, stop) = Running::new();
    thread::Builder::new()
        .name("test-picture".into())
        .spawn(move || {
            let mut pixels = vec![0_u8; (WIDTH * HEIGHT * 4) as usize];
            let started = Instant::now();
            let mut number = 0_u32;
            while !stop.load(Ordering::Acquire) {
                draw(&mut pixels, number);
                on_picture(Picture {
                    pixels: &pixels,
                    stride: WIDTH * 4,
                    width: WIDTH,
                    height: HEIGHT,
                });
                number += 1;
                let next = started + Duration::from_nanos(33_333_333) * number;
                thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        })?;
    Ok(running)
}

/// Scrolling bars with a block that crosses them: motion an encoder has to work for.
fn draw(pixels: &mut [u8], number: u32) {
    let block = (number * 12) % (WIDTH - 200);
    for (y, row) in pixels
        .as_chunks_mut::<{ (WIDTH * 4) as usize }>()
        .0
        .iter_mut()
        .enumerate()
    {
        let y = y as u32;
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = x as u32;
            *pixel = if (block..block + 200).contains(&x) && (440..640).contains(&y) {
                [40, 220, 255, 255]
            } else {
                let band = (x + y / 2 + number * 4) as u8;
                [band, band.wrapping_mul(3), 90, 255]
            };
        }
    }
}

pub fn start_sound(sound: Sound, mut on_samples: OnSamples) -> Result<Running> {
    let (running, stop) = Running::new();
    let pitch = if matches!(sound, Sound::Only(_)) {
        660.0
    } else {
        440.0
    };
    thread::Builder::new()
        .name("test-tone".into())
        .spawn(move || {
            let started = Instant::now();
            let mut block = 0_u32;
            let mut samples = [0_i16; 960];
            while !stop.load(Ordering::Acquire) {
                for (index, pair) in samples.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let time = (block * 480 + index as u32) as f32 / SOUND_RATE as f32;
                    *pair = [((time * pitch * TAU).sin() * 6_000.0) as i16; 2];
                }
                on_samples(&samples);
                block += 1;
                let next = started + Duration::from_millis(10) * block;
                thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        })?;
    Ok(running)
}
