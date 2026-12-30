//! The devices of this computer, through the interfaces of its operating system.

use std::{any::Any, collections::VecDeque, time::Duration};

use cpal::{
    ErrorKind, SampleFormat,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use libwebrtc::native::audio_resampler::AudioResampler;
use voxly_platform::microphone;

use super::{Computer, End, Line, Unheard};
use crate::audio::{MONO, RATE, STEREO};

const WAIT: Option<Duration> = Some(Duration::from_secs(2));

pub struct System;

fn chosen(end: End) -> Option<cpal::Device> {
    let host = cpal::default_host();
    match end {
        End::Microphone => host.default_input_device(),
        End::Speakers => host.default_output_device(),
    }
}

impl Computer for System {
    fn chosen(&self, end: End) -> Option<String> {
        Some(chosen(end)?.id().ok()?.to_string())
    }

    fn open(&self, line: Line) -> Result<Box<dyn Any>, Unheard> {
        let device = chosen(line.end).ok_or(Unheard::Missing)?;
        // Windows may also open it and give silence.
        if line.end == End::Microphone && microphone::is_refused() {
            return Err(Unheard::Refused);
        }
        let end = line.end;
        let stream = match end {
            End::Microphone => open_input(&device, line),
            End::Speakers => open_output(&device, line),
        };
        match stream {
            Ok(stream) => Ok(Box::new(stream)),
            Err(error) => {
                log::warn!("{end:?}: {error}");
                Err(match error.kind() {
                    ErrorKind::PermissionDenied => Unheard::Refused,
                    ErrorKind::DeviceNotAvailable => Unheard::Missing,
                    _ => Unheard::Unavailable,
                })
            }
        }
    }

    fn every(&self) -> Duration {
        Duration::from_secs(1)
    }
}

/// What a stream says while it runs. Not all of it ends the stream.
fn failed(line: Line) -> impl FnMut(cpal::Error) + Send + 'static {
    move |error| {
        log::warn!("{:?}: {error}", line.end);
        let goes_on = matches!(
            error.kind(),
            ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied | ErrorKind::Xrun
        );
        if !goes_on {
            line.ended();
        }
    }
}

fn open_output(device: &cpal::Device, line: Line) -> Result<cpal::Stream, cpal::Error> {
    let config = device.default_output_config()?.config();
    let (channels, rate) = (usize::from(config.channels), config.sample_rate);
    let mut resampler = AudioResampler::default();
    let mut ready = VecDeque::<i16>::new();
    let mut block = [0_i16; STEREO];
    let failed = failed(line.clone());
    let play = move |out: &mut [f32], _: &_| {
        if !line.is_current() {
            out.fill(0.0);
            return;
        }
        for frame in out.chunks_mut(channels) {
            if ready.is_empty() {
                line.shared.play_block(&mut block);
                let block = resampler.remix_and_resample(&block, MONO as u32, 2, RATE, 2, rate);
                ready.extend(block);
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
    };
    let stream = device.build_output_stream::<f32, _, _>(config, play, failed, WAIT)?;
    stream.play()?;
    Ok(stream)
}

fn open_input(device: &cpal::Device, line: Line) -> Result<cpal::Stream, cpal::Error> {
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
    let failed = failed(line.clone());
    // Microphones report in many layouts, so the frame is folded to one channel first.
    let mut take = move |mono: f32| {
        held.push((mono.clamp(-1.0, 1.0) * 32_767.0) as i16);
        if held.len() == chunk {
            let resampled = resampler.remix_and_resample(&held, chunk as u32, 1, rate, 1, RATE);
            let count = resampled.len().min(MONO);
            block[..count].copy_from_slice(&resampled[..count]);
            if line.is_current() {
                line.shared.record_block(&mut block);
            }
            held.clear();
        }
    };
    let stream = match supported.sample_format() {
        SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
            config,
            move |data, _| {
                for frame in data.chunks(channels) {
                    let sum: f32 = frame.iter().map(|it| f32::from(*it) / 32_768.0).sum();
                    take(sum / channels as f32);
                }
            },
            failed,
            WAIT,
        )?,
        _ => device.build_input_stream::<f32, _, _>(
            config,
            move |data, _| {
                for frame in data.chunks(channels) {
                    take(frame.iter().sum::<f32>() / channels as f32);
                }
            },
            failed,
            WAIT,
        )?,
    };
    stream.play()?;
    Ok(stream)
}
