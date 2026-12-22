//! COM interfaces the audio engine of Windows expects.

use crate::chain::Chain;
use rustudio_link::Link;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*};
use std::sync::{Mutex, MutexGuard, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Apo::*;
use windows::Win32::Media::Audio::PKEY_AudioEndpoint_GUID;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

/// Start shared by all the COM identifiers of the effect. The end depends on the version: see
/// `rustudio_link::class_of`.
const FAMILY: (u32, u16, u16) = (0x06beba90, 0xcad9, 0x441a);

fn is_ours(id: &GUID) -> bool {
    (id.data1, id.data2, id.data3) == FAMILY
}
const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
/// Longest block accepted: one second at the highest sample rate.
const MAX_FRAMES: u32 = 384_000;

static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);

/// Counts the objects alive: Windows only unloads the DLL when none is left.
struct Alive;

impl Alive {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Relaxed);
        Self
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Release);
    }
}

#[implement(IClassFactory)]
struct Factory {
    class: GUID,
    _alive: Alive,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *out = ptr::null_mut();
            if let Some(outer) = outer.as_ref() {
                if *iid != IUnknown::IID {
                    return Err(CLASS_E_NOAGGREGATION.into());
                }
                *out = crate::aggregate::create(outer, Effect::new(self.class).into())?;
                return Ok(());
            }
            let object: IAudioProcessingObject = Effect::new(self.class).into();
            object.query(iid, out).ok()
        }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Relaxed);
        } else {
            LOCKS.try_update(AcqRel, Acquire, |n| n.checked_sub(1)).map_err(|_| E_UNEXPECTED)?;
        }
        Ok(())
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    id: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if out.is_null() || id.is_null() || iid.is_null() {
        return E_POINTER;
    }
    *out = ptr::null_mut();
    if !is_ours(&*id) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory { class: *id, _alive: Alive::new() }.into();
    factory.query(iid, out)
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Acquire) == 0 && LOCKS.load(Acquire) == 0 { S_OK } else { S_FALSE }
}

/// Format of the stream. The audio engine always works in 32-bit floating point.
fn format(media: &IAudioMediaType) -> Result<UNCOMPRESSEDAUDIOFORMAT> {
    let mut f = UNCOMPRESSEDAUDIOFORMAT::default();
    unsafe { media.GetUncompressedAudioFormat(&mut f)? };
    let float = f.guidFormatType == FLOAT && f.dwBytesPerSampleContainer == 4 && f.dwValidBitsPerSample == 32;
    if float && f.dwSamplesPerFrame > 0 { Ok(f) } else { Err(APOERR_FORMAT_NOT_SUPPORTED.into()) }
}

/// The effect keeps the format: same sample rate and same channels at the input and the output.
fn supported(opposite: Ref<IAudioMediaType>, requested: Ref<IAudioMediaType>) -> Result<IAudioMediaType> {
    let media = requested.ok()?;
    let f = format(media)?;
    match opposite.as_ref() {
        Some(other) if format(other)? != f => Err(APOERR_FORMAT_NOT_SUPPORTED.into()),
        _ => Ok(media.clone()),
    }
}

fn task_alloc<T>(value: T) -> Result<*mut T> {
    unsafe {
        let p = CoTaskMemAlloc(size_of::<T>()).cast::<T>();
        if p.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        p.write(value);
        Ok(p)
    }
}

/// A panic must never cross the COM boundary.
fn protected<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}

/// Identifier of the device, read from the initialisation data. The three versions of this data
/// have different sizes.
unsafe fn endpoint(size: usize, data: *const u8) -> Option<String> {
    let store: &IPropertyStore = if size == size_of::<APOInitSystemEffects>() {
        (*data.cast::<APOInitSystemEffects>()).pAPOEndpointProperties.as_ref()?
    } else if size == size_of::<APOInitSystemEffects2>() {
        (*data.cast::<APOInitSystemEffects2>()).pAPOEndpointProperties.as_ref()?
    } else if size == size_of::<APOInitSystemEffects3>() {
        (*data.cast::<APOInitSystemEffects3>()).pAPOEndpointProperties.as_ref()?
    } else {
        return None;
    };
    let value = store.GetValue(&PKEY_AudioEndpoint_GUID).ok()?;
    let p = PropVariantToStringAlloc(&value).ok()?;
    let guid = p.to_string().ok();
    CoTaskMemFree(Some(p.0.cast()));
    guid.filter(|g| rustudio_link::is_guid(g))
}

fn open(guid: &str) -> Option<Link> {
    Link::open(&rustudio_link::path_of(&rustudio_link::folder(), guid)?).ok()
}

struct Active {
    /// Absent: the sound is copied as it is.
    chain: Option<Chain>,
    scratch: Vec<f32>,
    channels: usize,
    rate: u32,
    frames: usize,
}

