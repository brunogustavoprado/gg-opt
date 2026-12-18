use crate::{from_wide_slice, to_wide_null, Result, Win32Error};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RegHive {
    Hklm,
    Hkcu,
    Hkcr,
}

impl RegHive {
    pub fn as_str(&self) -> &'static str {
        match self {
            RegHive::Hklm => "HKLM",
            RegHive::Hkcu => "HKCU",
            RegHive::Hkcr => "HKCR",
        }
    }

    pub fn as_reg_header(&self) -> &'static str {
        match self {
            RegHive::Hklm => "HKEY_LOCAL_MACHINE",
            RegHive::Hkcu => "HKEY_CURRENT_USER",
            RegHive::Hkcr => "HKEY_CLASSES_ROOT",
        }
    }
}

impl fmt::Display for RegHive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegValue {
    Dword(u32),
    Qword(u64),
    Sz(String),
    ExpandSz(String),
    MultiSz(Vec<String>),
    Binary(Vec<u8>),
    Raw { reg_type: u32, data: Vec<u8> },
}

impl fmt::Display for RegValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegValue::Dword(v) => write!(f, "DWORD(0x{v:X} / {v})"),
            RegValue::Qword(v) => write!(f, "QWORD(0x{v:X} / {v})"),
            RegValue::Sz(s) => write!(f, "\"{s}\""),
            RegValue::ExpandSz(s) => write!(f, "EXPAND(\"{s}\")"),
            RegValue::MultiSz(list) => write!(f, "MULTI_SZ({})", list.join(", ")),
            RegValue::Binary(b) => write!(f, "BINARY({} bytes)", b.len()),
            RegValue::Raw { reg_type, data } => {
                write!(f, "RAW(type={reg_type}, {} bytes)", data.len())
            }
        }
    }
}

pub fn format_reg_export_line(name: &str, value: &RegValue) -> String {
    let key_name = if name.is_empty() {
        "@".to_string()
    } else {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    };
    match value {
        RegValue::Dword(v) => format!("{key_name}=dword:{v:08x}"),
        RegValue::Qword(v) => {
            let bytes = v.to_le_bytes();
            let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
            format!("{key_name}=hex(b):{}", hex.join(","))
        }
        RegValue::Sz(s) => {
            if s.contains('\r') || s.contains('\n') {
                let mut bytes: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
                bytes.extend_from_slice(&[0, 0]);
                let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
                format!("{key_name}=hex(1):{}", hex.join(","))
            } else {
                let esc = s.replace('\\', "\\\\").replace('"', "\\\"");
                format!("{key_name}=\"{esc}\"")
            }
        }
        RegValue::ExpandSz(s) => {
            let mut bytes: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            bytes.extend_from_slice(&[0, 0]);
            let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
            format!("{key_name}=hex(2):{}", hex.join(","))
        }
        RegValue::MultiSz(list) => {
            let mut bytes: Vec<u8> = Vec::new();
            for item in list {
                bytes.extend(item.encode_utf16().flat_map(|u| u.to_le_bytes()));
                bytes.extend_from_slice(&[0, 0]);
            }
            bytes.extend_from_slice(&[0, 0]);
            let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
            format!("{key_name}=hex(7):{}", hex.join(","))
        }
        RegValue::Binary(b) => {
            let hex: Vec<String> = b.iter().map(|byte| format!("{byte:02x}")).collect();
            format!("{key_name}=hex:{}", hex.join(","))
        }
        RegValue::Raw { reg_type, data } => {
            let hex: Vec<String> = data.iter().map(|byte| format!("{byte:02x}")).collect();
            format!("{key_name}=hex({reg_type:x}):{}", hex.join(","))
        }
    }
}

#[cfg(windows)]
fn hive_handle(hive: RegHive) -> windows_sys::Win32::System::Registry::HKEY {
    use windows_sys::Win32::System::Registry::{
        HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    };
    match hive {
        RegHive::Hklm => HKEY_LOCAL_MACHINE,
        RegHive::Hkcu => HKEY_CURRENT_USER,
        RegHive::Hkcr => HKEY_CLASSES_ROOT,
    }
}

