//! Programs that play sound, on every output, as in the volume mixer of Windows.

use crate::com::take;
use crate::device::{Device, Devices, Level, Meter};
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::{BOOL, GUID, Interface, PCWSTR, Ref, Result, implement};

type Notify = Arc<dyn Fn() + Send + Sync>;

/// The sound of one program on one output. A program can have several.
pub struct Session {
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
    meter: Meter,
    events: IAudioSessionEvents,
    source: GUID,
    /// Identifier given by Windows, different for every session.
    key: String,
    /// Zero for the sounds of Windows itself.
    pub process: u32,
    /// Output it plays on, between braces.
    pub output: String,
    /// It plays right now, even silence.
    pub active: bool,
    pub level: Level,
    /// What [`Session::set`] asked for last.
    pub wanted: Option<Level>,
    /// When the program was first seen on this output.
    pub since: Instant,
}

impl Session {
    fn new(control: IAudioSessionControl2, key: String, output: &str, all: &Sessions) -> Result<Self> {
        unsafe {
            let process =
                if control.IsSystemSoundsSession() == S_OK { 0 } else { control.GetProcessId().unwrap_or(0) };
            let events: IAudioSessionEvents =
                Events { source: all.source, notify: all.notify.clone() }.into();
            control.RegisterAudioSessionNotification(&events)?;
            let mut session = Self {
                volume: control.cast()?,
                meter: Meter(control.cast::<IAudioMeterInformation>()?),
                control,
                events,
                source: all.source,
                key,
                process,
                output: output.to_owned(),
                active: false,
                level: Level { volume: 1., muted: false },
                wanted: None,
                since: Instant::now(),
            };
            session.update();
            Ok(session)
        }
    }

    fn update(&mut self) {
        unsafe {
            self.active = self.control.GetState().is_ok_and(|s| s == AudioSessionStateActive);
            if let (Ok(volume), Ok(muted)) = (self.volume.GetMasterVolume(), self.volume.GetMute()) {
                self.level = Level { volume, muted: muted.as_bool() };
            }
        }
    }

    /// Changes the volume and the mute, only when they differ.
    pub fn set(&mut self, wanted: Level) -> Result<()> {
        unsafe {
            if (self.level.volume - wanted.volume).abs() > 0.0005 {
                self.volume.SetMasterVolume(wanted.volume.clamp(0., 1.), &self.source)?;
            }
            if self.level.muted != wanted.muted {
                self.volume.SetMute(wanted.muted, &self.source)?;
            }
        }
        (self.level, self.wanted) = (wanted, Some(wanted));
        Ok(())
    }

    /// Somebody else has changed the volume or the mute since [`Session::set`].
    pub fn has_moved(&self) -> bool {
        self.wanted
            .is_some_and(|w| (w.volume - self.level.volume).abs() > 0.004 || w.muted != self.level.muted)
    }

    /// Highest peak of the last block, before the volume of the program, from 0 to 1.
    pub fn peak(&self) -> f32 {
        self.meter.peak()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = unsafe { self.control.UnregisterAudioSessionNotification(&self.events) };
    }
}

struct Output {
    id: String,
    guid: String,
    manager: IAudioSessionManager2,
    client: IAudioSessionNotification,
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = unsafe { self.manager.UnregisterSessionNotification(&self.client) };
    }
}

/// Every session of the computer.
pub struct Sessions {
    outputs: Vec<Output>,
    list: Vec<Session>,
    source: GUID,
    notify: Notify,
}

impl Sessions {
    /// `notify` is called from a thread of Windows when something changes, unless `source` did it.
    /// [`Sessions::refresh`] then has to be called, but not from there.
    pub fn new(source: GUID, notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self { outputs: Vec::new(), list: Vec::new(), source, notify: Arc::new(notify) }
    }

    /// Lets go of everything: the audio service of Windows has started again.
    pub fn forget(&mut self) {
        self.outputs.clear();
        self.list.clear();
    }

    /// Looks at the outputs and their programs again.
    pub fn refresh(&mut self, devices: &Devices, outputs: &[Device]) {
        self.outputs.retain(|o| outputs.iter().any(|d| d.id == o.id));
        for device in outputs {
            if !self.outputs.iter().any(|o| o.id == device.id)
                && let Ok(output) = self.follow(devices, device)
            {
                self.outputs.push(output);
            }
        }
        let mut before = std::mem::take(&mut self.list);
        for i in 0..self.outputs.len() {
            let output = &self.outputs[i];
            // An output that has just left gives nothing: its sessions go with it.
            for (control, key) in unsafe { enumerate(&output.manager) }.unwrap_or_default() {
                let known = before.iter().position(|s| s.key == key && s.output == output.guid);
                let session = match known {
                    Some(at) => {
                        let mut session = before.swap_remove(at);
                        session.update();
                        Ok(session)
                    }
                    None => Session::new(control, key, &output.guid, self),
                };
                self.list.extend(session);
            }
        }
    }

    fn follow(&self, devices: &Devices, device: &Device) -> Result<Output> {
        unsafe {
            let manager: IAudioSessionManager2 = devices.get(&device.id)?.Activate(CLSCTX_ALL, None)?;
            let client: IAudioSessionNotification = Created(self.notify.clone()).into();
            manager.RegisterSessionNotification(&client)?;
            Ok(Output { id: device.id.clone(), guid: device.guid.clone(), manager, client })
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Session> {
        self.list.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Session> {
        self.list.iter_mut()
    }
}

/// Sessions of an output that are still alive. Asking for them also makes Windows announce the
/// next ones.
unsafe fn enumerate(manager: &IAudioSessionManager2) -> Result<Vec<(IAudioSessionControl2, String)>> {
    let all = manager.GetSessionEnumerator()?;
    let mut found = Vec::new();
    for i in 0..all.GetCount()? {
        let Ok(control) = all.GetSession(i).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
        if control.GetState().is_ok_and(|s| s != AudioSessionStateExpired)
            && let Ok(key) = control.GetSessionInstanceIdentifier()
        {
            found.push((control, take(key)));
        }
    }
    Ok(found)
}

#[implement(IAudioSessionNotification)]
struct Created(Notify);

impl IAudioSessionNotification_Impl for Created_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        (self.0)();
        Ok(())
    }
}

#[implement(IAudioSessionEvents)]
struct Events {
    source: GUID,
    notify: Notify,
}

impl IAudioSessionEvents_Impl for Events_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, source: *const GUID) -> Result<()> {
        if source.is_null() || unsafe { *source } != self.source {
            (self.notify)();
        }
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        (self.notify)();
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        (self.notify)();
        Ok(())
    }
}
