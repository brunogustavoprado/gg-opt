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
        let mut out = Vec::new();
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