pub fn read_value(hive: RegHive, path: &str, name: &str) -> Result<Option<RegValue>> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, KEY_WOW64_64KEY,
            REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_QWORD, REG_SZ,
        };

        let subkey_w = to_wide_null(path);
        let mut hkey: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            hive_handle(hive),
            subkey_w.as_ptr(),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut hkey,
        );
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if status != ERROR_SUCCESS {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{path}"),
                message: format!("RegOpenKeyExW failed with code {status}"),
            });
        }

        let name_w = to_wide_null(name);
        let mut reg_type: u32 = 0;
        let mut size: u32 = 0;
        let q1 = RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut size,
        );
        if q1 == ERROR_FILE_NOT_FOUND {
            RegCloseKey(hkey);
            return Ok(None);
        }
        if q1 != ERROR_SUCCESS {
            RegCloseKey(hkey);
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{path}\\{name}"),
                message: format!("RegQueryValueExW size failed with code {q1}"),
            });
        }

        let mut buf = vec![0u8; size as usize];
        let q2 = RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr(),
            &mut size,
        );
        RegCloseKey(hkey);
        if q2 != ERROR_SUCCESS {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{path}\\{name}"),
                message: format!("RegQueryValueExW data failed with code {q2}"),
            });
        }
        buf.truncate(size as usize);

        let parsed = match reg_type {
            REG_DWORD if buf.len() >= 4 => {
                RegValue::Dword(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))
            }
            REG_QWORD if buf.len() >= 8 => RegValue::Qword(u64::from_le_bytes([
                buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7],
            ])),
            REG_SZ => {
                let u16s: Vec<u16> = buf
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                RegValue::Sz(from_wide_slice(&u16s))
            }
            REG_EXPAND_SZ => {
                let u16s: Vec<u16> = buf
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                RegValue::ExpandSz(from_wide_slice(&u16s))
            }
            REG_MULTI_SZ => {
                let u16s: Vec<u16> = buf
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let decoded = String::from_utf16_lossy(&u16s);
                let items = decoded
                    .split('\0')
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
                RegValue::MultiSz(items)
            }
            REG_BINARY => RegValue::Binary(buf),
            other => RegValue::Raw {
                reg_type: other,
                data: buf,
            },
        };
        Ok(Some(parsed))
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, path, name);
        Ok(None)
    }
}

pub fn write_value(hive: RegHive, path: &str, name: &str, value: &RegValue) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, KEY_WOW64_64KEY, KEY_WRITE,
            REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_OPTION_NON_VOLATILE, REG_QWORD,
            REG_SZ,
        };

        let subkey_w = to_wide_null(path);
        let mut hkey: HKEY = std::ptr::null_mut();
        let mut disp: u32 = 0;
        let status = RegCreateKeyExW(
            hive_handle(hive),
            subkey_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE | KEY_WOW64_64KEY,
            std::ptr::null(),
            &mut hkey,
            &mut disp,
        );
        if status != ERROR_SUCCESS {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{path}"),
                message: format!("RegCreateKeyExW failed with code {status}"),
            });
        }

        let name_w = to_wide_null(name);
        let (reg_type, bytes): (u32, Vec<u8>) = match value {
            RegValue::Dword(v) => (REG_DWORD, v.to_le_bytes().to_vec()),
            RegValue::Qword(v) => (REG_QWORD, v.to_le_bytes().to_vec()),
            RegValue::Sz(s) => (
                REG_SZ,
                to_wide_null(s)
                    .into_iter()
                    .flat_map(|u| u.to_le_bytes())
                    .collect(),
            ),
            RegValue::ExpandSz(s) => (
                REG_EXPAND_SZ,
                to_wide_null(s)
                    .into_iter()
                    .flat_map(|u| u.to_le_bytes())
                    .collect(),
            ),
            RegValue::MultiSz(list) => {
                let mut out: Vec<u8> = Vec::new();
                for item in list {
                    out.extend(item.encode_utf16().flat_map(|u| u.to_le_bytes()));
                    out.extend_from_slice(&[0, 0]);
                }
                out.extend_from_slice(&[0, 0]);
                (REG_MULTI_SZ, out)
            }
            RegValue::Binary(b) => (REG_BINARY, b.clone()),
            RegValue::Raw { reg_type, data } => (*reg_type, data.clone()),
        };

        let s_status = RegSetValueExW(
            hkey,
            name_w.as_ptr(),
            0,
            reg_type,
            bytes.as_ptr(),
            bytes.len() as u32,
        );
        RegCloseKey(hkey);
        if s_status != ERROR_SUCCESS {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{path}\\{name}"),
                message: format!("RegSetValueExW failed with code {s_status}"),
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, path, name, value);
        Ok(())
    }
}

