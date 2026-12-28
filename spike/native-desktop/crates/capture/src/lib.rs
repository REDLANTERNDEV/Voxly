//! Screens, windows, and one program's sound.
//!
//! Only what Windows offers for capture. Nothing is loaded into another program
//! and no program's memory is read (ADR-0050).

#[cfg(any(windows, test))]
mod pointer;
#[cfg(not(windows))]
mod synthetic;
#[cfg(windows)]
mod windows_screen;
#[cfg(windows)]
mod windows_sound;
#[cfg(windows)]
mod windows_video;

#[cfg(not(windows))]
use synthetic as platform_sound;
#[cfg(not(windows))]
use synthetic as platform_video;
#[cfg(windows)]
use windows_sound as platform_sound;
#[cfg(windows)]
use windows_video as platform_video;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::Result;

pub const SOUND_RATE: u32 = 48_000;
pub const SOUND_CHANNELS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Screen,
    Window,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub kind: SourceKind,
    /// A monitor or window handle, only meaningful to this module.
    pub handle: isize,
    pub name: String,
    /// The program behind a window, by file name.
    pub program: Option<String>,
    pub process_id: Option<u32>,
    /// Nothing can be captured until it is restored, not even a preview.
    pub minimized: bool,
}

/// One picture, blue-green-red-alpha, top row first.
pub struct Picture<'a> {
    pub pixels: &'a [u8],
    pub stride: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// One program and what it started: a game, and nothing else.
    Only(u32),
    /// Everything this machine plays except Voxly, so nobody hears themselves.
    AllButVoxly,
}

impl Source {
    /// What a share of this source should sound like.
    pub fn sound(&self) -> Sound {
        match (self.kind, self.process_id) {
            (SourceKind::Window, Some(process)) => Sound::Only(process),
            _ => Sound::AllButVoxly,
        }
    }
}

/// Capture runs until this is dropped, or until the source goes away.
pub struct Running {
    stop: Arc<AtomicBool>,
}

impl Running {
    fn new() -> (Self, Arc<AtomicBool>) {
        let stop = Arc::new(AtomicBool::new(false));
        (Self { stop: stop.clone() }, stop)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Screens first, then windows, without Voxly's own.
pub fn sources() -> Vec<Source> {
    platform_video::sources()
}

/// `on_picture` is called from a capture thread, and less often while nothing
/// moves. An older Windows may call it more than 30 times a second. `on_end` is
/// called once, when the source is gone.
pub fn start_video(
    source: &Source,
    on_picture: impl FnMut(Picture<'_>) + Send + 'static,
    on_end: impl FnOnce() + Send + 'static,
) -> Result<Running> {
    platform_video::start(source, Box::new(on_picture), Box::new(on_end))
}

/// For the picker, until the first picture. A screen can only be duplicated once at
/// a time, so this never takes it from a share.
pub fn start_preview(
    source: &Source,
    on_picture: impl FnMut(Picture<'_>) + Send + 'static,
) -> Result<Running> {
    platform_video::start_preview(source, Box::new(on_picture))
}

/// Ten milliseconds at a time, stereo, 48 kHz. Quiet programs still get silence,
/// so the listener's buffer has something to follow.
pub fn start_sound(
    sound: Sound,
    on_samples: impl FnMut(&[i16]) + Send + 'static,
) -> Result<Running> {
    platform_sound::start_sound(sound, Box::new(on_samples))
}

type OnPicture = Box<dyn FnMut(Picture<'_>) + Send>;
type OnEnd = Box<dyn FnOnce() + Send>;
type OnSamples = Box<dyn FnMut(&[i16]) + Send>;
