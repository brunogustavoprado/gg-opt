pub mod cleaner;
pub mod commands;
pub mod ddcci;
pub mod display_edid;
pub mod exterminator;
pub mod fps_tracker;
pub mod game_scanner;
pub mod gpu_tuner;
pub mod managers;
pub mod memory_timer;
pub mod native_overlay;
pub mod pci_msi;
pub mod process;
pub mod registry;
pub mod restore;
pub mod services;
pub mod speake;
pub mod tray;
pub mod updater;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Win32Error {
    #[error("Registry error at {path}: {message}")]
    Registry { path: String, message: String },
    #[error("Service error for {service}: {message}")]
    Service { service: String, message: String },
    #[error("Win32 API error ({api}): code {code}")]
    Api { api: String, code: u32 },
    #[error("NTSTATUS error ({api}): 0x{status:08x}")]
    NtStatus { api: String, status: i32 },
    #[error("Command failed ({program}): {message}")]
    Command { program: String, message: String },
    #[error("Invalid input: {0}")]
    InvalidInput(String),
}

pub type Result<T> = std::result::Result<T, Win32Error>;

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn is_elevated() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::BOOL;
        use windows_sys::Win32::Security::{
            AllocateAndInitializeSid, CheckTokenMembership, FreeSid, SECURITY_NT_AUTHORITY,
        };
        const SECURITY_BUILTIN_DOMAIN_RID: u32 = 0x0000_0020;
        const DOMAIN_ALIAS_RID_ADMINS: u32 = 0x0000_0220;
        let nt_authority = SECURITY_NT_AUTHORITY;
        let mut admins_group = std::ptr::null_mut();
        let ok = AllocateAndInitializeSid(
            &nt_authority,
            2,
            SECURITY_BUILTIN_DOMAIN_RID,
            DOMAIN_ALIAS_RID_ADMINS,
            0,
            0,
            0,
            0,
            0,
            0,
            &mut admins_group,
        );
        if ok == 0 {
            return false;
        }
        let mut is_member: BOOL = 0;
        let check = CheckTokenMembership(std::ptr::null_mut(), admins_group, &mut is_member);
        FreeSid(admins_group);
        check != 0 && is_member != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}
