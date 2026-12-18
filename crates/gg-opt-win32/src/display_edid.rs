use crate::registry::{self, RegHive, RegValue};
use crate::{Result, Win32Error};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub monitor_id: String,
    pub instance_id: String,
    pub reg_device_params_path: String,
    pub has_edid: bool,
    pub has_override: bool,
    pub base_edid: Vec<u8>,
    pub native_width: u32,
    pub native_height: u32,
    pub native_hz: f64,
    pub vrr_min_hz: Option<u8>,
    pub vrr_max_hz: Option<u8>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CvtTiming {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: f64,
    pub h_blank: u32,
    pub h_front_porch: u32,
    pub h_sync: u32,
    pub v_blank: u32,
    pub v_front_porch: u32,
    pub v_sync: u32,
    pub h_total: u32,
    pub v_total: u32,
    pub pixel_clock_mhz: f64,
}

/// Pure VESA CVT-RB2 reduced-blanking calculator (HBlank = 80px, 1 kHz clock step).
pub fn calculate_cvt_rb2(width: u32, height: u32, refresh_hz: f64) -> CvtTiming {
    let h_blank = 80u32;
    let h_front_porch = 8u32;
    let h_sync = 32u32;
    let h_total = width + h_blank;

    let v_front_porch = 3u32;
    let v_sync = 8u32; // standard RB2 default
    // Minimum vertical blanking time in CVT-RB2 is 460 us
    let est_h_period_us = ((1_000_000.0 / refresh_hz) - 460.0) / height as f64;
    let min_vbi_lines = ((460.0 / est_h_period_us).ceil() as u32).max(v_front_porch + v_sync + 6);
    let v_blank = min_vbi_lines;
    let v_total = height + v_blank;

    let raw_pclk_hz = h_total as f64 * v_total as f64 * refresh_hz;
    let pixel_clock_mhz = (raw_pclk_hz / 1000.0).floor() / 1000.0;

    CvtTiming {
        width,
        height,
        refresh_hz,
        h_blank,
        h_front_porch,
        h_sync,
        v_blank,
        v_front_porch,
        v_sync,
        h_total,
        v_total,
        pixel_clock_mhz,
    }
}

/// Quick Frame Transport (QFT) Large Vertical Total calculator:
/// keeps the native max refresh pixel clock while expanding vertical blanking for lower target_hz.
pub fn calculate_qft_lvt(width: u32, height: u32, native_max_hz: f64, target_hz: f64) -> CvtTiming {
    let native = calculate_cvt_rb2(width, height, native_max_hz);
    let native_pclk_hz = native.pixel_clock_mhz * 1_000_000.0;
    let v_total_qft = ((native_pclk_hz / (native.h_total as f64 * target_hz)).floor() as u32)
        .max(native.v_total);
    let v_blank = v_total_qft.saturating_sub(height);
    let v_sync = native.v_sync;
    let v_back_porch = 6u32;
    let v_front_porch = v_blank.saturating_sub(v_sync + v_back_porch).max(3);
    let actual_pclk_mhz =
        ((native.h_total as f64 * v_total_qft as f64 * target_hz) / 1000.0).floor() / 1000.0;

    CvtTiming {
        width,
        height,
        refresh_hz: target_hz,
        h_blank: native.h_blank,
        h_front_porch: native.h_front_porch,
        h_sync: native.h_sync,
        v_blank,
        v_front_porch,
        v_sync,
        h_total: native.h_total,
        v_total: v_total_qft,
        pixel_clock_mhz: actual_pclk_mhz,
    }
}

/// Recomputes byte 127 checksum so sum of all 128 bytes mod 256 == 0.
pub fn fix_edid_checksum(block: &mut [u8; 128]) {
    let sum: u32 = block[..127].iter().map(|&b| b as u32).sum();
    block[127] = ((256 - (sum % 256)) % 256) as u8;
}

