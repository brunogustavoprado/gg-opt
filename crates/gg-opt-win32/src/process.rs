use crate::{from_wide_slice, to_wide_null, Result, Win32Error};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessEntry {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub thread_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessPriority {
    Idle,
    BelowNormal,
    Normal,
    High,
}

pub fn list_processes() -> Vec<ProcessEntry> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };

        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return vec![];
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut out = Vec::with_capacity(256);
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                out.push(ProcessEntry {
                    pid: entry.th32ProcessID,
                    parent_pid: entry.th32ParentProcessID,
                    name: from_wide_slice(&entry.szExeFile),
                    thread_count: entry.cntThreads,
                });
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        out
    }
    #[cfg(not(windows))]
    {
        vec![]
    }
}

pub fn set_process_priority(pid: u32, prio: ProcessPriority) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
            IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_SET_INFORMATION,
        };

        let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if h.is_null() {
            return Err(Win32Error::Api {
                api: "OpenProcess".into(),
                code: GetLastError(),
            });
        }
        let class = match prio {
            ProcessPriority::Idle => IDLE_PRIORITY_CLASS,
            ProcessPriority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
            ProcessPriority::Normal => NORMAL_PRIORITY_CLASS,
            ProcessPriority::High => HIGH_PRIORITY_CLASS,
        };
        let ok = SetPriorityClass(h, class);
        let code = GetLastError();
        CloseHandle(h);
        if ok == 0 {
            return Err(Win32Error::Api {
                api: "SetPriorityClass".into(),
                code,
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, prio);
        Ok(())
    }
}

pub fn trim_process_working_set(pid: u32) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
        use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        };

        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, 0, pid);
        if h.is_null() {
            return Err(Win32Error::Api {
                api: "OpenProcess".into(),
                code: GetLastError(),
            });
        }
        let ok = EmptyWorkingSet(h);
        let code = GetLastError();
        CloseHandle(h);
        if ok == 0 {
            return Err(Win32Error::Api {
                api: "EmptyWorkingSet".into(),
                code,
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Ok(())
    }
}

pub fn suspend_or_resume_process(pid: u32, suspend: bool) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME};

        let h = OpenProcess(PROCESS_SUSPEND_RESUME, 0, pid);
        if h.is_null() {
            return Err(Win32Error::Api {
                api: "OpenProcess(PROCESS_SUSPEND_RESUME)".into(),
                code: GetLastError(),
            });
        }
        let ntdll = GetModuleHandleW(to_wide_null("ntdll.dll").as_ptr());
        if ntdll.is_null() {
            CloseHandle(h);
            return Err(Win32Error::InvalidInput("ntdll.dll handle unavailable".into()));
        }
        let name: &[u8] = if suspend {
            b"NtSuspendProcess\0"
        } else {
            b"NtResumeProcess\0"
        };
        let proc = GetProcAddress(ntdll, name.as_ptr());
        let Some(func) = proc else {
            CloseHandle(h);
            return Err(Win32Error::InvalidInput("NtSuspend/ResumeProcess missing".into()));
        };
        type NtSuspendFn = unsafe extern "system" fn(windows_sys::Win32::Foundation::HANDLE) -> i32;
        let f: NtSuspendFn = std::mem::transmute(func);
        let st = f(h);
        CloseHandle(h);
        if st < 0 {
            return Err(Win32Error::NtStatus {
                api: "NtSuspend/ResumeProcess".into(),
                status: st,
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, suspend);
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailedProcess {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub thread_count: u32,
    pub working_set_mb: f64,
    pub priority_label: String,
}

#[cfg(windows)]
#[allow(dead_code)]
#[repr(C)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}

#[cfg(windows)]
fn resolve_k32_get_process_memory_info() -> Option<
    unsafe extern "system" fn(
        windows_sys::Win32::Foundation::HANDLE,
        *mut ProcessMemoryCounters,
        u32,
    ) -> windows_sys::Win32::Foundation::BOOL,
> {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{BOOL, HANDLE};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    type K32GetProcessMemoryInfoFn =
        unsafe extern "system" fn(HANDLE, *mut ProcessMemoryCounters, u32) -> BOOL;

    static K32_GET_MEM_INFO: OnceLock<Option<K32GetProcessMemoryInfoFn>> = OnceLock::new();
    *K32_GET_MEM_INFO.get_or_init(|| unsafe {
        let k32 = GetModuleHandleW(to_wide_null("kernel32.dll").as_ptr());
        if k32.is_null() {
            return None;
        }
        GetProcAddress(k32, b"K32GetProcessMemoryInfo\0".as_ptr())
            .map(|f| std::mem::transmute::<_, K32GetProcessMemoryInfoFn>(f))
    })
}

#[cfg(windows)]
fn priority_class_label(class: u32) -> &'static str {
    use windows_sys::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
        IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, REALTIME_PRIORITY_CLASS,
    };

    match class {
        IDLE_PRIORITY_CLASS => "Idle",
        BELOW_NORMAL_PRIORITY_CLASS => "Below Normal",
        NORMAL_PRIORITY_CLASS => "Normal",
        ABOVE_NORMAL_PRIORITY_CLASS => "Above Normal",
        HIGH_PRIORITY_CLASS => "High",
        REALTIME_PRIORITY_CLASS => "Realtime",
        _ => "Unknown",
    }
}