impl Active {
    fn new(guid: Option<&String>, rate: u32, channels: usize, frames: usize) -> Self {
        let chain = guid.and_then(|g| open(g)).and_then(|link| Chain::new(link, rate, channels, frames));
        let scratch = vec![0.; if chain.is_some() { frames * channels } else { 0 }];
        Self { chain, scratch, channels, rate, frames }
    }

    /// Delay, in units of 100 nanoseconds.
    fn latency(&self) -> u32 {
        self.chain.as_ref().map_or(0, |c| (c.latency() as u64 * 10_000_000 / u64::from(self.rate)) as u32)
    }
}

#[implement(
    IAudioProcessingObject,
    IAudioProcessingObjectConfiguration,
    IAudioProcessingObjectRT,
    IAudioSystemEffects2
)]
struct Effect {
    class: GUID,
    _alive: Alive,
    initialized: AtomicBool,
    channels: AtomicU32,
    latency: AtomicU32,
    endpoint: OnceLock<String>,
    active: Mutex<Option<Active>>,
}

impl Effect {
    fn new(class: GUID) -> Self {
        Self {
            class,
            _alive: Alive::new(),
            initialized: false.into(),
            channels: 0.into(),
            latency: 0.into(),
            endpoint: OnceLock::new(),
            active: Mutex::new(None),
        }
    }

    fn state(&self) -> Result<MutexGuard<'_, Option<Active>>> {
        self.active.lock().map_err(|_| E_UNEXPECTED.into())
    }
}

impl IAudioProcessingObject_Impl for Effect_Impl {
    fn Reset(&self) -> Result<()> {
        protected(|| {
            let mut state = self.state()?;
            if let Some(a) = state.as_mut() {
                *a = Active::new(self.endpoint.get(), a.rate, a.channels, a.frames);
                self.latency.store(a.latency(), Release);
            }
            Ok(())
        })
    }

    fn GetLatency(&self) -> Result<i64> {
        Ok(self.latency.load(Acquire).into())
    }

    fn GetRegistrationProperties(&self) -> Result<*mut APO_REG_PROPERTIES> {
        let mut p = APO_REG_PROPERTIES {
            clsid: self.class,
            Flags: APO_FLAG(APO_FLAG_DEFAULT.0 | APO_FLAG_INPLACE.0),
            u32MajorVersion: 1,
            u32MinInputConnections: 1,
            u32MaxInputConnections: 1,
            u32MinOutputConnections: 1,
            u32MaxOutputConnections: 1,
            u32MaxInstances: u32::MAX,
            u32NumAPOInterfaces: 1,
            iidAPOInterfaceList: [IAudioProcessingObject::IID],
            ..Default::default()
        };
        p.szFriendlyName.iter_mut().zip("Rustudio".encode_utf16()).for_each(|(d, c)| *d = c);
        p.szCopyrightInfo.iter_mut().zip("Rustudio (MIT)".encode_utf16()).for_each(|(d, c)| *d = c);
        task_alloc(p)
    }

    fn Initialize(&self, size: u32, data: *const u8) -> Result<()> {
        if size > 0 {
            if data.is_null() || (size as usize) < size_of::<APOInitBaseStruct>() {
                return Err(E_INVALIDARG.into());
            }
            let base = unsafe { data.cast::<APOInitBaseStruct>().read_unaligned() };
            if base.cbSize != size || base.clsid != self.class {
                return Err(E_INVALIDARG.into());
            }
            if let Some(guid) = protected(|| Ok(unsafe { endpoint(size as usize, data) }))? {
                let _ = self.endpoint.set(guid);
            }
        }
        if self.initialized.swap(true, AcqRel) { Err(APOERR_ALREADY_INITIALIZED.into()) } else { Ok(()) }
    }

    fn IsInputFormatSupported(
        &self,
        opposite: Ref<IAudioMediaType>,
        requested: Ref<IAudioMediaType>,
    ) -> Result<IAudioMediaType> {
        supported(opposite, requested)
    }

    fn IsOutputFormatSupported(
        &self,
        opposite: Ref<IAudioMediaType>,
        requested: Ref<IAudioMediaType>,
    ) -> Result<IAudioMediaType> {
        supported(opposite, requested)
    }

    fn GetInputChannelCount(&self) -> Result<u32> {
        match self.channels.load(Acquire) {
            0 => Err(APOERR_NOT_INITIALIZED.into()),
            n => Ok(n),
        }
    }
}

