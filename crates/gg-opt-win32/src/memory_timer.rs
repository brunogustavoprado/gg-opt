use crate::{to_wide_null, Result, Win32Error};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MemoryStats {
    pub total_phys_bytes: u64,
    pub avail_phys_bytes: u64,
    pub memory_load_pct: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum MemoryCleanCommand {
    EmptyWorkingSets = 2,
    FlushModifiedList = 3,
    PurgeStandbyList = 4,
    PurgeLowPriorityStandbyList = 5,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TimerResolutionInfo {
    pub min_ms: f32,
    pub max_ms: f32,
    pub current_ms: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SleepBenchmarkResult {
    pub samples: usize,
    pub avg_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
    pub jitter_stdev_ms: f64,
}

pub fn get_memory_status() -> MemoryStats {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut st: MEMORYSTATUSEX = std::mem::zeroed();
        st.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut st) != 0 {
            return MemoryStats {
                total_phys_bytes: st.ullTotalPhys,
                avail_phys_bytes: st.ullAvailPhys,
                memory_load_pct: st.dwMemoryLoad,
            };
        }
    }
    MemoryStats {
        total_phys_bytes: 0,
        avail_phys_bytes: 0,
        memory_load_pct: 0,
    }
}

#[cfg(windows)]
unsafe fn enable_privilege(priv_name: &str) -> Result<()> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, LUID};
    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    if OpenProcessToken(
        GetCurrentProcess(),
        TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
        &mut token,
    ) == 0
    {
        return Err(Win32Error::Api {
            api: "OpenProcessToken".into(),
            code: GetLastError(),
        });
    }

    let priv_w = to_wide_null(priv_name);
    let mut luid = LUID {
        LowPart: 0,
        HighPart: 0,
    };
    if LookupPrivilegeValueW(std::ptr::null(), priv_w.as_ptr(), &mut luid) == 0 {
        let code = GetLastError();
        CloseHandle(token);
        return Err(Win32Error::Api {
            api: "LookupPrivilegeValueW".into(),
            code,
        });
    }

    let tp = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    let ok = AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
    let err = GetLastError();
    CloseHandle(token);
    if ok == 0 || err != 0 {
        return Err(Win32Error::Api {
            api: "AdjustTokenPrivileges".into(),
            code: err,
        });
    }
    Ok(())
}