pub fn delete_value(hive: RegHive, path: &str, name: &str) -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, KEY_WOW64_64KEY, KEY_WRITE,
        };

        let subkey_w = to_wide_null(path);
        let mut hkey: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            hive_handle(hive),
            subkey_w.as_ptr(),
            0,
            KEY_WRITE | KEY_WOW64_64KEY,
            &mut hkey,
        );
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if status != ERROR_SUCCESS {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{path}"),
                message: format!("RegOpenKeyExW failed with code {status}"),
            });
        }
        let name_w = to_wide_null(name);
        let d_status = RegDeleteValueW(hkey, name_w.as_ptr());
        RegCloseKey(hkey);
        if d_status != ERROR_SUCCESS && d_status != ERROR_FILE_NOT_FOUND {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{path}\\{name}"),
                message: format!("RegDeleteValueW failed with code {d_status}"),
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, path, name);
        Ok(())
    }
}

pub fn delete_key_tree(hive: RegHive, path: &str) -> Result<()> {
    let trimmed = path.trim().trim_matches('\\');
    if trimmed.is_empty() {
        return Err(Win32Error::InvalidInput(
            "Refusing to delete empty registry hive root path".into(),
        ));
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegDeleteKeyExW, RegDeleteTreeW, RegOpenKeyExW, HKEY, KEY_READ,
            KEY_WOW64_64KEY, KEY_WRITE,
        };

        let subkey_w = to_wide_null(trimmed);
        let mut hkey: HKEY = std::ptr::null_mut();
        let open_st = RegOpenKeyExW(
            hive_handle(hive),
            subkey_w.as_ptr(),
            0,
            KEY_READ | KEY_WRITE | KEY_WOW64_64KEY,
            &mut hkey,
        );
        if open_st == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if open_st != ERROR_SUCCESS {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{trimmed}"),
                message: format!("RegOpenKeyExW failed with code {open_st}"),
            });
        }
        let tree_st = RegDeleteTreeW(hkey, std::ptr::null());
        RegCloseKey(hkey);
        if tree_st != ERROR_SUCCESS && tree_st != ERROR_FILE_NOT_FOUND {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{trimmed}"),
                message: format!("RegDeleteTreeW failed with code {tree_st}"),
            });
        }
        let key_st = RegDeleteKeyExW(hive_handle(hive), subkey_w.as_ptr(), KEY_WOW64_64KEY, 0);
        if key_st != ERROR_SUCCESS && key_st != ERROR_FILE_NOT_FOUND {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{trimmed}"),
                message: format!("RegDeleteKeyExW failed with code {key_st}"),
            });
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, trimmed);
        Ok(())
    }
}

pub fn key_exists(hive: RegHive, path: &str) -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, HKEY, KEY_READ, KEY_WOW64_64KEY,
        };
        let subkey_w = to_wide_null(path);
        let mut hkey: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            hive_handle(hive),
            subkey_w.as_ptr(),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut hkey,
        );
        if status == ERROR_SUCCESS {
            RegCloseKey(hkey);
            true
        } else {
            false
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, path);
        false
    }
}

pub fn enum_subkeys(hive: RegHive, path: &str) -> Result<Vec<String>> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
        };
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, KEY_READ, KEY_WOW64_64KEY,
        };

        let subkey_w = to_wide_null(path);
        let mut hkey: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            hive_handle(hive),
            subkey_w.as_ptr(),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut hkey,
        );
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(vec![]);
        }
        if status != ERROR_SUCCESS {
            return Err(Win32Error::Registry {
                path: format!("{hive}\\{path}"),
                message: format!("RegOpenKeyExW failed with code {status}"),
            });
        }

        let mut results = Vec::new();
        let mut index = 0u32;
        loop {
            let mut name_buf = vec![0u16; 512];
            let mut name_len = name_buf.len() as u32;
            let e_status = RegEnumKeyExW(
                hkey,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if e_status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if e_status == ERROR_SUCCESS || e_status == ERROR_MORE_DATA {
                results.push(String::from_utf16_lossy(&name_buf[..name_len as usize]));
                index += 1;
            } else {
                break;
            }
        }
        RegCloseKey(hkey);
        Ok(results)
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, path);
        Ok(vec![])
    }
}
