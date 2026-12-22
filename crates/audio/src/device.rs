//! Audio devices: list, default ones, volume, and what happens when they come and go.

use crate::com::take;
pub use rustudio_dsp::Flow;
use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_DeviceDesc, PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName,
    PKEY_DeviceInterface_FriendlyName,
};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{GUID, HRESULT, HSTRING, PCWSTR, Result, implement};

/// What Windows answers when a device does not exist.
pub(crate) const E_NOTFOUND: HRESULT = HRESULT::from_win32(ERROR_NOT_FOUND.0);

pub(crate) fn data_flow(flow: Flow) -> EDataFlow {
    if flow == Flow::Output { eRender } else { eCapture }
}

/// Use of a default device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Programs, games and music.
    Main,
    Calls,
}

impl Role {
    pub(crate) fn raw(self) -> &'static [ERole] {
        match self {
            Self::Main => &[eConsole, eMultimedia],
            Self::Calls => &[eCommunications],
        }
    }
}

/// Shape announced by the driver, to choose an icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    Speakers,
    Headphones,
    Headset,
    Microphone,
    Digital,
    Screen,
    Line,
    #[default]
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// Complete identifier of Windows.
    pub id: String,
    /// Identifier between braces, common to the registry and to the audio effect.
    pub guid: String,
    pub flow: Flow,
    /// Name given by Windows or by the person: « Headphones ».
    pub name: String,
    /// Hardware: « Realtek USB Audio ».
    pub adapter: String,
    pub form: Form,
    pub bluetooth: bool,
    /// Virtual cable or software mixer.
    pub virtual_cable: bool,
    pub default: bool,
    pub default_calls: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// Position of the Windows slider, from 0 to 1.
    pub volume: f32,
    pub muted: bool,
}

/// Complete identifier of a device, even when it is not connected.
pub fn id_of(flow: Flow, guid: &str) -> String {
    let kind = if flow == Flow::Output { 0 } else { 1 };
    format!("{{0.0.{kind}.00000000}}.{guid}")
}

/// Access to the devices, after [`crate::com::Com`].
#[derive(Clone)]
pub struct Devices(pub(crate) IMMDeviceEnumerator);

fn text(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
    unsafe {
        store
            .GetValue(key)
            .and_then(|value| PropVariantToStringAlloc(&value))
            .map(|p| take(p).trim().to_owned())
            .unwrap_or_default()
    }
}

