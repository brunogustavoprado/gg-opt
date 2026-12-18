use gg_opt_win32::memory_timer::get_memory_status;
use gg_opt_win32::registry::{self, RegHive, RegValue};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

impl GpuVendor {
    pub fn label(&self) -> &'static str {
        match self {
            GpuVendor::Nvidia => "NVIDIA",
            GpuVendor::Amd => "AMD",
            GpuVendor::Intel => "Intel",
            GpuVendor::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemContext {
    pub os_build: u32,
    pub display_version: String,
    pub is_win11: bool,
    pub total_ram_gb: u64,
    pub cpu_logical_cores: usize,
    pub is_laptop: bool,
    pub has_nvme: bool,
    pub gpu_vendor: GpuVendor,
    pub gpu_subkey: Option<String>,
    pub is_admin: bool,
    pub cpu_name: String,
}

pub fn detect_system_context() -> SystemContext {
    let mem = get_memory_status();
    let total_ram_gb = (mem.total_phys_bytes as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64;

    let nt_ver_path = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let os_build = match registry::read_value(RegHive::Hklm, nt_ver_path, "CurrentBuildNumber") {
        Ok(Some(RegValue::Sz(s))) => s.trim().parse::<u32>().unwrap_or(19045),
        _ => 19045,
    };
    let display_version = match registry::read_value(RegHive::Hklm, nt_ver_path, "DisplayVersion") {
        Ok(Some(RegValue::Sz(s))) => s,
        _ => "Unknown".to_string(),
    };
    let is_win11 = os_build >= 22000;

    let cpu_name = match registry::read_value(
        RegHive::Hklm,
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    ) {
        Ok(Some(RegValue::Sz(s))) => s.trim().to_string(),
        _ => "Unknown CPU".to_string(),
    };

    let cpu_logical_cores = detect_logical_cores();
    let is_laptop = detect_battery_present();
    let (gpu_vendor, gpu_subkey) = detect_primary_gpu();
    let has_nvme = detect_nvme_present();
    let is_admin = gg_opt_win32::is_elevated();

    SystemContext {
        os_build,
        display_version,
        is_win11,
        total_ram_gb,
        cpu_logical_cores,
        is_laptop,
        has_nvme,
        gpu_vendor,
        gpu_subkey,
        is_admin,
        cpu_name,
    }
}

fn detect_logical_cores() -> usize {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
        let mut si: SYSTEM_INFO = std::mem::zeroed();
        GetSystemInfo(&mut si);
        (si.dwNumberOfProcessors as usize).max(1)
    }
    #[cfg(not(windows))]
    {
        4
    }
}

fn detect_battery_present() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut sps: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut sps) != 0 {
            // BatteryFlag 128 = No system battery; 255 = Unknown
            return sps.BatteryFlag != 128 && sps.BatteryFlag != 255;
        }
    }
    false
}

fn detect_primary_gpu() -> (GpuVendor, Option<String>) {
    let class_path = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let Ok(subkeys) = registry::enum_subkeys(RegHive::Hklm, class_path) else {
        return (GpuVendor::Unknown, None);
    };

    let mut fallback: Option<(u8, GpuVendor, String)> = None;
    for sub in subkeys {
        if !sub.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let full = format!(r"{class_path}\{sub}");
        let desc = match registry::read_value(RegHive::Hklm, &full, "DriverDesc") {
            Ok(Some(RegValue::Sz(s))) => s.to_lowercase(),
            _ => continue,
        };
        let is_amd_igpu = desc == "amd radeon graphics"
            || desc == "amd radeon(tm) graphics"
            || desc.contains("radeon(tm) vega")
            || desc.contains("radeon(tm) graphics");
        if desc.contains("nvidia") {
            return (GpuVendor::Nvidia, Some(full));
        } else if (desc.contains("amd") || desc.contains("radeon")) && !is_amd_igpu {
            return (GpuVendor::Amd, Some(full));
        } else if is_amd_igpu {
            if fallback.as_ref().map(|(r, _, _)| *r < 2).unwrap_or(true) {
                fallback = Some((2, GpuVendor::Amd, full));
            }
        } else if desc.contains("intel") && fallback.is_none() {
            fallback = Some((1, GpuVendor::Intel, full));
        }
    }
    match fallback {
        Some((_, v, p)) => (v, Some(p)),
        None => (GpuVendor::Unknown, None),
    }
}

fn detect_nvme_present() -> bool {
    let scsi_path = r"HARDWARE\DEVICEMAP\Scsi";
    let Ok(ports) = registry::enum_subkeys(RegHive::Hklm, scsi_path) else {
        return false;
    };
    for port in ports {
        let port_path = format!(r"{scsi_path}\{port}");
        if let Ok(Some(RegValue::Sz(driver))) =
            registry::read_value(RegHive::Hklm, &port_path, "Driver")
        {
            if driver.to_lowercase().contains("nvme") {
                return true;
            }
        }
    }
    false
}