impl IAudioProcessingObjectConfiguration_Impl for Effect_Impl {
    fn LockForProcess(
        &self,
        ni: u32,
        input: *const *const APO_CONNECTION_DESCRIPTOR,
        no: u32,
        output: *const *const APO_CONNECTION_DESCRIPTOR,
    ) -> Result<()> {
        if !self.initialized.load(Acquire) {
            return Err(APOERR_NOT_INITIALIZED.into());
        }
        if ni != 1 || no != 1 {
            return Err(APOERR_NUM_CONNECTIONS_INVALID.into());
        }
        let (i, o) = unsafe {
            (
                input.as_ref().and_then(|p| p.as_ref()).ok_or(E_POINTER)?,
                output.as_ref().and_then(|p| p.as_ref()).ok_or(E_POINTER)?,
            )
        };
        let f = format(i.pFormat.as_ref().ok_or(E_POINTER)?)?;
        if f != format(o.pFormat.as_ref().ok_or(E_POINTER)?)? {
            return Err(APOERR_INVALID_CONNECTION_FORMAT.into());
        }
        if i.u32MaxFrameCount > o.u32MaxFrameCount || !(1..=MAX_FRAMES).contains(&i.u32MaxFrameCount) {
            return Err(APOERR_INVALID_OUTPUT_MAXFRAMECOUNT.into());
        }
        protected(|| {
            let mut state = self.state()?;
            if state.is_some() {
                return Err(APOERR_APO_LOCKED.into());
            }
            let active = Active::new(
                self.endpoint.get(),
                f.fFramesPerSecond as u32,
                f.dwSamplesPerFrame as usize,
                i.u32MaxFrameCount as usize,
            );
            self.latency.store(active.latency(), Release);
            self.channels.store(f.dwSamplesPerFrame, Release);
            *state = Some(active);
            Ok(())
        })
    }

    fn UnlockForProcess(&self) -> Result<()> {
        self.state()?.take().map(|_| ()).ok_or(APOERR_ALREADY_UNLOCKED)?;
        self.channels.store(0, Release);
        self.latency.store(0, Release);
        Ok(())
    }
}

impl IAudioSystemEffects_Impl for Effect_Impl {}

impl IAudioSystemEffects2_Impl for Effect_Impl {
    fn GetEffectsList(&self, ids: *mut *mut GUID, count: *mut u32, _: HANDLE) -> Result<()> {
        if ids.is_null() || count.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *ids = task_alloc(self.class)?;
            *count = 1;
        }
        Ok(())
    }
}

impl IAudioProcessingObjectRT_Impl for Effect_Impl {
    fn CalcInputFrames(&self, n: u32) -> u32 {
        n
    }

    fn CalcOutputFrames(&self, n: u32) -> u32 {
        n
    }

    fn APOProcess(
        &self,
        ni: u32,
        input: *const *const APO_CONNECTION_PROPERTY,
        no: u32,
        output: *mut *mut APO_CONNECTION_PROPERTY,
    ) {
        unsafe {
            // Windows sometimes reuses the same descriptor and the same sound in place: read the
            // input before writing the output.
            let i = if ni == 1 { input.as_ref().and_then(|p| p.as_ref()).copied() } else { None };
            let Some(o) = (if no == 1 { output.as_mut().and_then(|p| p.as_mut()) } else { None }) else {
                return;
            };
            o.u32BufferFlags = BUFFER_INVALID;
            o.u32ValidFrameCount = 0;
            let (Some(i), Ok(mut state)) = (i, self.active.try_lock()) else { return };
            let Some(active) = state.as_mut() else { return };
            let frames = i.u32ValidFrameCount as usize;
            let n = frames * active.channels;
            let silent = i.u32BufferFlags == BUFFER_SILENT;
            if frames > active.frames
                || !(silent || i.u32BufferFlags == BUFFER_VALID)
                || (n > 0 && (o.pBuffer == 0 || (!silent && i.pBuffer == 0)))
            {
                return;
            }
            o.u32ValidFrameCount = i.u32ValidFrameCount;
            if n > 0
                && let Some(chain) = &mut active.chain
            {
                let buffer = &mut active.scratch[..n];
                if silent {
                    buffer.fill(0.);
                } else {
                    ptr::copy_nonoverlapping(i.pBuffer as *const f32, buffer.as_mut_ptr(), n);
                }
                match catch_unwind(AssertUnwindSafe(|| chain.process(buffer, silent))) {
                    Ok(true) => o.u32BufferFlags = BUFFER_SILENT,
                    Ok(false) => {
                        ptr::copy_nonoverlapping(buffer.as_ptr(), o.pBuffer as *mut f32, n);
                        o.u32BufferFlags = BUFFER_VALID;
                    }
                    Err(_) => {
                        // The input is still intact. The effect stays transparent until the next
                        // stream.
                        chain.failed();
                        active.scratch.clear();
                        std::mem::forget(active.chain.take());
                    }
                }
                if o.u32BufferFlags != BUFFER_INVALID {
                    return;
                }
            }
            if !silent && n > 0 {
                ptr::copy(i.pBuffer as *const f32, o.pBuffer as *mut f32, n);
            }
            o.u32BufferFlags = i.u32BufferFlags;
        }
    }
}
