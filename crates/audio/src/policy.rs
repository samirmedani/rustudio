//! Settings of Windows without a published interface: default device, visibility of a device and
//! output of a program. They are those of the Sound panel and of the Settings, stable since Windows
//! 7 and Windows 10.
#![allow(non_snake_case)]

use crate::com::raw;
use crate::device::{Flow, Role, data_flow};
use std::ffi::c_void;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::ERole;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::core::{
    GUID, HRESULT, HSTRING, IInspectable, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, Result, interface,
};

#[interface("F8679F50-850A-41CF-9C72-430F290290C8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self, id: PCWSTR, format: *mut *mut c_void) -> HRESULT;
    fn GetDeviceFormat(&self, id: PCWSTR, default: i32, format: *mut *mut c_void) -> HRESULT;
    fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(&self, id: PCWSTR, endpoint: *const c_void, mix: *const c_void) -> HRESULT;
    fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, period: *mut i64, min: *mut i64) -> HRESULT;
    fn SetProcessingPeriod(&self, id: PCWSTR, period: *const i64) -> HRESULT;
    fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    fn SetShareMode(&self, id: PCWSTR, mode: *const c_void) -> HRESULT;
    fn GetPropertyValue(
        &self,
        id: PCWSTR,
        fx: i32,
        key: *const PROPERTYKEY,
        value: *mut PROPVARIANT,
    ) -> HRESULT;
    fn SetPropertyValue(
        &self,
        id: PCWSTR,
        fx: i32,
        key: *const PROPERTYKEY,
        value: *const PROPVARIANT,
    ) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
}

const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

pub struct Policy(IPolicyConfig);

impl Policy {
    pub fn new() -> Result<Self> {
        unsafe { CoCreateInstance(&POLICY, None, CLSCTX_ALL).map(Self) }
    }

    /// Chooses the default device for a use.
    pub fn set_default(&self, id: &str, role: Role) -> Result<()> {
        let id = HSTRING::from(id);
        role.raw().iter().try_for_each(|r| unsafe { self.0.SetDefaultEndpoint(raw(&id), *r).ok() })
    }

    /// Enables or disables a device, like the Sound panel.
    pub fn set_visible(&self, id: &str, visible: bool) -> Result<()> {
        unsafe { self.0.SetEndpointVisibility(raw(&HSTRING::from(id)), visible.into()).ok() }
    }
}

/// Internal factory of Windows for the output of a program. Only its identifier changes from one
/// version to another; the methods stay the same.
const ROUTES: [GUID; 3] = [
    GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324),
    GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258),
    GUID::from_u128(0x32aa8e18_6496_4e24_9f94_b800e7eccc45),
];
const RENDER_INTERFACE: &str = "{e6327cad-dcec-4949-ae8a-991e976a79d2}";
const CAPTURE_INTERFACE: &str = "{2eef81be-33fa-4800-9670-1cd474972c3f}";

type SetRoute = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> HRESULT;
type GetRoute = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut *mut c_void) -> HRESULT;

/// Output and microphone chosen for each program, as in the volume mixer of the Windows settings.
pub struct Routes(IUnknown);

impl Routes {
    pub fn new() -> Result<Self> {
        let class = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
        let factory: IInspectable = unsafe { RoGetActivationFactory(&class)? };
        let mut last = windows::core::Error::from(windows::Win32::Foundation::E_NOINTERFACE);
        for iid in ROUTES {
            let mut found = std::ptr::null_mut();
            match unsafe { factory.query(&iid, &mut found) }.ok() {
                Ok(()) if !found.is_null() => return Ok(Self(unsafe { IUnknown::from_raw(found) })),
                Ok(()) => {}
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    unsafe fn method<T: Copy>(&self, slot: usize) -> T {
        // Methods: 3 of IUnknown, 3 of IInspectable, 19 of no use here, then Set, Get, Clear.
        let table = *self.0.as_raw().cast::<*const *const c_void>();
        std::mem::transmute_copy(&*table.add(slot))
    }

    fn path(flow: Flow, id: &str) -> String {
        let interface = if flow == Flow::Output { RENDER_INTERFACE } else { CAPTURE_INTERFACE };
        format!(r"\\?\SWD#MMDEVAPI#{id}#{interface}")
    }

    /// Chooses the device of a program, or lets it follow Windows again with `None`.
    pub fn set(&self, process: u32, flow: Flow, id: Option<&str>) -> Result<()> {
        let path = id.map(|id| HSTRING::from(Self::path(flow, id))).unwrap_or_default();
        unsafe {
            let set: SetRoute = self.method(25);
            for role in [0, 1] {
                set(self.0.as_raw(), process, data_flow(flow).0, role, std::mem::transmute_copy(&path))
                    .ok()?;
            }
        }
        Ok(())
    }

    /// Device chosen for a program, or `None` when it follows Windows.
    pub fn get(&self, process: u32, flow: Flow) -> Result<Option<String>> {
        unsafe {
            let get: GetRoute = self.method(26);
            let mut path = HSTRING::new();
            get(self.0.as_raw(), process, data_flow(flow).0, 1, (&raw mut path).cast()).ok()?;
            let path = path.to_string();
            Ok(path.split('#').nth(2).filter(|id| id.starts_with('{')).map(str::to_owned))
        }
    }
}