pub fn verify_edid_checksum(block: &[u8]) -> bool {
    if block.len() != 128 {
        return false;
    }
    let sum: u32 = block.iter().map(|&b| b as u32).sum();
    sum.is_multiple_of(256)
}

/// Encodes a CvtTiming into an 18-byte EDID Detailed Timing Descriptor (DTD)
/// and injects it into Descriptor Slot 0 (offset 54) of the 128-byte base EDID block.
pub fn build_edid_override_block(base_edid: &[u8], timing: &CvtTiming) -> Result<[u8; 128]> {
    if base_edid.len() < 128 {
        return Err(Win32Error::InvalidInput(
            "Base EDID must be at least 128 bytes".into(),
        ));
    }
    let raw_pclk = (timing.pixel_clock_mhz * 100.0).round();
    if !raw_pclk.is_finite() || raw_pclk < 1.0 || raw_pclk > 65535.0 {
        return Err(Win32Error::InvalidInput(format!(
            "Pixel clock {:.2} MHz fora do limite EDID 1.4 DTD (0.01..=655.35 MHz)",
            timing.pixel_clock_mhz
        )));
    }
    if timing.width == 0
        || timing.width > 4095
        || timing.height == 0
        || timing.height > 4095
        || timing.h_blank == 0
        || timing.h_blank > 4095
        || timing.v_blank == 0
        || timing.v_blank > 4095
        || timing.h_front_porch > 1023
        || timing.h_sync > 1023
        || timing.v_front_porch > 63
        || timing.v_sync > 63
    {
        return Err(Win32Error::InvalidInput(
            "Parâmetros de timing fora dos limites de 12/10/6 bits do descritor EDID DTD".into(),
        ));
    }
    let mut block = [0u8; 128];
    block.copy_from_slice(&base_edid[..128]);

    let pclk_10khz = raw_pclk as u16;
    let mut dtd = [0u8; 18];
    dtd[0..2].copy_from_slice(&pclk_10khz.to_le_bytes());

    let ha = timing.width;
    let hb = timing.h_blank;
    dtd[2] = (ha & 0xFF) as u8;
    dtd[3] = (hb & 0xFF) as u8;
    dtd[4] = ((((ha >> 8) & 0x0F) << 4) | ((hb >> 8) & 0x0F)) as u8;

    let va = timing.height;
    let vb = timing.v_blank;
    dtd[5] = (va & 0xFF) as u8;
    dtd[6] = (vb & 0xFF) as u8;
    dtd[7] = ((((va >> 8) & 0x0F) << 4) | ((vb >> 8) & 0x0F)) as u8;

    let hfp = timing.h_front_porch;
    let hsw = timing.h_sync;
    let vfp = timing.v_front_porch;
    let vsw = timing.v_sync;
    dtd[8] = (hfp & 0xFF) as u8;
    dtd[9] = (hsw & 0xFF) as u8;
    dtd[10] = (((vfp & 0x0F) << 4) | (vsw & 0x0F)) as u8;
    dtd[11] = ((((hfp >> 8) & 0x03) << 6)
        | (((hsw >> 8) & 0x03) << 4)
        | (((vfp >> 4) & 0x03) << 2)
        | ((vsw >> 4) & 0x03)) as u8;

    // Preserve physical size (mm) from existing DTD0 if available
    dtd[12] = block[54 + 12];
    dtd[13] = block[54 + 13];
    dtd[14] = block[54 + 14];
    // Digital separate sync (+HSync, -VSync typical for CVT-RB)
    dtd[17] = 0x1A;

    block[54..72].copy_from_slice(&dtd);
    fix_edid_checksum(&mut block);
    Ok(block)
}

