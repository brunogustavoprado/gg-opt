use crate::Result;
#[cfg(not(windows))]
use crate::Win32Error;
use serde::{Deserialize, Serialize};

const VCP_BRIGHTNESS: u8 = 0x10;
const VCP_CONTRAST: u8 = 0x12;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicalMonitorControl {
    pub index: usize,
    pub description: String,
    pub brightness: Option<(u32, u32)>,
    pub contrast: Option<(u32, u32)>,
}

/// Enumerates all physical monitors via `EnumDisplayMonitors` + `dxva2.dll` and reads
/// current/maximum DDC/CI VCP `0x10` (brightness) and `0x12` (contrast) values.
pub fn list_ddcci_monitors() -> Vec<PhysicalMonitorControl> {
    #[cfg(windows)]
    {
        imp::list_ddcci_monitors()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Sets a DDC/CI VCP feature (`vcp_code`) to `value` on the physical monitor at `monitor_index`.
pub fn set_ddcci_vcp(monitor_index: usize, vcp_code: u8, value: u32) -> Result<()> {
    #[cfg(windows)]
    {
        imp::set_ddcci_vcp(monitor_index, vcp_code, value)
    }
    #[cfg(not(windows))]
    {
        let _ = (monitor_index, vcp_code, value);
        Err(Win32Error::InvalidInput(
            "DDC/CI is only supported on Windows".into(),
        ))
    }
}

#[cfg(windows)]
mod imp {
    use super::{PhysicalMonitorControl, VCP_BRIGHTNESS, VCP_CONTRAST};
    use crate::{from_wide_slice, to_wide_null, Result, Win32Error};
    use windows_sys::Win32::Foundation::{
        FreeLibrary, GetLastError, BOOL, HANDLE, HMODULE, LPARAM, RECT,
    };
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PhysicalMonitorRaw {
        h_physical_monitor: HANDLE,
        sz_physical_monitor_description: [u16; 128],
    }

    impl PhysicalMonitorRaw {
        fn zeroed() -> Self {
            Self {
                h_physical_monitor: std::ptr::null_mut(),
                sz_physical_monitor_description: [0u16; 128],
            }
        }
    }

    type GetNumMonitorsFn = unsafe extern "system" fn(HMONITOR, *mut u32) -> i32;
    type GetPhysicalMonitorsFn =
        unsafe extern "system" fn(HMONITOR, u32, *mut PhysicalMonitorRaw) -> i32;
    type GetVcpFeatureFn =
        unsafe extern "system" fn(HANDLE, u8, *mut u32, *mut u32, *mut u32) -> i32;
    type SetVcpFeatureFn = unsafe extern "system" fn(HANDLE, u8, u32) -> i32;
    type DestroyPhysicalMonitorsFn =
        unsafe extern "system" fn(u32, *const PhysicalMonitorRaw) -> i32;

    struct Dxva2Api {
        module: HMODULE,
        get_num_monitors: GetNumMonitorsFn,
        get_physical_monitors: GetPhysicalMonitorsFn,
        get_vcp_feature: GetVcpFeatureFn,
        set_vcp_feature: SetVcpFeatureFn,
        destroy_physical_monitors: DestroyPhysicalMonitorsFn,
    }

    impl Dxva2Api {
        unsafe fn load() -> Result<Self> {
            let dll_w = to_wide_null("dxva2.dll");
            let module = LoadLibraryW(dll_w.as_ptr());
            if module.is_null() {
                return Err(Win32Error::Api {
                    api: "LoadLibraryW(dxva2.dll)".into(),
                    code: GetLastError(),
                });
            }

            let resolve = |name: &[u8]| -> Result<unsafe extern "system" fn() -> isize> {
                GetProcAddress(module, name.as_ptr()).ok_or_else(|| {
                    let sym = String::from_utf8_lossy(&name[..name.len().saturating_sub(1)]);
                    Win32Error::InvalidInput(format!("dxva2.dll missing export {sym}"))
                })
            };

            let loaded = (|| -> Result<Self> {
                let get_num_monitors: GetNumMonitorsFn = std::mem::transmute(resolve(
                    b"GetNumberOfPhysicalMonitorsFromHMONITOR\0",
                )?);
                let get_physical_monitors: GetPhysicalMonitorsFn =
                    std::mem::transmute(resolve(b"GetPhysicalMonitorsFromHMONITOR\0")?);
                let get_vcp_feature: GetVcpFeatureFn =
                    std::mem::transmute(resolve(b"GetVCPFeatureAndVCPFeatureReply\0")?);
                let set_vcp_feature: SetVcpFeatureFn =
                    std::mem::transmute(resolve(b"SetVCPFeature\0")?);
                let destroy_physical_monitors: DestroyPhysicalMonitorsFn =
                    std::mem::transmute(resolve(b"DestroyPhysicalMonitors\0")?);
                Ok(Self {
                    module,
                    get_num_monitors,
                    get_physical_monitors,
                    get_vcp_feature,
                    set_vcp_feature,
                    destroy_physical_monitors,
                })
            })();

            if loaded.is_err() {
                FreeLibrary(module);
            }
            loaded
        }
    }

    impl Drop for Dxva2Api {
        fn drop(&mut self) {
            if !self.module.is_null() {
                unsafe {
                    FreeLibrary(self.module);
                }
            }
        }
    }

    struct PhysicalMonitorGuard<'a> {
        api: &'a Dxva2Api,
        monitors: Vec<PhysicalMonitorRaw>,
    }

    impl<'a> PhysicalMonitorGuard<'a> {
        unsafe fn from_hmonitor(api: &'a Dxva2Api, hmon: HMONITOR) -> Option<Self> {
            let mut count: u32 = 0;
            if (api.get_num_monitors)(hmon, &mut count) == 0 || count == 0 {
                return None;
            }
            let mut monitors = vec![PhysicalMonitorRaw::zeroed(); count as usize];
            if (api.get_physical_monitors)(hmon, count, monitors.as_mut_ptr()) == 0 {
                return None;
            }
            Some(Self { api, monitors })
        }
    }

    impl Drop for PhysicalMonitorGuard<'_> {
        fn drop(&mut self) {
            if !self.monitors.is_empty() {
                unsafe {
                    (self.api.destroy_physical_monitors)(
                        self.monitors.len() as u32,
                        self.monitors.as_ptr(),
                    );
                }
            }
        }
    }

    unsafe extern "system" fn enum_monitors_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _lprect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let list = &mut *(lparam as *mut Vec<HMONITOR>);
        list.push(hmonitor);
        1
    }

    unsafe fn enumerate_hmonitors() -> Vec<HMONITOR> {
        let mut hmonitors: Vec<HMONITOR> = Vec::new();
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(enum_monitors_proc),
            (&mut hmonitors as *mut Vec<HMONITOR>) as LPARAM,
        );
        hmonitors
    }

    unsafe fn read_vcp(api: &Dxva2Api, handle: HANDLE, code: u8) -> Option<(u32, u32)> {
        let mut vct: u32 = 0;
        let mut current: u32 = 0;
        let mut maximum: u32 = 0;
        if (api.get_vcp_feature)(handle, code, &mut vct, &mut current, &mut maximum) != 0 {
            Some((current, maximum))
        } else {
            None
        }
    }

    pub fn list_ddcci_monitors() -> Vec<PhysicalMonitorControl> {
        let mut out = Vec::new();
        unsafe {
            let Ok(api) = Dxva2Api::load() else {
                return out;
            };
            let mut global_idx = 0usize;
            for hmon in enumerate_hmonitors() {
                let Some(guard) = PhysicalMonitorGuard::from_hmonitor(&api, hmon) else {
                    continue;
                };
                for pm in &guard.monitors {
                    let description = from_wide_slice(&pm.sz_physical_monitor_description);
                    let brightness = read_vcp(&api, pm.h_physical_monitor, VCP_BRIGHTNESS);
                    let contrast = read_vcp(&api, pm.h_physical_monitor, VCP_CONTRAST);
                    out.push(PhysicalMonitorControl {
                        index: global_idx,
                        description,
                        brightness,
                        contrast,
                    });
                    global_idx += 1;
                }
            }
        }
        out
    }

    pub fn set_ddcci_vcp(monitor_index: usize, vcp_code: u8, value: u32) -> Result<()> {
        unsafe {
            let api = Dxva2Api::load()?;
            let mut global_idx = 0usize;
            for hmon in enumerate_hmonitors() {
                let Some(guard) = PhysicalMonitorGuard::from_hmonitor(&api, hmon) else {
                    continue;
                };
                let count = guard.monitors.len();
                if monitor_index >= global_idx && monitor_index < global_idx + count {
                    let pm = &guard.monitors[monitor_index - global_idx];
                    let ok = (api.set_vcp_feature)(pm.h_physical_monitor, vcp_code, value);
                    if ok == 0 {
                        return Err(Win32Error::Api {
                            api: format!("SetVCPFeature(0x{vcp_code:02X})"),
                            code: GetLastError(),
                        });
                    }
                    return Ok(());
                }
                global_idx += count;
            }
            Err(Win32Error::InvalidInput(format!(
                "Physical monitor index {monitor_index} out of range (found {global_idx})"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_monitor_control_serializes_cleanly() {
        let ctrl = PhysicalMonitorControl {
            index: 0,
            description: "Generic PnP Monitor".into(),
            brightness: Some((75, 100)),
            contrast: Some((50, 100)),
        };
        let json = serde_json::to_string(&ctrl).expect("serialize PhysicalMonitorControl");
        let parsed: PhysicalMonitorControl =
            serde_json::from_str(&json).expect("deserialize PhysicalMonitorControl");
        assert_eq!(parsed.index, 0);
        assert_eq!(parsed.brightness, Some((75, 100)));
        assert_eq!(parsed.contrast, Some((50, 100)));
    }
}