fn number(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<u32> {
    unsafe { store.GetValue(key).ok().and_then(|v| u32::try_from(&v).ok()) }
}

#[allow(non_upper_case_globals)]
fn form(kind: u32) -> Form {
    match EndpointFormFactor(kind as i32) {
        Speakers => Form::Speakers,
        Headphones => Form::Headphones,
        Headset | Handset => Form::Headset,
        Microphone => Form::Microphone,
        SPDIF | UnknownDigitalPassthrough => Form::Digital,
        DigitalAudioDisplayDevice => Form::Screen,
        LineLevel => Form::Line,
        _ => Form::Other,
    }
}

impl Devices {
    pub fn new() -> Result<Self> {
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map(Self) }
    }

    pub(crate) fn get(&self, id: &str) -> Result<IMMDevice> {
        unsafe { self.0.GetDevice(&HSTRING::from(id)) }
    }

    /// True when the device is connected and enabled.
    pub fn is_active(&self, id: &str) -> bool {
        self.get(id).and_then(|d| unsafe { d.GetState() }).is_ok_and(|state| state == DEVICE_STATE_ACTIVE)
    }

    /// Identifier of the default device, or nothing when the computer has none.
    pub fn default(&self, flow: Flow, role: Role) -> Result<Option<String>> {
        unsafe {
            match self.0.GetDefaultAudioEndpoint(data_flow(flow), role.raw()[0]) {
                Ok(device) => Ok(Some(take(device.GetId()?))),
                Err(e) if e.code() == E_NOTFOUND => Ok(None),
                Err(e) => Err(e),
            }
        }
    }

    /// Devices connected and enabled, the default one first.
    pub fn list(&self, flow: Flow) -> Result<Vec<Device>> {
        let (main, calls) = (self.default(flow, Role::Main)?, self.default(flow, Role::Calls)?);
        let mut found = Vec::new();
        unsafe {
            let all = self.0.EnumAudioEndpoints(data_flow(flow), DEVICE_STATE_ACTIVE)?;
            for i in 0..all.GetCount()? {
                // A device can leave during the enumeration.
                if let Ok(device) = all.Item(i).and_then(|d| describe(&d, flow)) {
                    found.push(Device {
                        default: main.as_ref() == Some(&device.id),
                        default_calls: calls.as_ref() == Some(&device.id),
                        ..device
                    });
                }
            }
        }
        found.sort_by_cached_key(|d| (!d.default, !d.default_calls, d.virtual_cable, d.name.to_lowercase()));
        Ok(found)
    }

    /// Follows the volume of a device. `notify` is called when somebody else than `source` changes
    /// it, from a thread of Windows.
    pub fn volume(
        &self,
        id: &str,
        source: GUID,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Result<Volume> {
        unsafe {
            let endpoint: IAudioEndpointVolume = self.get(id)?.Activate(CLSCTX_ALL, None)?;
            let callback: IAudioEndpointVolumeCallback =
                VolumeListener { source, notify: Box::new(notify) }.into();
            endpoint.RegisterControlChangeNotify(&callback)?;
            Ok(Volume { endpoint, callback, source })
        }
    }

    /// Level meter of a device, as Windows shows it. The one of a microphone stays at zero until a
    /// program listens to it.
    pub fn meter(&self, id: &str) -> Result<Meter> {
        unsafe { self.get(id)?.Activate(CLSCTX_ALL, None).map(Meter) }
    }

    /// Calls `notify` whenever a device comes, goes, changes its name or becomes the default one.
    pub fn watch(&self, notify: impl Fn() + Send + Sync + 'static) -> Result<Watch> {
        let client: IMMNotificationClient = Listener(Box::new(notify)).into();
        unsafe { self.0.RegisterEndpointNotificationCallback(&client)? };
        Ok(Watch { devices: self.0.clone(), client })
    }
}

/// Volume of a device.
pub struct Volume {
    endpoint: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
    source: GUID,
}

impl Volume {
    pub fn level(&self) -> Result<Level> {
        unsafe {
            Ok(Level {
                volume: self.endpoint.GetMasterVolumeLevelScalar()?,
                muted: self.endpoint.GetMute()?.as_bool(),
            })
        }
    }

    /// Volume of the left and right channels, for a device that has them.
    fn sides(&self) -> Result<Option<[f32; 2]>> {
        unsafe {
            if self.endpoint.GetChannelCount()? < 2 {
                return Ok(None);
            }
            let side = |channel| self.endpoint.GetChannelVolumeLevelScalar(channel);
            Ok(Some([side(0)?, side(1)?]))
        }
    }

    /// The left and right channels do not have the same volume.
    pub fn is_lopsided(&self) -> bool {
        matches!(self.sides(), Ok(Some([left, right])) if (left - right).abs() > 0.02)
    }

    /// Gives both sides the volume of the louder one.
    pub fn center(&self) -> Result<()> {
        let Some([left, right]) = self.sides()? else { return Ok(()) };
        for channel in [0, 1] {
            unsafe { self.endpoint.SetChannelVolumeLevelScalar(channel, left.max(right), &self.source)? };
        }
        Ok(())
    }

    pub fn set_volume(&self, volume: f32) -> Result<()> {
        unsafe { self.endpoint.SetMasterVolumeLevelScalar(volume.clamp(0., 1.), &self.source) }
    }

    pub fn set_muted(&self, muted: bool) -> Result<()> {
        unsafe { self.endpoint.SetMute(muted, &self.source) }
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        let _ = unsafe { self.endpoint.UnregisterControlChangeNotify(&self.callback) };
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeListener {
    source: GUID,
    notify: Box<dyn Fn() + Send + Sync>,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeListener_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if !data.is_null() && unsafe { (*data).guidEventContext } != self.source {
            (self.notify)();
        }
        Ok(())
    }
}

pub struct Meter(pub(crate) IAudioMeterInformation);

impl Meter {
    /// Highest peak of the last block, from 0 to 1.
    pub fn peak(&self) -> f32 {
        unsafe { self.0.GetPeakValue() }.unwrap_or(0.)
    }
}

unsafe fn describe(device: &IMMDevice, flow: Flow) -> Result<Device> {
    let id = take(device.GetId()?);
    let store = device.OpenPropertyStore(STGM_READ)?;
    let guid = id.rfind('{').map_or_else(String::new, |i| id[i..].to_owned());
    let adapter = text(&store, &PKEY_DeviceInterface_FriendlyName);
    let mut name = text(&store, &PKEY_Device_DeviceDesc);
    if name.is_empty() {
        name = text(&store, &PKEY_Device_FriendlyName);
    }
    let bus = text(&store, &PKEY_Device_EnumeratorName).to_uppercase();
    let known = format!("{name} {adapter}").to_lowercase();
    Ok(Device {
        guid,
        flow,
        form: number(&store, &PKEY_AudioEndpoint_FormFactor).map_or(Form::Other, form),
        bluetooth: bus.starts_with("BTH") || known.contains("bluetooth"),
        virtual_cable: [
            "vb-audio",
            "voicemeeter",
            "virtual cable",
            "virtual audio",
            "sonar",
            "wave link",
            "steam streaming",
        ]
        .iter()
        .any(|v| known.contains(v)),
        id,
        name,
        adapter,
        default: false,
        default_calls: false,
    })
}

/// Subscription to the changes, removed at the end.
pub struct Watch {
    devices: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { self.devices.UnregisterEndpointNotificationCallback(&self.client) };
    }
}

#[implement(IMMNotificationClient)]
struct Listener(Box<dyn Fn() + Send + Sync>);

impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        (self.0)();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        (self.0)();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        (self.0)();
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        (self.0)();
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        // Only the name and the format matter. Windows also signals every step of the volume.
        if [PKEY_Device_FriendlyName, PKEY_Device_DeviceDesc, PKEY_AudioEngine_DeviceFormat].contains(key) {
            (self.0)();
        }
        Ok(())
    }
}

/// True when the device is not there any more, or has been set up again.
pub fn is_gone(error: &windows::core::Error) -> bool {
    [AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_SERVICE_NOT_RUNNING, AUDCLNT_E_RESOURCES_INVALIDATED, E_NOTFOUND]
        .contains(&error.code())
}