pub fn purge_memory_list(cmd: MemoryCleanCommand) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

        let _ = enable_privilege("SeProfileSingleProcessPrivilege");
        let ntdll_w = to_wide_null("ntdll.dll");
        let hmod = GetModuleHandleW(ntdll_w.as_ptr());
        if hmod.is_null() {
            return Err(Win32Error::InvalidInput("ntdll.dll not loaded".into()));
        }
        let proc = GetProcAddress(hmod, b"NtSetSystemInformation\0".as_ptr());
        let Some(func) = proc else {
            return Err(Win32Error::InvalidInput(
                "NtSetSystemInformation missing".into(),
            ));
        };
        type NtSetSystemInfoFn =
            unsafe extern "system" fn(u32, *const core::ffi::c_void, u32) -> i32;
        let nt_set_sys_info: NtSetSystemInfoFn = std::mem::transmute(func);
        let mut command = cmd as u32;
        let status = nt_set_sys_info(
            0x50,
            &mut command as *mut u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if status < 0 {
            return Err(Win32Error::NtStatus {
                api: "NtSetSystemInformation(SystemMemoryListInformation)".into(),
                status,
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
        Ok(())
    }
}

pub fn query_timer_resolution() -> Result<TimerResolutionInfo> {
    #[cfg(windows)]
    unsafe {
        use std::sync::OnceLock;
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        type NtQueryTimerFn = unsafe extern "system" fn(*mut u32, *mut u32, *mut u32) -> i32;
        static FN_CACHE: OnceLock<Option<NtQueryTimerFn>> = OnceLock::new();
        let func = *FN_CACHE.get_or_init(|| {
            let ntdll_w = to_wide_null("ntdll.dll");
            let hmod = GetModuleHandleW(ntdll_w.as_ptr());
            if hmod.is_null() {
                return None;
            }
            GetProcAddress(hmod, b"NtQueryTimerResolution\0".as_ptr())
                .map(|p| std::mem::transmute(p))
        });
        let Some(f) = func else {
            return Err(Win32Error::InvalidInput(
                "NtQueryTimerResolution missing".into(),
            ));
        };
        let (mut min_r, mut max_r, mut cur_r) = (0u32, 0u32, 0u32);
        let st = f(&mut min_r, &mut max_r, &mut cur_r);
        if st < 0 {
            return Err(Win32Error::NtStatus {
                api: "NtQueryTimerResolution".into(),
                status: st,
            });
        }
        Ok(TimerResolutionInfo {
            min_ms: min_r as f32 / 10_000.0,
            max_ms: max_r as f32 / 10_000.0,
            current_ms: cur_r as f32 / 10_000.0,
        })
    }
    #[cfg(not(windows))]
    {
        Ok(TimerResolutionInfo {
            min_ms: 15.625,
            max_ms: 0.5,
            current_ms: 15.625,
        })
    }
}

#[cfg(windows)]
static TIMER_REFCOUNT: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

pub fn set_timer_resolution(desired_100ns: u32, enable: bool) -> Result<f32> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        let ntdll_w = to_wide_null("ntdll.dll");
        let hmod = GetModuleHandleW(ntdll_w.as_ptr());
        if hmod.is_null() {
            return Err(Win32Error::InvalidInput("ntdll.dll handle unavailable".into()));
        }
        let proc = GetProcAddress(hmod, b"NtSetTimerResolution\0".as_ptr());
        let Some(func) = proc else {
            return Err(Win32Error::InvalidInput(
                "NtSetTimerResolution missing".into(),
            ));
        };
        let mut refs = TIMER_REFCOUNT.lock().unwrap_or_else(|e| e.into_inner());
        let should_call_enable = if enable {
            *refs = refs.saturating_add(1);
            Some(1u8)
        } else if *refs > 0 {
            *refs -= 1;
            if *refs == 0 {
                Some(0u8)
            } else {
                None
            }
        } else {
            None
        };
        type NtSetTimerFn = unsafe extern "system" fn(u32, u8, *mut u32) -> i32;
        if let Some(flag) = should_call_enable {
            let f: NtSetTimerFn = std::mem::transmute(func);
            let mut cur_r = 0u32;
            let st = f(desired_100ns, flag, &mut cur_r);
            if st < 0 {
                if enable {
                    *refs = refs.saturating_sub(1);
                }
                return Err(Win32Error::NtStatus {
                    api: "NtSetTimerResolution".into(),
                    status: st,
                });
            }
            Ok(cur_r as f32 / 10_000.0)
        } else {
            drop(refs);
            Ok(query_timer_resolution().map(|q| q.current_ms).unwrap_or(1.0))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (desired_100ns, enable);
        Ok(0.5)
    }
}

pub fn measure_sleep_jitter(samples: usize) -> SleepBenchmarkResult {
    let count = samples.clamp(5, 200);
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Performance::{
            QueryPerformanceCounter, QueryPerformanceFrequency,
        };
        let mut freq: i64 = 1;
        QueryPerformanceFrequency(&mut freq);
        let mut deltas = Vec::with_capacity(count);
        for _ in 0..count {
            let mut t0: i64 = 0;
            let mut t1: i64 = 0;
            QueryPerformanceCounter(&mut t0);
            std::thread::sleep(std::time::Duration::from_millis(1));
            QueryPerformanceCounter(&mut t1);
            let ms = ((t1 - t0) as f64 * 1000.0) / freq as f64;
            deltas.push(ms);
        }
        let avg = deltas.iter().sum::<f64>() / deltas.len() as f64;
        let min = deltas.iter().copied().fold(f64::INFINITY, f64::min);
        let max = deltas.iter().copied().fold(0.0_f64, f64::max);
        let var = deltas
            .iter()
            .map(|d| (d - avg).powi(2))
            .sum::<f64>()
            / deltas.len() as f64;
        SleepBenchmarkResult {
            samples: count,
            avg_ms: avg,
            min_ms: min,
            max_ms: max,
            jitter_stdev_ms: var.sqrt(),
        }
    }
    #[cfg(not(windows))]
    {
        SleepBenchmarkResult {
            samples: count,
            avg_ms: 1.0,
            min_ms: 1.0,
            max_ms: 1.0,
            jitter_stdev_ms: 0.0,
        }
    }
}