/// Parses DTD0 (bytes 54..72) for native resolution/refresh (falling back to 1920x1080 @ 60.0 Hz
/// if invalid or zero) and scans the 4 descriptor slots (54..126 step 18) for a 0xFD Display Range
/// Limits descriptor to extract VRR min/max vertical refresh rates.
pub fn parse_edid_native_and_vrr(edid: &[u8]) -> (u32, u32, f64, Option<u8>, Option<u8>) {
    if edid.len() < 128 {
        return (1920, 1080, 60.0, None, None);
    }

    let dtd = &edid[54..72];
    let pclk_10khz = u16::from_le_bytes([dtd[0], dtd[1]]) as u64;
    let h_active = (dtd[2] as u32) | (((dtd[4] as u32 >> 4) & 0x0F) << 8);
    let h_blank = (dtd[3] as u32) | ((dtd[4] as u32 & 0x0F) << 8);
    let v_active = (dtd[5] as u32) | (((dtd[7] as u32 >> 4) & 0x0F) << 8);
    let v_blank = (dtd[6] as u32) | ((dtd[7] as u32 & 0x0F) << 8);
    let h_total = h_active + h_blank;
    let v_total = v_active + v_blank;

    let (native_width, native_height, native_hz) =
        if pclk_10khz > 0 && h_active > 0 && v_active > 0 && h_total > 0 && v_total > 0 {
            let hz = (pclk_10khz as f64 * 10_000.0) / (h_total as f64 * v_total as f64);
            if hz.is_finite() && hz > 0.0 {
                (h_active, v_active, (hz * 100.0).round() / 100.0)
            } else {
                (1920, 1080, 60.0)
            }
        } else {
            (1920, 1080, 60.0)
        };

    let mut vrr_min_hz = None;
    let mut vrr_max_hz = None;
    for slot in (54..126).step_by(18) {
        let desc = &edid[slot..slot + 18];
        if desc[0..4] == [0x00, 0x00, 0x00, 0xFD] {
            vrr_min_hz = Some(desc[5]);
            vrr_max_hz = Some(desc[6]);
            break;
        }
    }

    (native_width, native_height, native_hz, vrr_min_hz, vrr_max_hz)
}

/// Patches the VRR vertical frequency range (min/max Hz) inside the 0xFD Display Range Limits
/// descriptor of a 128-byte base EDID block and recomputes the EDID checksum.
pub fn patch_edid_vrr_range(base_edid: &[u8], min_hz: u8, max_hz: u8) -> Result<[u8; 128]> {
    if base_edid.len() < 128 {
        return Err(Win32Error::InvalidInput(
            "Base EDID must be at least 128 bytes".into(),
        ));
    }
    if min_hz >= max_hz {
        return Err(Win32Error::InvalidInput(
            "min_hz must be less than max_hz".into(),
        ));
    }

    let mut block = [0u8; 128];
    block.copy_from_slice(&base_edid[..128]);

    let mut patched = false;
    for slot in [54usize, 72, 90, 108] {
        if block[slot..slot + 4] == [0x00, 0x00, 0x00, 0xFD] {
            // Clear vertical rate +255 Hz offset bits (bits 1:0 of byte 4)
            block[slot + 4] &= !0x03;
            block[slot + 5] = min_hz;
            block[slot + 6] = max_hz;
            patched = true;
            break;
        }
    }

    if !patched {
        return Err(Win32Error::InvalidInput(
            "Monitor EDID has no 0xFD Display Range Limits descriptor".into(),
        ));
    }

    fix_edid_checksum(&mut block);
    Ok(block)
}

