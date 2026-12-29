//! Desktop Duplication for whole screens. Windows Graphics Capture can do them too,
//! but while it runs some games' own pointer is missing on the player's screen.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use windows::Win32::Graphics::Dxgi::{
    DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR, DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME,
    IDXGIOutputDuplication,
};
use windows_capture::{
    dxgi_duplication_api::{DxgiDuplicationApi, DxgiDuplicationFormat, Error},
    monitor::Monitor,
};

use super::{
    OnEnd, OnPicture, Picture, Running,
    pointer::{Kind, Pointer, Shape},
};

const BETWEEN: Duration = Duration::from_millis(33);

/// Gives the callbacks back when this screen cannot be duplicated at all, for
/// example because another graphics card drives it.
pub fn start(
    screen: isize,
    on_picture: OnPicture,
    on_end: OnEnd,
) -> Result<Running, (OnPicture, OnEnd)> {
    let (running, stop) = Running::new();
    let (opened, answer) = mpsc::channel();
    let (hand, callbacks) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("screen-capture".into())
        .spawn(move || match open(screen) {
            Ok(session) => {
                let _ = opened.send(true);
                if let Ok((on_picture, on_end)) = callbacks.recv() {
                    run(screen, session, &stop, on_picture, on_end);
                }
            }
            Err(error) => {
                log::warn!("the screen cannot be duplicated: {error}");
                let _ = opened.send(false);
            }
        });
    if spawned.is_ok() && answer.recv() == Ok(true) {
        let _ = hand.send((on_picture, on_end));
        return Ok(running);
    }
    Err((on_picture, on_end))
}

fn open(screen: isize) -> Result<DxgiDuplicationApi, Error> {
    // Windows converts anything else, HDR included, to these four bytes.
    DxgiDuplicationApi::new_options(
        Monitor::from_raw_hmonitor(screen as _),
        &[DxgiDuplicationFormat::Bgra8],
    )
}

fn run(
    screen: isize,
    first: DxgiDuplicationApi,
    stop: &Arc<AtomicBool>,
    mut on_picture: OnPicture,
    on_end: OnEnd,
) {
    let mut session = Some(first);
    let mut pointer = Pointer::default();
    while !stop.load(Ordering::Acquire) {
        let Some(current) = session.as_mut() else {
            // A game entering full screen, a new resolution, or the lock screen.
            thread::sleep(Duration::from_millis(200));
            session = match open(screen) {
                Ok(session) => Some(session),
                Err(Error::OutputNotFound) => {
                    on_end();
                    return;
                }
                Err(_) => None,
            };
            continue;
        };
        let started = Instant::now();
        match picture(current, &mut pointer, &mut on_picture) {
            Ok(()) => thread::sleep(BETWEEN.saturating_sub(started.elapsed())),
            Err(error) => {
                log::info!("the screen has to be opened again: {error:#}");
                session = None;
            }
        }
    }
}

fn picture(
    session: &mut DxgiDuplicationApi,
    pointer: &mut Pointer,
    on_picture: &mut OnPicture,
) -> Result<()> {
    let mut frame = match session.acquire_next_frame(100) {
        Ok(frame) => frame,
        // Nothing moved.
        Err(Error::Timeout) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    follow(pointer, frame.frame_info(), frame.duplication())?;
    let mut buffer = frame.buffer()?;
    let (width, height, stride) = (buffer.width(), buffer.height(), buffer.row_pitch());
    let pixels = buffer.as_raw_buffer();
    pointer.draw(pixels, stride, width, height);
    on_picture(Picture {
        pixels,
        stride,
        width,
        height,
    });
    Ok(())
}

fn follow(
    pointer: &mut Pointer,
    info: &DXGI_OUTDUPL_FRAME_INFO,
    duplication: &IDXGIOutputDuplication,
) -> Result<()> {
    if info.LastMouseUpdateTime == 0 {
        return Ok(());
    }
    pointer.visible = info.PointerPosition.Visible.as_bool();
    if pointer.visible {
        pointer.x = info.PointerPosition.Position.x;
        pointer.y = info.PointerPosition.Position.y;
    }
    if info.PointerShapeBufferSize == 0 {
        return Ok(());
    }
    let mut bytes = vec![0_u8; info.PointerShapeBufferSize as usize];
    let (mut needed, mut shape) = (0, DXGI_OUTDUPL_POINTER_SHAPE_INFO::default());
    unsafe {
        duplication.GetFramePointerShape(
            info.PointerShapeBufferSize,
            bytes.as_mut_ptr().cast(),
            &mut needed,
            &mut shape,
        )
    }
    .context("the pointer could not be read")?;
    let kind = match shape.Type as i32 {
        kind if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0 => Kind::Monochrome,
        kind if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR.0 => Kind::Color,
        _ => Kind::MaskedColor,
    };
    pointer.shape = Some(Shape {
        kind,
        bytes,
        width: shape.Width,
        height: shape.Height,
        pitch: shape.Pitch,
    });
    Ok(())
}
