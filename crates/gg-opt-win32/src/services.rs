use crate::{to_wide_null, Result, Win32Error};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceStartType {
    Boot,
    System,
    Auto,
    Demand,
    Disabled,
}

impl ServiceStartType {
    pub fn as_win32(&self) -> u32 {
        match self {
            ServiceStartType::Boot => 0,
            ServiceStartType::System => 1,
            ServiceStartType::Auto => 2,
            ServiceStartType::Demand => 3,
            ServiceStartType::Disabled => 4,
        }
    }

    pub fn from_win32(v: u32) -> Option<Self> {
        match v {
            0 => Some(ServiceStartType::Boot),
            1 => Some(ServiceStartType::System),
            2 => Some(ServiceStartType::Auto),
            3 => Some(ServiceStartType::Demand),
            4 => Some(ServiceStartType::Disabled),
            _ => None,
        }
    }
}

impl fmt::Display for ServiceStartType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ServiceStartType::Boot => f.write_str("Boot"),
            ServiceStartType::System => f.write_str("System"),
            ServiceStartType::Auto => f.write_str("Automatic"),
            ServiceStartType::Demand => f.write_str("Manual"),
            ServiceStartType::Disabled => f.write_str("Disabled"),
        }
    }
}

pub fn query_service_start_type(service_name: &str) -> Result<Option<ServiceStartType>> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_SERVICE_DOES_NOT_EXIST};
        use windows_sys::Win32::System::Services::{
            CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceConfigW,
            QUERY_SERVICE_CONFIGW, SC_MANAGER_CONNECT, SERVICE_QUERY_CONFIG,
        };

        let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("OpenSCManagerW failed ({})", GetLastError()),
            });
        }
        let svc_w = to_wide_null(service_name);
        let svc = OpenServiceW(scm, svc_w.as_ptr(), SERVICE_QUERY_CONFIG);
        if svc.is_null() {
            let err = GetLastError();
            CloseServiceHandle(scm);
            if err == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok(None);
            }
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("OpenServiceW failed ({err})"),
            });
        }

        let mut needed = 0u32;
        QueryServiceConfigW(svc, std::ptr::null_mut(), 0, &mut needed);
        let byte_len = needed.max(512) as usize;
        let words = byte_len.div_ceil(std::mem::size_of::<usize>());
        let mut buf = vec![0usize; words];
        let ok = QueryServiceConfigW(
            svc,
            buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW,
            (buf.len() * std::mem::size_of::<usize>()) as u32,
            &mut needed,
        );
        let err = GetLastError();
        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
        if ok == 0 {
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("QueryServiceConfigW failed ({err})"),
            });
        }
        let cfg = &*(buf.as_ptr() as *const QUERY_SERVICE_CONFIGW);
        Ok(ServiceStartType::from_win32(cfg.dwStartType))
    }
    #[cfg(not(windows))]
    {
        let _ = service_name;
        Ok(None)
    }
}

pub fn set_service_start_type(service_name: &str, start_type: ServiceStartType) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_SERVICE_DOES_NOT_EXIST};
        use windows_sys::Win32::System::Services::{
            ChangeServiceConfigW, CloseServiceHandle, OpenSCManagerW, OpenServiceW,
            SC_MANAGER_CONNECT, SERVICE_CHANGE_CONFIG, SERVICE_NO_CHANGE,
        };

        let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("OpenSCManagerW failed ({})", GetLastError()),
            });
        }
        let svc_w = to_wide_null(service_name);
        let svc = OpenServiceW(scm, svc_w.as_ptr(), SERVICE_CHANGE_CONFIG);
        if svc.is_null() {
            let err = GetLastError();
            CloseServiceHandle(scm);
            if err == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok(());
            }
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("OpenServiceW failed ({err})"),
            });
        }

        let ok = ChangeServiceConfigW(
            svc,
            SERVICE_NO_CHANGE,
            start_type.as_win32(),
            SERVICE_NO_CHANGE,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
        );
        let err = GetLastError();
        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
        if ok == 0 {
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("ChangeServiceConfigW failed ({err})"),
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (service_name, start_type);
        Ok(())
    }
}

pub fn stop_service(service_name: &str) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{
            GetLastError, ERROR_SERVICE_CANNOT_ACCEPT_CTRL, ERROR_SERVICE_DOES_NOT_EXIST,
            ERROR_SERVICE_NOT_ACTIVE,
        };
        use windows_sys::Win32::System::Services::{
            CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
            SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_STATUS,
            SERVICE_STOP, SERVICE_STOPPED,
        };

        let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("OpenSCManagerW failed ({})", GetLastError()),
            });
        }
        let svc_w = to_wide_null(service_name);
        let svc = OpenServiceW(scm, svc_w.as_ptr(), SERVICE_STOP | SERVICE_QUERY_STATUS);
        if svc.is_null() {
            let err = GetLastError();
            CloseServiceHandle(scm);
            if err == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok(());
            }
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("OpenServiceW failed ({err})"),
            });
        }
        let mut status: SERVICE_STATUS = std::mem::zeroed();
        if QueryServiceStatus(svc, &mut status) != 0 && status.dwCurrentState == SERVICE_STOPPED {
            CloseServiceHandle(svc);
            CloseServiceHandle(scm);
            return Ok(());
        }
        let ctrl_ok = ControlService(svc, SERVICE_CONTROL_STOP, &mut status);
        if ctrl_ok == 0 {
            let err = GetLastError();
            if err != ERROR_SERVICE_NOT_ACTIVE && err != ERROR_SERVICE_CANNOT_ACCEPT_CTRL {
                CloseServiceHandle(svc);
                CloseServiceHandle(scm);
                return Err(Win32Error::Service {
                    service: service_name.to_string(),
                    message: format!("ControlService(STOP) failed ({err})"),
                });
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if QueryServiceStatus(svc, &mut status) != 0 && status.dwCurrentState == SERVICE_STOPPED
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = service_name;
        Ok(())
    }
}

pub fn start_service(service_name: &str) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{
            GetLastError, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST,
        };
        use windows_sys::Win32::System::Services::{
            CloseServiceHandle, OpenSCManagerW, OpenServiceW, StartServiceW, SC_MANAGER_CONNECT,
            SERVICE_START,
        };

        let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("OpenSCManagerW failed ({})", GetLastError()),
            });
        }
        let svc_w = to_wide_null(service_name);
        let svc = OpenServiceW(scm, svc_w.as_ptr(), SERVICE_START);
        if svc.is_null() {
            let err = GetLastError();
            CloseServiceHandle(scm);
            if err == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok(());
            }
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("OpenServiceW failed ({err})"),
            });
        }
        let start_ok = StartServiceW(svc, 0, std::ptr::null());
        let err = GetLastError();
        CloseServiceHandle(svc);
        CloseServiceHandle(scm);
        if start_ok == 0 && err != ERROR_SERVICE_ALREADY_RUNNING {
            return Err(Win32Error::Service {
                service: service_name.to_string(),
                message: format!("StartServiceW failed ({err})"),
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = service_name;
        Ok(())
    }
}
