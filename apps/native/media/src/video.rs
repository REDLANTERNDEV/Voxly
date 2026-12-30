//! Pictures in both directions: a share going out, a camera or share coming in.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::Result;
use futures_util::StreamExt;
use libwebrtc::{
    audio_source::{AudioSourceOptions, native::NativeAudioSource},
    native::yuv_helper::argb_to_i420,
    peer_connection_factory::{PeerConnectionFactory, native::PeerConnectionFactoryExt},
    video_frame::{
        I420Buffer, VideoBuffer, VideoFormatType, VideoFrame, VideoRotation,
        native::VideoFrameBufferExt,
    },
    video_source::{VideoResolution, native::NativeVideoSource},
    video_stream::native::NativeVideoStream,
    video_track::RtcVideoTrack,
};
use parking_lot::Mutex;
use voxly_contract::signal::MediaKind;
use voxly_platform::capture::{self, Picture, Running, Source};

use crate::{
    audio::{self, send_block},
    connection::LocalStream,
};

pub const SHARE_WIDTH: u32 = 1280;
pub const SHARE_HEIGHT: u32 = 720;
const FRAME: Duration = Duration::from_millis(33);
/// A still window sends no pictures, and a viewer who just arrived needs one.
const REPEAT_AFTER: Duration = Duration::from_millis(500);

/// The largest even size that fits 720p, never larger than the source.
pub fn fit(width: u32, height: u32) -> (u32, u32) {
    let scale = (f64::from(SHARE_WIDTH) / f64::from(width.max(1)))
        .min(f64::from(SHARE_HEIGHT) / f64::from(height.max(1)))
        .min(1.0);
    let even = |side: u32| ((f64::from(side) * scale).round() as u32 / 2 * 2).max(2);
    (even(width), even(height))
}

fn shrink(picture: &Picture<'_>) -> I420Buffer {
    let mut full = I420Buffer::new(picture.width, picture.height);
    let (stride_y, stride_u, stride_v) = full.strides();
    let (y, u, v) = full.data_mut();
    argb_to_i420(
        picture.pixels,
        picture.stride,
        y,
        stride_y,
        u,
        stride_u,
        v,
        stride_v,
        picture.width as i32,
        picture.height as i32,
    );
    let (width, height) = fit(picture.width, picture.height);
    if (width, height) == (picture.width, picture.height) {
        return full;
    }
    full.scale(width as i32, height as i32)
}

pub struct Share {
    pub stream: LocalStream,
    pub source: Source,
    pub sent: Arc<AtomicU64>,
    pub ended: Arc<AtomicBool>,
    /// Why the share is silent, when it was meant not to be.
    pub silent: Option<String>,
    _video: Running,
    _sound: Option<Running>,
    _pump: AbortOnDrop,
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Share {
    pub fn start(
        factory: &PeerConnectionFactory,
        source: Source,
        with_sound: bool,
    ) -> Result<Self> {
        let output = NativeVideoSource::new(
            VideoResolution {
                width: SHARE_WIDTH,
                height: SHARE_HEIGHT,
            },
            true,
        );
        let sent = Arc::new(AtomicU64::new(0));
        let ended = Arc::new(AtomicBool::new(false));
        let last = Arc::new(Mutex::new(None::<(Instant, VideoFrame<I420Buffer>)>));

        let video = capture::start_video(
            &source,
            {
                let (output, sent, last) = (output.clone(), sent.clone(), last.clone());
                let mut due = Instant::now();
                move |picture| {
                    let now = Instant::now();
                    if now + Duration::from_millis(3) < due {
                        return;
                    }
                    due = (due + FRAME).max(now);
                    let frame = VideoFrame::new(VideoRotation::VideoRotation0, shrink(&picture));
                    output.capture_frame(&frame);
                    sent.fetch_add(1, Ordering::Relaxed);
                    *last.lock() = Some((now, frame));
                }
            },
            {
                let ended = ended.clone();
                move || ended.store(true, Ordering::Release)
            },
        )?;
        let pump = tokio::spawn({
            let output = output.clone();
            async move {
                loop {
                    tokio::time::sleep(REPEAT_AFTER).await;
                    if let Some((at, frame)) = &*last.lock()
                        && at.elapsed() >= REPEAT_AFTER
                    {
                        output.capture_frame(frame);
                    }
                }
            }
        });

        let id = format!("voxly-screen-{}", uuid::Uuid::new_v4());
        let mut tracks = vec![
            factory
                .create_video_track(&format!("{id}-video"), output)
                .into(),
        ];
        let (mut sound, mut silent) = (None, None);
        if with_sound {
            let speaker = NativeAudioSource::new(AudioSourceOptions::default(), audio::RATE, 2, 0);
            let started = capture::start_sound(source.sound(), {
                let speaker = speaker.clone();
                move |samples| send_block(&speaker, samples, 2)
            });
            match started {
                Ok(running) => {
                    tracks.push(
                        factory
                            .create_audio_track(&format!("{id}-sound"), speaker)
                            .into(),
                    );
                    sound = Some(running);
                }
                // A picture without sound is still the share the member asked for.
                Err(error) => silent = Some(format!("{error:#}")),
            }
        }
        Ok(Self {
            stream: LocalStream {
                id,
                kind: MediaKind::Screen,
                tracks,
            },
            source,
            sent,
            ended,
            silent,
            _video: video,
            _sound: sound,
            _pump: AbortOnDrop(pump),
        })
    }
}

/// A decoded picture ready to draw.
pub struct Shown {
    pub width: u32,
    pub height: u32,
    /// Blue, green, red, alpha.
    pub pixels: Vec<u8>,
}

/// Decodes until dropped, keeping only the newest picture.
pub struct Watching {
    latest: Arc<Mutex<Option<Shown>>>,
    shown: Arc<AtomicBool>,
    pub received: Arc<AtomicU64>,
    task: tokio::task::JoinHandle<()>,
}

impl Watching {
    /// `on_picture` only says that one is waiting. Someone who is not drawing
    /// costs a conversion, not a queue.
    pub fn start(track: RtcVideoTrack, on_picture: impl Fn() + Send + 'static) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let received = Arc::new(AtomicU64::new(0));
        let shown = Arc::new(AtomicBool::new(true));
        let mut stream = NativeVideoStream::new(track);
        let task = tokio::spawn({
            let (latest, received, shown) = (latest.clone(), received.clone(), shown.clone());
            async move {
                while let Some(frame) = stream.next().await {
                    if !shown.load(Ordering::Acquire) {
                        continue;
                    }
                    let (width, height) = (frame.buffer.width(), frame.buffer.height());
                    let mut pixels = vec![0; (width * height * 4) as usize];
                    frame.buffer.to_argb(
                        VideoFormatType::ARGB,
                        &mut pixels,
                        width * 4,
                        width as i32,
                        height as i32,
                    );
                    *latest.lock() = Some(Shown {
                        width,
                        height,
                        pixels,
                    });
                    received.fetch_add(1, Ordering::Relaxed);
                    on_picture();
                }
            }
        });
        Self {
            latest,
            shown,
            received,
            task,
        }
    }

