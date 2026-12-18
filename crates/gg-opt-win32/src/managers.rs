use crate::commands::run_powershell;
use crate::registry::{self, RegHive, RegValue};
use crate::services::ServiceStartType;
use crate::{Result, Win32Error};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const PROTECTED_APPX_PREFIXES: &[&str] = &[
    "Microsoft.WindowsStore",
    "Microsoft.DesktopAppInstaller",
    "Microsoft.VCLibs",
    "Microsoft.UI.Xaml",
    "Microsoft.NET.Native",
    "Microsoft.WebMediaExtensions",
    "Microsoft.HEVCVideoExtension",
    "Microsoft.SecHealthUI",
    "MicrosoftWindows.Client.Core",
    "Microsoft.WindowsTerminal",
];

const SERVICES_ROOT: &str = r"SYSTEM\CurrentControlSet\Services";
const AUTORUNS_DISABLED_SUFFIX: &str = r"\AutorunsDisabled";

const STARTUP_LOCATIONS: &[(RegHive, &str)] = &[
    (RegHive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Run"),
    (RegHive::Hklm, r"Software\Microsoft\Windows\CurrentVersion\Run"),
    (RegHive::Hklm, r"Software\Microsoft\Windows\CurrentVersion\RunOnce"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppxItem {
    pub name: String,
    pub package_full_name: String,
    pub is_protected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceItem {
    pub name: String,
    pub display_name: String,
    pub start_type: ServiceStartType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupItem {
    pub hive: RegHive,
    pub key_path: String,
    pub name: String,
    pub command: String,
    pub quarantined: bool,
}

pub fn is_protected_appx(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    PROTECTED_APPX_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(&prefix.to_ascii_lowercase()))
}

pub fn list_installed_appx() -> Vec<AppxItem> {
    let raw = match run_powershell(
        "Get-AppxPackage | Select-Object Name, PackageFullName | ConvertTo-Json -Compress",
    ) {
        Ok(out) if !out.is_empty() => out,
        _ => return Vec::new(),
    };

    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };

    let entries = match parsed {
        Value::Array(arr) => arr,
        obj @ Value::Object(_) => vec![obj],
        _ => return Vec::new(),
    };

    let mut items: Vec<AppxItem> = entries
        .into_iter()
        .filter_map(|entry| {
            let name = entry.get("Name")?.as_str()?.trim().to_string();
            let package_full_name = entry
                .get("PackageFullName")?
                .as_str()?
                .trim()
                .to_string();
            if name.is_empty() || package_full_name.is_empty() {
                return None;
            }
            let is_protected = is_protected_appx(&name);
            Some(AppxItem {
                name,
                package_full_name,
                is_protected,
            })
        })
        .collect();

    items.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    items
}

pub fn remove_appx_package(full_name: &str) -> Result<()> {
    let trimmed = full_name.trim();
    if trimmed.is_empty() {
        return Err(Win32Error::InvalidInput(
            "PackageFullName cannot be empty".to_string(),
        ));
    }
    if is_protected_appx(trimmed) {
        return Err(Win32Error::InvalidInput(format!(
            "Cannot remove protected AppX package: {trimmed}"
        )));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '~'))
    {
        return Err(Win32Error::InvalidInput(format!(
            "Invalid AppX PackageFullName characters: {trimmed}"
        )));
    }

    let script = format!("Remove-AppxPackage -Package '{trimmed}' -ErrorAction Stop");
    run_powershell(&script)?;
    Ok(())
}

fn clean_service_display_name(raw: &str, fallback_name: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback_name.to_string();
    }
    if !trimmed.starts_with('@') {
        return trimmed.to_string();
    }
    if let Some((_, after_semi)) = trimmed.split_once(';') {
        let cleaned = after_semi.trim();
        if !cleaned.is_empty() {
            return cleaned.to_string();
        }
    }
    if let Some((_, after_comma)) = trimmed.rsplit_once(',') {
        let cleaned = after_comma.trim();
        if !cleaned.is_empty() && cleaned.parse::<i64>().is_err() {
            return cleaned.to_string();
        }
    }
    fallback_name.to_string()
}

pub fn list_windows_services() -> Vec<ServiceItem> {
    let subkeys = match registry::enum_subkeys(RegHive::Hklm, SERVICES_ROOT) {
        Ok(keys) => keys,
        Err(_) => return Vec::new(),
    };

    let mut items = Vec::new();
    for name in subkeys {
        let path = format!(r"{SERVICES_ROOT}\{name}");

        let svc_type = match registry::read_value(RegHive::Hklm, &path, "Type") {
            Ok(Some(RegValue::Dword(t))) => t,
            _ => continue,
        };
        if svc_type == 1 || svc_type == 2 || svc_type < 16 {
            continue;
        }

        let start_raw = match registry::read_value(RegHive::Hklm, &path, "Start") {
            Ok(Some(RegValue::Dword(s))) => s,
            _ => continue,
        };
        let Some(start_type) = ServiceStartType::from_win32(start_raw) else {
            continue;
        };

        let display_name = match registry::read_value(RegHive::Hklm, &path, "DisplayName") {
            Ok(Some(RegValue::Sz(s) | RegValue::ExpandSz(s))) => {
                clean_service_display_name(&s, &name)
            }
            _ => name.clone(),
        };

        items.push(ServiceItem {
            name,
            display_name,
            start_type,
        });
    }

    items.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    items
}

fn enum_startup_key(hive: RegHive, key_path: &str, quarantined: bool) -> Vec<StartupItem> {
    #[cfg(windows)]
    unsafe {
        use crate::{from_wide_slice, to_wide_null};
        use windows_sys::Win32::Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
        };
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT,
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, REG_EXPAND_SZ,
            REG_SZ,
        };

        let root = match hive {
            RegHive::Hklm => HKEY_LOCAL_MACHINE,
            RegHive::Hkcu => HKEY_CURRENT_USER,
            RegHive::Hkcr => HKEY_CLASSES_ROOT,
        };

        let subkey_w = to_wide_null(key_path);
        let mut hkey: HKEY = std::ptr::null_mut();
        let open_status = RegOpenKeyExW(
            root,
            subkey_w.as_ptr(),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut hkey,
        );
        if open_status == ERROR_FILE_NOT_FOUND || open_status != ERROR_SUCCESS {
            return Vec::new();
        }

        let mut items = Vec::new();
        let mut index = 0u32;
        let mut name_buf = vec![0u16; 512];
        let mut data_buf = vec![0u8; 2048];
        let mut retries = 0u8;

        loop {
            let mut name_len = name_buf.len() as u32;
            let mut data_len = data_buf.len() as u32;
            let mut reg_type = 0u32;

            let status = RegEnumValueW(
                hkey,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null(),
                &mut reg_type,
                data_buf.as_mut_ptr(),
                &mut data_len,
            );

            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status == ERROR_MORE_DATA {
                retries += 1;
                if retries > 4 {
                    retries = 0;
                    index += 1;
                    continue;
                }
                let next_name_len = (name_len as usize + 1).max(name_buf.len() * 2);
                let next_data_len = (data_len as usize + 2).max(data_buf.len() * 2);
                name_buf.resize(next_name_len, 0);
                data_buf.resize(next_data_len, 0);
                continue;
            }
            if status != ERROR_SUCCESS {
                break;
            }

            retries = 0;
            index += 1;

            let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            if name.is_empty() {
                continue;
            }

            if reg_type != REG_SZ && reg_type != REG_EXPAND_SZ {
                continue;
            }

            let u16s: Vec<u16> = data_buf[..data_len as usize]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let command = from_wide_slice(&u16s);

            items.push(StartupItem {
                hive,
                key_path: key_path.to_string(),
                name,
                command,
                quarantined,
            });
        }

        RegCloseKey(hkey);
        items
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, key_path, quarantined);
        Vec::new()
    }
}

