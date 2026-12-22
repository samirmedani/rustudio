//! Shared audio streams with a low latency. The sound keeps the mix format of Windows (32-bit
//! floating point): no conversion, and the other programs always play.

use crate::device::{Devices, E_NOTFOUND, Flow, Role};
use std::ptr;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoTaskMemFree};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, WaitForMultipleObjects,
    WaitForSingleObject,
};
use windows::core::{Interface, Result, w};

/// Audio priority of the current thread, as long as the object lives.
pub struct Priority(HANDLE);

impl Priority {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let mut index = 0;
        Self(unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut index) }.unwrap_or_default())
    }
}

impl Drop for Priority {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Smallest period the driver accepts, instead of 10 ms.
    pub fast: bool,
    /// Without the effects of Windows and of the manufacturer, when the driver allows it.
    pub raw: bool,
    /// Call: Windows then applies its settings and effects for communications.
    pub calls: bool,
}

struct Stream {
    client: IAudioClient,
    ready: HANDLE,
    id: String,
    rate: u32,
    channels: usize,
    period: u32,
    buffer: u32,
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.ready);
        }
    }
}

// The audio interfaces of Windows can be used from another thread than the one that made them.
unsafe impl Send for Stream {}
unsafe impl Send for Player {}
unsafe impl Send for Recorder {}

/// Format given back to Windows at the end.
struct Format(*mut WAVEFORMATEX);

impl Drop for Format {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

impl Stream {
    fn open(devices: &Devices, flow: Flow, id: Option<&str>, options: Options) -> Result<Self> {
        let role = if options.calls { Role::Calls } else { Role::Main };
        let id = match id {
            Some(id) => id.to_owned(),
            None => devices.default(flow, role)?.ok_or(E_NOTFOUND)?,
        };
        unsafe {
            let device = devices.get(&id)?;
            let activate = || -> Result<(IAudioClient3, Format)> {
                let client: IAudioClient3 = device.Activate(CLSCTX_ALL, None)?;
                client.SetClientProperties(&AudioClientProperties {
                    cbSize: size_of::<AudioClientProperties>() as u32,
                    bIsOffload: false.into(),
                    eCategory: if options.calls { AudioCategory_Communications } else { AudioCategory_Other },
                    Options: if options.raw { AUDCLNT_STREAMOPTIONS_RAW } else { AUDCLNT_STREAMOPTIONS_NONE },
                })?;
                let format = Format(client.GetMixFormat()?);
                Ok((client, format))
            };
            let (mut client, mut format) = activate()?;
            let (mut usual, mut step, mut min, mut max) = (0, 0, 0, 0);
            let mut period = 0;
            if options.fast
                && client
                    .GetSharedModeEnginePeriod(format.0, &mut usual, &mut step, &mut min, &mut max)
                    .is_ok()
                && min > 0
            {
                match client.InitializeSharedAudioStream(
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    min,
                    format.0,
                    None,
                ) {
                    Ok(()) => period = min,
                    // A client that could not be initialised is of no use any more.
                    Err(_) => (client, format) = activate()?,
                }
            }
            let f = *format.0;
            if period == 0 {
                client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    0,
                    0,
                    format.0,
                    None,
                )?;
                let mut hundred_nanos = 0;
                client.GetDevicePeriod(Some(&mut hundred_nanos), None)?;
                period = (hundred_nanos as u64 * u64::from(f.nSamplesPerSec) / 10_000_000) as u32;
            }
            let ready = CreateEventW(None, false, false, None)?;
            let stream = Self {
                buffer: client.GetBufferSize()?,
                client: client.cast()?,
                ready,
                id,
                rate: f.nSamplesPerSec,
                channels: usize::from(f.nChannels),
                period,
            };
            stream.client.SetEventHandle(ready)?;
            Ok(stream)
        }
    }

    fn wait(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.ready, ms) == WAIT_OBJECT_0 }
    }
}