pub fn read_active_monitors_edid() -> Vec<MonitorInfo> {
    let mut monitors = Vec::new();
    let base = r"SYSTEM\CurrentControlSet\Enum\DISPLAY";
    let Ok(ids) = registry::enum_subkeys(RegHive::Hklm, base) else {
        return monitors;
    };
    for mon_id in ids {
        let mon_path = format!(r"{base}\{mon_id}");
        let Ok(instances) = registry::enum_subkeys(RegHive::Hklm, &mon_path) else {
            continue;
        };
        for inst_id in instances {
            let dev_params = format!(r"{mon_path}\{inst_id}\Device Parameters");
            if let Ok(Some(RegValue::Binary(edid))) =
                registry::read_value(RegHive::Hklm, &dev_params, "EDID")
            {
                let ovr_path = format!(r"{dev_params}\EDID_OVERRIDE");
                let override_edid = match registry::read_value(RegHive::Hklm, &ovr_path, "0") {
                    Ok(Some(RegValue::Binary(bytes))) if bytes.len() >= 128 => Some(bytes),
                    _ => None,
                };
                let has_override =
                    override_edid.is_some() || registry::key_exists(RegHive::Hklm, &ovr_path);
                let active_edid = override_edid.as_deref().unwrap_or(&edid);
                let (native_width, native_height, native_hz, vrr_min_hz, vrr_max_hz) =
                    parse_edid_native_and_vrr(active_edid);
                monitors.push(MonitorInfo {
                    monitor_id: mon_id.clone(),
                    instance_id: inst_id,
                    reg_device_params_path: dev_params,
                    has_edid: !edid.is_empty(),
                    has_override,
                    base_edid: edid,
                    native_width,
                    native_height,
                    native_hz,
                    vrr_min_hz,
                    vrr_max_hz,
                });
            }
        }
    }
    monitors
}

pub fn write_edid_override(device_params_path: &str, block0: &[u8; 128]) -> Result<()> {
    let ovr_path = format!(r"{device_params_path}\EDID_OVERRIDE");
    registry::write_value(RegHive::Hklm, &ovr_path, "0", &RegValue::Binary(block0.to_vec()))
}

pub fn clear_edid_override(device_params_path: &str) -> Result<()> {
    let ovr_path = format!(r"{device_params_path}\EDID_OVERRIDE");
    registry::delete_key_tree(RegHive::Hklm, &ovr_path)
}