    /// While nobody can see it, a picture is only decoded, which the next one needs. The
    /// one after that is there within half a second, also from a window that stands still.
    pub fn show(&self, shown: bool) {
        self.shown.store(shown, Ordering::Release);
    }

    pub fn take(&self) -> Option<Shown> {
        self.latest.lock().take()
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// One picture of a source for the picker. A minimized window never gives one.
pub fn preview(source: &Source) -> Option<Shown> {
    let (sender, first) = std::sync::mpsc::sync_channel(1);
    let _running = capture::start_preview(source, move |picture| {
        let _ = sender.try_send(shrink(&picture));
    })
    .ok()?;
    let mut picture = first.recv_timeout(Duration::from_millis(1500)).ok()?;
    let (width, height) = (picture.width(), picture.height());
    let scale = (320.0 / f64::from(width))
        .min(180.0 / f64::from(height))
        .min(1.0);
    let side = |length: u32| (f64::from(length) * scale).round().max(2.0) as u32;
    let (width, height) = (side(width), side(height));
    let small = picture.scale(width as i32, height as i32);
    let mut pixels = vec![0; (width * height * 4) as usize];
    small.to_argb(
        VideoFormatType::ARGB,
        &mut pixels,
        width * 4,
        width as i32,
        height as i32,
    );
    Some(Shown {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_fits_720p_without_growing_or_going_odd() {
        assert_eq!(fit(1920, 1080), (1280, 720));
        assert_eq!(fit(3440, 1440), (1280, 536));
        assert_eq!(fit(800, 601), (800, 600));
        assert_eq!(fit(1080, 1920), (404, 720));
    }

    #[test]
    fn colours_survive_the_trip_to_a_viewer_and_back() {
        let blue = [255, 0, 0, 255].repeat(64 * 64);
        let shrunk = shrink(&Picture {
            pixels: &blue,
            stride: 64 * 4,
            width: 64,
            height: 64,
        });
        let mut back = vec![0; 64 * 64 * 4];
        shrunk.to_argb(VideoFormatType::ARGB, &mut back, 64 * 4, 64, 64);
        assert!(
            back[0] > 240 && back[1] < 16 && back[2] < 16,
            "{:?}",
            &back[..4]
        );
    }

    /// Decoding goes on, so that the next picture can be shown when the window is back.
    #[tokio::test]
    async fn pictures_are_made_ready_only_while_somebody_can_see_them() {
        let size = VideoResolution {
            width: 64,
            height: 64,
        };
        let source = NativeVideoSource::new(size, false);
        let factory = PeerConnectionFactory::default();
        let watching = Watching::start(factory.create_video_track("test", source.clone()), || {});
        let frame = VideoFrame::new(VideoRotation::VideoRotation0, I420Buffer::new(64, 64));
        let send = async |times| {
            for _ in 0..times {
                source.capture_frame(&frame);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            watching.received.load(Ordering::Relaxed)
        };
        let seen = send(5).await;
        assert!(seen > 0 && watching.take().is_some());
        watching.show(false);
        let hidden = send(1).await;
        assert_eq!(send(5).await, hidden);
        watching.show(true);
        assert!(send(5).await > hidden);
    }
}
