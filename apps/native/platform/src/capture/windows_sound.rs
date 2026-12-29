//! WASAPI process loopback: one program's sound, or everything but Voxly's.

use std::{
    mem::{ManuallyDrop, size_of},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS,
            AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
            IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
            IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
            PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVE_FORMAT_PCM, WAVEFORMATEX,
        },
        System::{
            Com::{
                BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                },
            },
            Threading::{CreateEventW, WaitForSingleObject},
            Variant::VT_BLOB,
        },
    },
    core::{HRESULT, IUnknown, Interface, Ref, implement},
};

use super::{OnSamples, Running, SOUND_CHANNELS, SOUND_RATE, Sound};

/// Ten milliseconds of stereo.
const BLOCK: usize = (SOUND_RATE / 100 * SOUND_CHANNELS) as usize;

pub fn start_sound(sound: Sound, on_samples: OnSamples) -> Result<Running> {
    let (running, stop) = Running::new();
    let (started, answer) = mpsc::channel();
    thread::Builder::new()
        .name("share-sound".into())
        .spawn(move || {
            let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let mut started = Some(started);
            if let Err(error) = capture(sound, on_samples, &stop, &mut started) {
                match started.take() {
                    Some(started) => drop(started.send(Err(error))),
                    None => log::warn!("share sound ended: {error:#}"),
                }
            }
            if initialized {
                unsafe { CoUninitialize() };
            }
        })?;
    answer
        .recv_timeout(Duration::from_secs(5))
        .context("Windows did not answer the request for the program's sound")??;
    Ok(running)
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Completed(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Completed_Impl {
    fn ActivateCompleted(
        &self,
        _: Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

fn activate(sound: Sound) -> Result<IAudioClient> {
    let (process, mode) = match sound {
        Sound::Only(process) => (process, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE),
        Sound::AllButVoxly => (
            std::process::id(),
            PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
        ),
    };
    let mut parameters = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: process,
                ProcessLoopbackMode: mode,
            },
        },
    };
    // Points at the stack, so it must never be cleared as if Windows had allocated it.
    let variant = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: (&raw mut parameters).cast(),
                    },
                },
            }),
        },
    });
    let (sender, completed) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Completed(sender).into();
    unsafe {
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw const *variant),
            &handler,
        )?;
        // Without a limit: the operation reads this stack until it completes.
        completed
            .recv()
            .context("The request for the program's sound was dropped")?;
        let mut result = HRESULT(0);
        let mut client: Option<IUnknown> = None;
        operation.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        Ok(client.context("Windows returned no audio client")?.cast()?)
    }
}

fn capture(
    sound: Sound,
    mut on_samples: OnSamples,
    stop: &Arc<AtomicBool>,
    started: &mut Option<mpsc::Sender<Result<()>>>,
) -> Result<()> {
    let client = activate(sound)?;
    let align = (SOUND_CHANNELS * 2) as u16;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: SOUND_CHANNELS as u16,
        nSamplesPerSec: SOUND_RATE,
        nAvgBytesPerSec: SOUND_RATE * u32::from(align),
        nBlockAlign: align,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let event = unsafe { CreateEventW(None, false, false, None)? };
    let result = (|| -> Result<()> {
        let source: IAudioCaptureClient = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                200_000,
                0,
                &format,
                None,
            )?;
            client.SetEventHandle(event)?;
            let source = client.GetService()?;
            client.Start()?;
            source
        };
        if let Some(started) = started.take() {
            let _ = started.send(Ok(()));
        }
        pump(&source, event, stop, &mut on_samples)?;
        unsafe { client.Stop()? };
        Ok(())
    })();
    unsafe {
        let _ = CloseHandle(event);
    }
    result
}

fn pump(
    source: &IAudioCaptureClient,
    event: windows::Win32::Foundation::HANDLE,
    stop: &AtomicBool,
    on_samples: &mut OnSamples,
) -> Result<()> {
    let mut held = Vec::<i16>::with_capacity(BLOCK * 8);
    let mut heard = Instant::now();
    while !stop.load(Ordering::Acquire) {
        let signalled = unsafe { WaitForSingleObject(event, 20) } == WAIT_OBJECT_0;
        // One signal can stand for several packets.
        while signalled && unsafe { source.GetNextPacketSize()? } > 0 {
            unsafe {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0_u32, 0_u32);
                source.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let count = frames as usize * SOUND_CHANNELS as usize;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    held.resize(held.len() + count, 0);
                } else {
                    held.extend_from_slice(std::slice::from_raw_parts(data.cast::<i16>(), count));
                }
                source.ReleaseBuffer(frames)?;
            }
            heard = Instant::now();
        }
        // A program that plays nothing sends no packets at all.
        while held.is_empty() && heard.elapsed() >= Duration::from_millis(30) {
            on_samples(&[0; BLOCK]);
            heard += Duration::from_millis(10);
        }
        let whole = held.len() / BLOCK * BLOCK;
        for block in held[..whole].as_chunks::<BLOCK>().0 {
            on_samples(block);
        }
        held.drain(..whole);
    }
    Ok(())
}
