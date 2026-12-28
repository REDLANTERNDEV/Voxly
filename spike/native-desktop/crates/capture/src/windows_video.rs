//! Windows Graphics Capture for windows and whole screens.

use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use anyhow::Result;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, IsIconic},
    },
    core::{PCWSTR, PWSTR, w},
};
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::{GraphicsCaptureApi, InternalCaptureControl},
    monitor::Monitor,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        GraphicsCaptureItemType, MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};

use crate::{OnEnd, OnPicture, Picture, Running, Source, SourceKind, windows_screen};

pub fn sources() -> Vec<Source> {
    let own = std::process::id();
    let screens = Monitor::enumerate()
        .unwrap_or_default()
        .into_iter()
        .enumerate();
    let screens = screens.map(|(index, monitor)| Source {
        kind: SourceKind::Screen,
        handle: monitor.as_raw_hmonitor() as isize,
        name: match (monitor.width(), monitor.height()) {
            (Ok(width), Ok(height)) => format!("Screen {} ({width}×{height})", index + 1),
            _ => format!("Screen {}", index + 1),
        },
        program: None,
        process_id: None,
        minimized: false,
    });
    let windows = Window::enumerate()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|window| {
            let name = window
                .title()
                .ok()
                .filter(|title| !title.trim().is_empty())?;
            let process_id = window.process_id().ok().filter(|process| *process != own)?;
            let handle = HWND(window.as_raw_hwnd());
            // A minimized window reports the size of its old desktop icon. A full
            // screen game is one as soon as its player looks at Voxly.
            let minimized = unsafe { IsIconic(handle) }.as_bool();
            let small = !minimized && (window.width().ok()? < 120 || window.height().ok()? < 80);
            if small || is_cloaked(handle) || !window.is_valid() {
                return None;
            }
            let process_id = store_app_process(handle).unwrap_or(process_id);
            Some(Source {
                kind: SourceKind::Window,
                handle: window.as_raw_hwnd() as isize,
                name,
                program: program_name(process_id),
                process_id: Some(process_id),
                minimized,
            })
        });
    screens.chain(windows).collect()
}

/// Windows keeps some windows that nobody can see, such as a suspended app's.
fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0_u32;
    let read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    read.is_ok() && cloaked != 0
}

/// A Store app's window belongs to Windows' own frame program, and the app that
/// makes the sound sits inside it.
fn store_app_process(window: HWND) -> Option<u32> {
    let mut process = 0;
    unsafe {
        let inner = FindWindowExW(
            Some(window),
            None,
            w!("Windows.UI.Core.CoreWindow"),
            PCWSTR::null(),
        )
        .ok()?;
        GetWindowThreadProcessId(inner, Some(&mut process));
    }
    (process != 0).then_some(process)
}

/// The program's file name. This right cannot read the program's memory, which
/// is why the capture crate's own `process_name` is not used.
fn program_name(process_id: u32) -> Option<String> {
    let mut path = [0_u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        read.ok()?;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    Some(Path::new(&path).file_name()?.to_string_lossy().into_owned())
}

struct Flags {
    on_picture: OnPicture,
    on_end: Option<OnEnd>,
    stop: Arc<AtomicBool>,
}

/// However capture ended, by the window closing or by a graphics failure, the
/// share is over. Only one that was asked to stop has nobody to tell.
impl Drop for Flags {
    fn drop(&mut self) {
        if !self.stop.load(std::sync::atomic::Ordering::Acquire)
            && let Some(on_end) = self.on_end.take()
        {
            on_end();
        }
    }
}

struct Handler(Flags);

impl GraphicsCaptureApiHandler for Handler {
    type Flags = Flags;
    type Error = anyhow::Error;

    fn new(context: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self(context.flags))
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if self.0.stop.load(std::sync::atomic::Ordering::Acquire) {
            control.stop();
            return Ok(());
        }
        let mut buffer = frame.buffer()?;
        let (width, height, stride) = (buffer.width(), buffer.height(), buffer.row_pitch());
        (self.0.on_picture)(Picture {
            pixels: buffer.as_raw_buffer(),
            stride,
            width,
            height,
        });
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        if let Some(on_end) = self.0.on_end.take() {
            on_end();
        }
        Ok(())
    }
}

pub fn start(source: &Source, on_picture: OnPicture, on_end: OnEnd) -> Result<Running> {
    if source.kind == SourceKind::Window {
        return start_graphics_capture(source, on_picture, on_end);
    }
    windows_screen::start(source.handle, on_picture, on_end)
        .or_else(|(on_picture, on_end)| start_graphics_capture(source, on_picture, on_end))
}

pub fn start_preview(source: &Source, on_picture: OnPicture) -> Result<Running> {
    start_graphics_capture(source, on_picture, Box::new(|| {}))
}

fn start_graphics_capture(
    source: &Source,
    on_picture: OnPicture,
    on_end: OnEnd,
) -> Result<Running> {
    match source.kind {
        SourceKind::Screen => begin(
            Monitor::from_raw_hmonitor(source.handle as _),
            on_picture,
            on_end,
        ),
        SourceKind::Window => begin(
            Window::from_raw_hwnd(source.handle as _),
            on_picture,
            on_end,
        ),
    }
}

fn begin<T>(item: T, on_picture: OnPicture, on_end: OnEnd) -> Result<Running>
where
    T: TryInto<GraphicsCaptureItemType> + Send + 'static,
{
    // Each of these is newer than Windows Graphics Capture itself, and asking an
    // older Windows for one makes the whole capture fail.
    let border = if GraphicsCaptureApi::is_border_settings_supported().unwrap_or(false) {
        DrawBorderSettings::WithoutBorder
    } else {
        DrawBorderSettings::Default
    };
    let interval = if GraphicsCaptureApi::is_minimum_update_interval_supported().unwrap_or(false) {
        MinimumUpdateIntervalSettings::Custom(Duration::from_millis(33))
    } else {
        MinimumUpdateIntervalSettings::Default
    };
    let (running, stop) = Running::new();
    let settings = Settings::new(
        item,
        CursorCaptureSettings::Default,
        border,
        SecondaryWindowSettings::Default,
        interval,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        Flags {
            on_picture,
            on_end: Some(on_end),
            stop: stop.clone(),
        },
    );
    let control =
        Handler::start_free_threaded(settings).map_err(|error| anyhow::anyhow!("{error}"))?;
    // A still window delivers no more pictures, so stopping cannot wait for one.
    std::thread::Builder::new()
        .name("capture-stop".into())
        .spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Acquire) && !control.is_finished() {
                std::thread::sleep(Duration::from_millis(100));
            }
            if let Err(error) = control.stop() {
                log::warn!("capture ended with: {error}");
            }
        })?;
    Ok(running)
}
