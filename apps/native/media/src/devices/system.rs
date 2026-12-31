//! The devices of this computer, through the interfaces of its operating system.

use std::{any::Any, collections::VecDeque, time::Duration};

use cpal::{
    ErrorKind, SampleFormat,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use libwebrtc::native::audio_resampler::AudioResampler;
use voxly_platform::microphone;

use super::{Computer, Device, End, Line, Outlet, Unheard};
use crate::audio::{MONO, RATE, STEREO};

const WAIT: Option<Duration> = Some(Duration::from_secs(2));

pub struct System;

/// The one with that ID, if it can be used now.
fn find(end: End, id: &str) -> Option<cpal::Device> {
    let device = cpal::default_host().device_by_id(&id.parse().ok()?)?;
    has(&device, end).then_some(device)
}

fn has(device: &cpal::Device, end: End) -> bool {
    match end {
        End::Microphone => device.supports_input(),
        End::Speakers => device.supports_output(),
    }
}

impl Computer for System {
    fn chosen(&self, end: End) -> Option<String> {
        let host = cpal::default_host();
        let device = match end {
            End::Microphone => host.default_input_device(),
            End::Speakers => host.default_output_device(),
        };
        Some(device?.id().ok()?.to_string())
    }

    fn is_there(&self, end: End, id: &str) -> bool {
        find(end, id).is_some()
    }

    fn all(&self, end: End) -> Vec<Device> {
        let devices = cpal::default_host().devices();
        let devices = devices.inspect_err(|error| log::warn!("no list of devices: {error}"));
        let devices = devices.into_iter().flatten();
        devices
            .filter(|device| has(device, end))
            .filter_map(|device| {
                Some(Device {
                    id: device.id().ok()?.to_string(),
                    name: device.description().ok()?.name().to_owned(),
                })
            })
            .collect()
    }

    fn open(&self, line: Line, id: &str) -> Result<Box<dyn Any>, Unheard> {
        let device = find(line.end, id).ok_or(Unheard::Missing)?;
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
    let mut outlet = Outlet::default();
    let failed = failed(line.clone());
    let play = move |out: &mut [f32], _: &_| {
        for frame in out.chunks_mut(channels) {
            if ready.is_empty() {
                outlet.play(&line, &mut block);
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
            line.record(&mut block);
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