/// Native replacement for CRU's restart64.exe using SetupAPI DIF_PROPERTYCHANGE.
pub fn hot_restart_gpu_driver() -> Result<usize> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::core::GUID;
        use windows_sys::Win32::Foundation::{GetLastError, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
            SetupDiCallClassInstaller, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
            SetupDiGetClassDevsW, SetupDiSetClassInstallParamsW, DICS_DISABLE, DICS_ENABLE,
            DICS_FLAG_GLOBAL, DIF_PROPERTYCHANGE, DIGCF_PRESENT, SP_CLASSINSTALL_HEADER,
            SP_DEVINFO_DATA, SP_PROPCHANGE_PARAMS,
        };

        // GUID_DEVCLASS_DISPLAY = {4d36e968-e325-11ce-bfc1-08002be10318}
        let display_guid = GUID {
            data1: 0x4d36_e968,
            data2: 0xe325,
            data3: 0x11ce,
            data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
        };

        let dev_info = SetupDiGetClassDevsW(
            &display_guid,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT,
        );
        if dev_info == INVALID_HANDLE_VALUE as isize {
            return Err(Win32Error::Api {
                api: "SetupDiGetClassDevsW".into(),
                code: GetLastError(),
            });
        }

        let mut restarted = 0usize;
        let mut idx = 0u32;
        loop {
            let mut dev_data: SP_DEVINFO_DATA = std::mem::zeroed();
            dev_data.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(dev_info, idx, &mut dev_data) == 0 {
                break;
            }
            let mut adapter_ok = true;
            for state in [DICS_DISABLE, DICS_ENABLE] {
                let mut params = SP_PROPCHANGE_PARAMS {
                    ClassInstallHeader: SP_CLASSINSTALL_HEADER {
                        cbSize: std::mem::size_of::<SP_CLASSINSTALL_HEADER>() as u32,
                        InstallFunction: DIF_PROPERTYCHANGE,
                    },
                    StateChange: state,
                    Scope: DICS_FLAG_GLOBAL,
                    HwProfile: 0,
                };
                if SetupDiSetClassInstallParamsW(
                    dev_info,
                    &mut dev_data,
                    &mut params.ClassInstallHeader,
                    std::mem::size_of::<SP_PROPCHANGE_PARAMS>() as u32,
                ) == 0
                {
                    adapter_ok = false;
                } else if SetupDiCallClassInstaller(
                    DIF_PROPERTYCHANGE,
                    dev_info,
                    &mut dev_data,
                ) == 0
                {
                    adapter_ok = false;
                }
                if state == DICS_DISABLE {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
            }
            if adapter_ok {
                restarted += 1;
            }
            idx += 1;
        }
        SetupDiDestroyDeviceInfoList(dev_info);
        if restarted == 0 {
            return Err(Win32Error::Api {
                api: "SetupDiCallClassInstaller(DIF_PROPERTYCHANGE)".into(),
                code: GetLastError(),
            });
        }
        Ok(restarted)
    }
    #[cfg(not(windows))]
    {
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cvt_rb2_and_qft_math_and_edid_checksum() {
        let timing = calculate_cvt_rb2(1920, 1080, 165.0);
        assert_eq!(timing.h_total, 2000);
        assert!(timing.v_total > 1080);
        assert!(timing.pixel_clock_mhz > 300.0);

        let qft = calculate_qft_lvt(1920, 1080, 240.0, 120.0);
        assert!(qft.v_total > timing.v_total);

        let mut base = [0u8; 128];
        base[0..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
        let ovr = build_edid_override_block(&base, &timing).expect("valid override block");
        assert!(verify_edid_checksum(&ovr));
    }

    #[test]
    fn parse_edid_native_and_vrr_extracts_dtd0_and_range_limits() {
        let timing = calculate_cvt_rb2(2560, 1440, 144.0);
        let mut base = [0u8; 128];
        base[0..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
        // Add 0xFD Display Range Limits descriptor in slot 2 (offset 90)
        base[90..94].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD]);
        base[90 + 5] = 48;
        base[90 + 6] = 144;

        let edid = build_edid_override_block(&base, &timing).expect("valid edid");
        let (w, h, hz, vrr_min, vrr_max) = parse_edid_native_and_vrr(&edid);
        assert_eq!(w, 2560);
        assert_eq!(h, 1440);
        assert!((hz - 144.0).abs() < 0.2, "unexpected hz: {hz}");
        assert_eq!(vrr_min, Some(48));
        assert_eq!(vrr_max, Some(144));

        // Empty/short/zeroed EDID falls back to 1920x1080 @ 60.0 Hz
        assert_eq!(
            parse_edid_native_and_vrr(&[]),
            (1920, 1080, 60.0, None, None)
        );
        assert_eq!(
            parse_edid_native_and_vrr(&[0u8; 128]),
            (1920, 1080, 60.0, None, None)
        );
    }

    #[test]
    fn patch_edid_vrr_range_updates_bounds_and_validates_inputs() {
        let mut base = [0u8; 128];
        base[0..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);

        // No 0xFD descriptor -> error
        assert!(patch_edid_vrr_range(&base, 40, 165).is_err());

        // Add 0xFD descriptor in slot 1 (offset 72)
        base[72..76].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD]);
        base[72 + 5] = 48;
        base[72 + 6] = 144;

        // Invalid range min >= max -> error
        assert!(patch_edid_vrr_range(&base, 144, 144).is_err());
        assert!(patch_edid_vrr_range(&base, 160, 144).is_err());
        // Short buffer -> error
        assert!(patch_edid_vrr_range(&base[..64], 40, 165).is_err());

        let patched = patch_edid_vrr_range(&base, 36, 165).expect("valid patch");
        assert!(verify_edid_checksum(&patched));
        let (_, _, _, vrr_min, vrr_max) = parse_edid_native_and_vrr(&patched);
        assert_eq!(vrr_min, Some(36));
        assert_eq!(vrr_max, Some(165));
    }
}