macro_rules! stream {
    ($type:ident) => {
        impl $type {
            pub fn device(&self) -> &str {
                &self.stream.id
            }
            pub fn rate(&self) -> u32 {
                self.stream.rate
            }
            pub fn channels(&self) -> usize {
                self.stream.channels
            }
            /// Frames exchanged at each wake-up.
            pub fn period(&self) -> usize {
                self.stream.period as usize
            }
            pub fn start(&self) -> Result<()> {
                unsafe { self.stream.client.Start() }
            }
            pub fn stop(&self) -> Result<()> {
                unsafe { self.stream.client.Stop() }
            }
            /// Waits until Windows asks for sound or brings some.
            pub fn wait(&self, ms: u32) -> bool {
                self.stream.wait(ms)
            }
            /// Delay of the stream announced by Windows, in milliseconds.
            pub fn latency_ms(&self) -> f32 {
                unsafe { self.stream.client.GetStreamLatency() }.map_or(0., |t| t as f32 / 10_000.)
            }
            /// Name of the session in the volume mixer of Windows.
            pub fn name(&self, name: &str) {
                unsafe {
                    if let Ok(session) = self.stream.client.GetService::<IAudioSessionControl>() {
                        let _ = session.SetDisplayName(&windows::core::HSTRING::from(name), ptr::null());
                    }
                }
            }
        }
    };
}

/// Plays to an output.
pub struct Player {
    stream: Stream,
    render: IAudioRenderClient,
}

stream!(Player);

impl Player {
    pub fn open(devices: &Devices, id: Option<&str>, options: Options) -> Result<Self> {
        let stream = Stream::open(devices, Flow::Output, id, options)?;
        let render = unsafe { stream.client.GetService()? };
        Ok(Self { stream, render })
    }

    /// Frames given to Windows and not played yet.
    pub fn queued(&self) -> Result<usize> {
        unsafe { self.stream.client.GetCurrentPadding().map(|n| n as usize) }
    }

    /// Frames Windows can still receive.
    pub fn room(&self) -> Result<usize> {
        Ok((self.stream.buffer as usize).saturating_sub(self.queued()?))
    }

    /// Gives `frames` interleaved frames, filled by `fill`.
    pub fn write(&self, frames: usize, fill: impl FnOnce(&mut [f32])) -> Result<()> {
        if frames == 0 {
            return Ok(());
        }
        unsafe {
            let data = self.render.GetBuffer(frames as u32)?;
            let buffer = std::slice::from_raw_parts_mut(data.cast::<f32>(), frames * self.stream.channels);
            fill(buffer);
            self.render.ReleaseBuffer(frames as u32, 0)
        }
    }
}

/// Listens to a microphone.
pub struct Recorder {
    stream: Stream,
    capture: IAudioCaptureClient,
}

stream!(Recorder);

impl Recorder {
    pub fn open(devices: &Devices, id: Option<&str>, options: Options) -> Result<Self> {
        let stream = Stream::open(devices, Flow::Input, id, options)?;
        let capture = unsafe { stream.client.GetService()? };
        Ok(Self { stream, capture })
    }

    /// Reads everything that has arrived. `sink` receives interleaved frames, and true after an
    /// interruption reported by Windows.
    pub fn read(&self, mut sink: impl FnMut(&[f32], bool)) -> Result<usize> {
        let mut total = 0;
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let n = frames as usize * self.stream.channels;
                let glitch = flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0;
                if frames > 0 && !data.is_null() {
                    let buffer = std::slice::from_raw_parts_mut(data.cast::<f32>(), n);
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                        buffer.fill(0.);
                    }
                    sink(buffer, glitch);
                }
                self.capture.ReleaseBuffer(frames)?;
                total += frames as usize;
            }
        }
        Ok(total)
    }
}

/// Waits for the first of two streams that needs attention, during `ms` at most.
pub fn wait_any(recorder: &Recorder, player: &Player, ms: u32) {
    unsafe { WaitForMultipleObjects(&[recorder.stream.ready, player.stream.ready], false, ms) };
}