pub fn list_startup_items() -> Vec<StartupItem> {
    let mut items = Vec::new();
    for &(hive, base_path) in STARTUP_LOCATIONS {
        items.extend(enum_startup_key(hive, base_path, false));
        let disabled_path = format!("{base_path}{AUTORUNS_DISABLED_SUFFIX}");
        items.extend(enum_startup_key(hive, &disabled_path, true));
    }

    items.sort_by(|a, b| {
        a.quarantined
            .cmp(&b.quarantined)
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.hive.as_str().cmp(b.hive.as_str()))
    });
    items
}

pub fn toggle_startup_quarantine(item: &StartupItem) -> Result<()> {
    if item.name.trim().is_empty() {
        return Err(Win32Error::InvalidInput(
            "Startup item name cannot be empty".to_string(),
        ));
    }

    let target_path = if item.quarantined {
        item.key_path
            .strip_suffix(AUTORUNS_DISABLED_SUFFIX)
            .ok_or_else(|| {
                Win32Error::InvalidInput(format!(
                    "Quarantined startup path missing {AUTORUNS_DISABLED_SUFFIX}: {}",
                    item.key_path
                ))
            })?
            .to_string()
    } else {
        let base_path = item
            .key_path
            .strip_suffix(AUTORUNS_DISABLED_SUFFIX)
            .unwrap_or(&item.key_path);
        format!("{base_path}{AUTORUNS_DISABLED_SUFFIX}")
    };

    let value = match registry::read_value(item.hive, &item.key_path, &item.name) {
        Ok(Some(existing)) => existing,
        Ok(None) => {
            return Err(Win32Error::InvalidInput(format!(
                "Startup value '{}' no longer exists at {}",
                item.name, item.key_path
            )));
        }
        Err(e) => return Err(e),
    };

    registry::write_value(item.hive, &target_path, &item.name, &value)?;
    if let Err(e) = registry::delete_value(item.hive, &item.key_path, &item.name) {
        let _ = registry::delete_value(item.hive, &target_path, &item.name);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_appx_matches_core_packages_and_allows_bloat() {
        assert!(is_protected_appx("Microsoft.WindowsStore"));
        assert!(is_protected_appx(
            "Microsoft.WindowsStore_22403.1401.1.0_x64__8wekyb3d8bbwe"
        ));
        assert!(is_protected_appx("Microsoft.DesktopAppInstaller"));
        assert!(is_protected_appx("Microsoft.VCLibs.140.00"));
        assert!(is_protected_appx("Microsoft.UI.Xaml.2.8"));
        assert!(is_protected_appx("Microsoft.NET.Native.Framework.2.2"));
        assert!(is_protected_appx("Microsoft.WebMediaExtensions"));
        assert!(is_protected_appx("Microsoft.HEVCVideoExtension"));
        assert!(is_protected_appx("Microsoft.SecHealthUI"));
        assert!(is_protected_appx("MicrosoftWindows.Client.Core"));
        assert!(is_protected_appx("microsoft.windowsterminal"));

        assert!(!is_protected_appx("Microsoft.BingWeather"));
        assert!(!is_protected_appx("Microsoft.XboxGamingOverlay"));
        assert!(!is_protected_appx(""));
    }

    #[test]
    fn service_display_name_cleaning_handles_resource_refs() {
        assert_eq!(
            clean_service_display_name("Windows Update", "wuauserv"),
            "Windows Update"
        );
        assert_eq!(
            clean_service_display_name("@%SystemRoot%\\system32\\wuauserv.dll,-100", "wuauserv"),
            "wuauserv"
        );
        assert_eq!(
            clean_service_display_name("@foo.dll,-1;Friendly Service", "foosvc"),
            "Friendly Service"
        );
    }
}