pub fn list_processes_detailed() -> Vec<DetailedProcess> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        use windows_sys::Win32::System::Threading::{
            GetPriorityClass, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return vec![];
        }

        let get_mem_info = resolve_k32_get_process_memory_info();
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut out = Vec::with_capacity(256);

        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let pid = entry.th32ProcessID;
                let mut working_set_mb = 0.0;
                let mut priority_label = String::from("Unknown");

                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !h.is_null() {
                    if let Some(mem_fn) = get_mem_info {
                        let mut pmc: ProcessMemoryCounters = std::mem::zeroed();
                        pmc.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
                        if mem_fn(h, &mut pmc, pmc.cb) != 0 {
                            working_set_mb = pmc.working_set_size as f64 / (1024.0 * 1024.0);
                        }
                    }
                    let prio_class = GetPriorityClass(h);
                    if prio_class != 0 {
                        priority_label = String::from(priority_class_label(prio_class));
                    }
                    CloseHandle(h);
                }

                out.push(DetailedProcess {
                    pid,
                    parent_pid: entry.th32ParentProcessID,
                    name: from_wide_slice(&entry.szExeFile),
                    thread_count: entry.cntThreads,
                    working_set_mb,
                    priority_label,
                });

                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }

        CloseHandle(snap);
        out.sort_by(|a, b| b.working_set_mb.total_cmp(&a.working_set_mb));
        out
    }
    #[cfg(not(windows))]
    {
        vec![]
    }
}

pub fn terminate_process(pid: u32) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, TerminateProcess, PROCESS_TERMINATE,
        };

        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return Err(Win32Error::Api {
                api: "OpenProcess(PROCESS_TERMINATE)".into(),
                code: GetLastError(),
            });
        }
        let ok = TerminateProcess(h, 1);
        let code = GetLastError();
        CloseHandle(h);
        if ok == 0 {
            return Err(Win32Error::Api {
                api: "TerminateProcess".into(),
                code,
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Ok(())
    }
}

pub fn set_process_affinity(pid: u32, core_mask: usize) -> Result<()> {
    if core_mask == 0 {
        return Err(Win32Error::InvalidInput(
            "core_mask must be non-zero".into(),
        ));
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, SetProcessAffinityMask, PROCESS_SET_INFORMATION,
        };

        let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if h.is_null() {
            return Err(Win32Error::Api {
                api: "OpenProcess(PROCESS_SET_INFORMATION)".into(),
                code: GetLastError(),
            });
        }
        let ok = SetProcessAffinityMask(h, core_mask);
        let code = GetLastError();
        CloseHandle(h);
        if ok == 0 {
            return Err(Win32Error::Api {
                api: "SetProcessAffinityMask".into(),
                code,
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Ok(())
    }
}

pub fn kill_explorer() -> Result<()> {
    let mut first_err: Option<Win32Error> = None;
    for proc_entry in list_processes() {
        if proc_entry.name.eq_ignore_ascii_case("explorer.exe") {
            if let Err(e) = terminate_process(proc_entry.pid) {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }
    if let Some(err) = first_err {
        return Err(err);
    }
    Ok(())
}

pub fn launch_explorer() -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::DETACHED_PROCESS;

        let exe = std::env::var("SystemRoot")
            .map(|root| format!("{root}\\explorer.exe"))
            .unwrap_or_else(|_| String::from("C:\\Windows\\explorer.exe"));
        std::process::Command::new(&exe)
            .creation_flags(DETACHED_PROCESS)
            .spawn()
            .map_err(|e| Win32Error::Command {
                program: exe,
                message: e.to_string(),
            })?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

/// Hint Windows to trim idle pages from the current process working set (e.g. when hiding to tray).
pub fn trim_current_process_working_set() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detailed_process_list_is_sorted_descending() {
        let procs = list_processes_detailed();
        #[cfg(windows)]
        assert!(!procs.is_empty());
        for pair in procs.windows(2) {
            assert!(pair[0].working_set_mb >= pair[1].working_set_mb);
        }
    }
}
