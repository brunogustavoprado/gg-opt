use crate::{from_wide_slice, to_wide_null, Result, Win32Error};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuBackend {
    NvmlNvapi,
    NvmlOnly,
    NvapiOnly,
    AmdAdl2,
    None,
}

impl GpuBackend {
    pub fn label(self) -> &'static str {
        match self {
            GpuBackend::NvmlNvapi => "NVIDIA NVML + NVAPI",
            GpuBackend::NvmlOnly => "NVIDIA NVML",
            GpuBackend::NvapiOnly => "NVIDIA NVAPI",
            GpuBackend::AmdAdl2 => "AMD Adrenalin ADL2",
            GpuBackend::None => "Somente Leitura",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuCapabilities {
    pub index: u32,
    pub name: String,
    pub backend: GpuBackend,
    pub min_power_w: u32,
    pub default_power_w: u32,
    pub max_power_w: u32,
    pub min_power_pct: u32,
    pub max_power_pct: u32,
    pub core_offset_min_mhz: i32,
    pub core_offset_max_mhz: i32,
    pub mem_offset_min_mhz: i32,
    pub mem_offset_max_mhz: i32,
    pub supports_voltage_mv: bool,
    pub voltage_min_mv: i32,
    pub voltage_max_mv: i32,
    pub supports_fan_control: bool,
    pub fan_count: u32,
    pub supports_temp_limit: bool,
    pub min_temp_c: u32,
    pub max_temp_c: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuTelemetry {
    pub gpu_index: u32,
    pub name: String,
    pub backend: GpuBackend,
    pub temp_c: u32,
    pub hotspot_c: Option<u32>,
    pub gpu_load_pct: u32,
    pub mem_load_pct: u32,
    pub core_clock_mhz: u32,
    pub mem_clock_mhz: u32,
    pub power_w: f32,
    pub power_limit_w: f32,
    pub fan_pct: u32,
    pub fan_rpm: u32,
    pub vram_used_mb: u64,
    pub vram_total_mb: u64,
    pub voltage_mv: Option<u32>,
    pub core_offset_mhz: i32,
    pub mem_offset_mhz: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FanControlMode {
    AutoDriver,
    CustomCurve,
    FixedManual,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FanCurvePoint {
    pub temp_c: f32,
    pub fan_pct: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FanCurveConfig {
    pub mode: FanControlMode,
    pub fixed_pct: u32,
    pub hysteresis_c: f32,
    pub zero_rpm_below_c: Option<f32>,
    pub points: Vec<FanCurvePoint>,
}

impl Default for FanCurveConfig {
    fn default() -> Self {
        Self::preset_balanced()
    }
}

impl FanCurveConfig {
    pub fn preset_silent() -> Self {
        Self {
            mode: FanControlMode::CustomCurve,
            fixed_pct: 40,
            hysteresis_c: 4.0,
            zero_rpm_below_c: Some(48.0),
            points: vec![
                FanCurvePoint { temp_c: 35.0, fan_pct: 0.0 },
                FanCurvePoint { temp_c: 50.0, fan_pct: 32.0 },
                FanCurvePoint { temp_c: 65.0, fan_pct: 48.0 },
                FanCurvePoint { temp_c: 78.0, fan_pct: 68.0 },
                FanCurvePoint { temp_c: 88.0, fan_pct: 90.0 },
            ],
        }
    }

    pub fn preset_balanced() -> Self {
        Self {
            mode: FanControlMode::AutoDriver,
            fixed_pct: 55,
            hysteresis_c: 3.0,
            zero_rpm_below_c: Some(45.0),
            points: vec![
                FanCurvePoint { temp_c: 35.0, fan_pct: 30.0 },
                FanCurvePoint { temp_c: 50.0, fan_pct: 42.0 },
                FanCurvePoint { temp_c: 65.0, fan_pct: 62.0 },
                FanCurvePoint { temp_c: 75.0, fan_pct: 80.0 },
                FanCurvePoint { temp_c: 85.0, fan_pct: 100.0 },
            ],
        }
    }

    pub fn preset_aggressive() -> Self {
        Self {
            mode: FanControlMode::CustomCurve,
            fixed_pct: 75,
            hysteresis_c: 2.0,
            zero_rpm_below_c: None,
            points: vec![
                FanCurvePoint { temp_c: 30.0, fan_pct: 45.0 },
                FanCurvePoint { temp_c: 45.0, fan_pct: 58.0 },
                FanCurvePoint { temp_c: 60.0, fan_pct: 76.0 },
                FanCurvePoint { temp_c: 72.0, fan_pct: 92.0 },
                FanCurvePoint { temp_c: 80.0, fan_pct: 100.0 },
            ],
        }
    }

    pub fn preset_max() -> Self {
        Self {
            mode: FanControlMode::FixedManual,
            fixed_pct: 100,
            hysteresis_c: 2.0,
            zero_rpm_below_c: None,
            points: vec![
                FanCurvePoint { temp_c: 30.0, fan_pct: 100.0 },
                FanCurvePoint { temp_c: 45.0, fan_pct: 100.0 },
                FanCurvePoint { temp_c: 60.0, fan_pct: 100.0 },
                FanCurvePoint { temp_c: 75.0, fan_pct: 100.0 },
                FanCurvePoint { temp_c: 85.0, fan_pct: 100.0 },
            ],
        }
    }

    pub fn evaluate_raw(&self, temp_c: f32) -> u32 {
        match self.mode {
            FanControlMode::FixedManual => self.fixed_pct.clamp(0, 100),
            FanControlMode::AutoDriver => 0,
            FanControlMode::CustomCurve => {
                if let Some(zero_below) = self.zero_rpm_below_c {
                    if temp_c < zero_below {
                        return 0;
                    }
                }
                if self.points.is_empty() {
                    return 50;
                }
                let mut pts = self.points.clone();
                pts.sort_by(|a, b| a.temp_c.total_cmp(&b.temp_c));
                if temp_c <= pts[0].temp_c {
                    return pts[0].fan_pct.round().clamp(0.0, 100.0) as u32;
                }
                let last = pts[pts.len() - 1];
                if temp_c >= last.temp_c {
                    return last.fan_pct.round().clamp(0.0, 100.0) as u32;
                }
                for w in pts.windows(2) {
                    let a = w[0];
                    let b = w[1];
                    if temp_c >= a.temp_c && temp_c <= b.temp_c {
                        let span = (b.temp_c - a.temp_c).max(0.01);
                        let t = (temp_c - a.temp_c) / span;
                        let pct = a.fan_pct + (b.fan_pct - a.fan_pct) * t;
                        return pct.round().clamp(0.0, 100.0) as u32;
                    }
                }
                last.fan_pct.round().clamp(0.0, 100.0) as u32
            }
        }
    }

    pub fn evaluate(&self, temp_c: f32, last_temp_c: &mut f32, last_pct: &mut u32) -> u32 {
        let raw = self.evaluate_raw(temp_c);
        match self.mode {
            FanControlMode::FixedManual => {
                *last_temp_c = temp_c;
                *last_pct = raw;
                raw
            }
            FanControlMode::AutoDriver => raw,
            FanControlMode::CustomCurve => {
                if *last_pct == u32::MAX {
                    *last_temp_c = temp_c;
                    *last_pct = raw;
                    return raw;
                }
                // Hysteresis prevents rapid fan hunting when cooling down near a threshold
                if raw < *last_pct && (*last_temp_c - temp_c) < self.hysteresis_c {
                    return *last_pct;
                }
                *last_temp_c = temp_c;
                *last_pct = raw;
                raw
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuOcProfile {
    pub name: String,
    pub core_offset_mhz: i32,
    pub mem_offset_mhz: i32,
    pub power_limit_pct: u32,
    pub temp_limit_c: Option<u32>,
    pub voltage_offset_mv: i32,
    pub fan_curve: FanCurveConfig,
}

impl Default for GpuOcProfile {
    fn default() -> Self {
        Self::stock()
    }
}

impl GpuOcProfile {
    pub fn stock() -> Self {
        Self {
            name: "Stock (Fábrica)".into(),
            core_offset_mhz: 0,
            mem_offset_mhz: 0,
            power_limit_pct: 100,
            temp_limit_c: None,
            voltage_offset_mv: 0,
            fan_curve: FanCurveConfig::preset_balanced(),
        }
    }

    pub fn undervolt_cool() -> Self {
        Self {
            name: "Undervolt Frio".into(),
            core_offset_mhz: 75,
            mem_offset_mhz: 200,
            power_limit_pct: 88,
            temp_limit_c: Some(75),
            voltage_offset_mv: -45,
            fan_curve: FanCurveConfig::preset_silent(),
        }
    }

    pub fn gamer_safe() -> Self {
        Self {
            name: "Gamer Seguro".into(),
            core_offset_mhz: 110,
            mem_offset_mhz: 500,
            power_limit_pct: 105,
            temp_limit_c: Some(82),
            voltage_offset_mv: 0,
            fan_curve: FanCurveConfig::preset_aggressive(),
        }
    }

    pub fn competitive_max() -> Self {
        let mut fc = FanCurveConfig::preset_aggressive();
        fc.mode = FanControlMode::CustomCurve;
        Self {
            name: "Competitivo Max".into(),
            core_offset_mhz: 165,
            mem_offset_mhz: 900,
            power_limit_pct: 115,
            temp_limit_c: Some(86),
            voltage_offset_mv: 15,
            fan_curve: fc,
        }
    }

    pub fn clamp_to(&mut self, caps: &GpuCapabilities) {
        self.core_offset_mhz = self
            .core_offset_mhz
            .clamp(caps.core_offset_min_mhz, caps.core_offset_max_mhz);
        self.mem_offset_mhz = self
            .mem_offset_mhz
            .clamp(caps.mem_offset_min_mhz, caps.mem_offset_max_mhz);
        self.power_limit_pct = self
            .power_limit_pct
            .clamp(caps.min_power_pct, caps.max_power_pct);
        if let Some(tl) = self.temp_limit_c {
            self.temp_limit_c = Some(tl.clamp(caps.min_temp_c, caps.max_temp_c));
        }
        self.voltage_offset_mv = self
            .voltage_offset_mv
            .clamp(caps.voltage_min_mv, caps.voltage_max_mv);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuProfilesStore {
    pub slots: [GpuOcProfile; 5],
    pub active_slot: usize,
    pub auto_game_oc_enabled: bool,
    pub auto_game_oc_slot: usize,
    pub last_crash_guard_triggered: bool,
}

impl Default for GpuProfilesStore {
    fn default() -> Self {
        let mut p1 = GpuOcProfile::gamer_safe();
        p1.name = "Slot 1 · Gamer".into();
        let mut p2 = GpuOcProfile::undervolt_cool();
        p2.name = "Slot 2 · Frio".into();
        let mut p3 = GpuOcProfile::competitive_max();
        p3.name = "Slot 3 · Competitivo".into();
        let mut p4 = GpuOcProfile::stock();
        p4.name = "Slot 4 · Stock".into();
        let mut p5 = GpuOcProfile::stock();
        p5.name = "Slot 5 · Custom".into();
        Self {
            slots: [p1, p2, p3, p4, p5],
            active_slot: 0,
            auto_game_oc_enabled: false,
            auto_game_oc_slot: 0,
            last_crash_guard_triggered: false,
        }
    }
}

impl GpuProfilesStore {
    fn base_dir() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("GG-OPT")
    }

    pub fn store_path() -> PathBuf {
        Self::base_dir().join("gpu_profiles.json")
    }

    pub fn pending_lock_path() -> PathBuf {
        Self::base_dir().join("gpu_oc_pending.lock")
    }

    pub fn load() -> Self {
        let path = Self::store_path();
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::store_path();
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    pub fn mark_oc_pending(gpu_idx: u32) {
        let path = Self::pending_lock_path();
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(path, format!("gpu={gpu_idx}"));
    }

    pub fn clear_oc_pending() {
        let _ = std::fs::remove_file(Self::pending_lock_path());
    }

    pub fn check_and_clear_crash_guard() -> bool {
        let path = Self::pending_lock_path();
        if path.exists() {
            let _ = std::fs::remove_file(&path);
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// ABI-verified FFI structs (NVAPI + AMD ADL2)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvSensor {
    pub controller: i32,
    pub default_min_temp: i32,
    pub default_max_temp: i32,
    pub current_temp: i32,
    pub target: i32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvGpuThermalSettings {
    pub version: u32,
    pub count: u32,
    pub sensors: [NvSensor; 3],
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvUtilizationDomain {
    pub b_is_present: u32,
    pub percentage: u32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvGpuDynamicPstatesInfoEx {
    pub version: u32,
    pub flags: u32,
    pub utilization: [NvUtilizationDomain; 8],
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvClockDomain {
    pub b_is_present: u32,
    pub frequency_khz: u32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvGpuClockFrequencies {
    pub version: u32,
    pub clock_type: u32,
    pub domain: [NvClockDomain; 32],
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct NvParamDelta {
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct NvPstate20ClockEntryV1 {
    pub domain_id: u32,
    pub type_id: u32,
    pub b_is_editable: u32,
    pub freq_delta_khz: NvParamDelta,
    pub data: [u32; 5],
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct NvPstate20BaseVoltageEntryV1 {
    pub domain_id: u32,
    pub b_is_editable: u32,
    pub volt_uv: u32,
    pub volt_delta_uv: NvParamDelta,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvPstate20Entry {
    pub pstate_id: u32,
    pub b_is_editable: u32,
    pub clocks: [NvPstate20ClockEntryV1; 8],
    pub base_voltages: [NvPstate20BaseVoltageEntryV1; 4],
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvPstate20OverVoltage {
    pub num_voltages: u32,
    pub voltages: [NvPstate20BaseVoltageEntryV1; 4],
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct NvGpuPerfPstates20InfoV2 {
    pub version: u32,
    pub b_is_editable: u32,
    pub num_pstates: u32,
    pub num_clocks: u32,
    pub num_base_voltages: u32,
    pub pstates: [NvPstate20Entry; 16],
    pub ov: NvPstate20OverVoltage,
}

const ADL_MAX_PATH: usize = 256;
const ADL_PMLOG_MAX_SENSORS: usize = 256;
const OD8_BUF_COUNT: usize = 64;

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct AdlSingleSensorData {
    pub supported: i32,
    pub value: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct AdlPmLogDataOutput {
    pub size: i32,
    pub sensors: [AdlSingleSensorData; ADL_PMLOG_MAX_SENSORS],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct AdlAdapterInfo {
    pub size: i32,
    pub adapter_index: i32,
    pub udid: [u8; ADL_MAX_PATH],
    pub bus_number: i32,
    pub device_number: i32,
    pub function_number: i32,
    pub vendor_id: i32,
    pub adapter_name: [u8; ADL_MAX_PATH],
    pub display_name: [u8; ADL_MAX_PATH],
    pub present: i32,
    pub exist: i32,
    pub driver_path: [u8; ADL_MAX_PATH],
    pub driver_path_ext: [u8; ADL_MAX_PATH],
    pub pnp_string: [u8; ADL_MAX_PATH],
    pub os_display_index: i32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct AdlOdnPerformanceStatus {
    pub core_clock: i32,
    pub memory_clock: i32,
    pub dcef_clock: i32,
    pub gfx_clock: i32,
    pub uvd_clock: i32,
    pub vce_clock: i32,
    pub gpu_activity_percent: i32,
    pub cur_core_perf_level: i32,
    pub cur_mem_perf_level: i32,
    pub cur_dcef_perf_level: i32,
    pub cur_gfx_perf_level: i32,
    pub cur_uvd_perf_level: i32,
    pub cur_vce_perf_level: i32,
    pub cur_bus_speed: i32,
    pub cur_bus_lanes: i32,
    pub max_bus_lanes: i32,
    pub vddc: i32,
    pub vddci: i32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct AdlOdnPowerLimitSetting {
    pub mode: i32,
    pub tdp_limit: i32,
    pub max_operating_temp: i32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct AdlOdnFanControl {
    pub mode: i32,
    pub fan_control_mode: i32,
    pub current_fan_speed_mode: i32,
    pub current_fan_speed: i32,
    pub target_fan_speed: i32,
    pub target_temperature: i32,
    pub min_performance_clock: i32,
    pub min_fan_limit: i32,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct AdlOd8SingleSetSetting {
    pub value: i32,
    pub requested: i32,
    pub reset: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct AdlOd8CurrentSetting {
    pub count: i32,
    pub table: [i32; OD8_BUF_COUNT],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct AdlOd8SetSetting {
    pub count: i32,
    pub table: [AdlOd8SingleSetSetting; OD8_BUF_COUNT],
}

// ---------------------------------------------------------------------------
// Unified Engine
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct GpuTunerEngine {
    inner: Arc<EngineInner>,
}

struct EngineInner {
    #[cfg(windows)]
    nvml: Option<NvmlApi>,
    #[cfg(windows)]
    nvapi: Option<NvApi>,
    #[cfg(windows)]
    adl: Option<AdlApi>,
    #[cfg(windows)]
    pdh: Mutex<Option<win_ffi::PdhGpuMonitor>>,
    gpus: Vec<GpuSlot>,
}

#[derive(Clone)]
struct GpuSlot {
    caps: GpuCapabilities,
    #[cfg(windows)]
    nvml_idx: Option<u32>,
    #[cfg(windows)]
    nvapi_handle: usize,
    #[cfg(windows)]
    adl_adapter_idx: Option<i32>,
}

impl GpuTunerEngine {
    pub fn detect() -> Self {
        #[cfg(windows)]
        {
            Self::detect_windows()
        }
        #[cfg(not(windows))]
        {
            Self {
                inner: Arc::new(EngineInner { gpus: Vec::new() }),
            }
        }
    }

    pub fn list_gpus(&self) -> Vec<GpuCapabilities> {
        self.inner.gpus.iter().map(|s| s.caps.clone()).collect()
    }

    pub fn poll_telemetry(&self, gpu_idx: u32) -> Option<GpuTelemetry> {
        #[cfg(windows)]
        {
            let slot = self.inner.gpus.get(gpu_idx as usize)?;
            self.poll_windows(slot)
        }
        #[cfg(not(windows))]
        {
            let _ = gpu_idx;
            None
        }
    }

    pub fn apply_profile(&self, gpu_idx: u32, profile: &GpuOcProfile) -> Result<String> {
        #[cfg(windows)]
        {
            let slot = self
                .inner
                .gpus
                .get(gpu_idx as usize)
                .ok_or_else(|| Win32Error::InvalidInput(format!("GPU #{gpu_idx} não encontrada")))?;
            self.apply_profile_windows(slot, profile)
        }
        #[cfg(not(windows))]
        {
            let _ = (gpu_idx, profile);
            Err(Win32Error::InvalidInput("Somente suportado no Windows".into()))
        }
    }

    pub fn apply_fan_target(
        &self,
        gpu_idx: u32,
        mode: FanControlMode,
        target_pct: u32,
    ) -> Result<()> {
        #[cfg(windows)]
        {
            let slot = self
                .inner
                .gpus
                .get(gpu_idx as usize)
                .ok_or_else(|| Win32Error::InvalidInput(format!("GPU #{gpu_idx} não encontrada")))?;
            self.apply_fan_windows(slot, mode, target_pct)
        }
        #[cfg(not(windows))]
        {
            let _ = (gpu_idx, mode, target_pct);
            Err(Win32Error::InvalidInput("Somente suportado no Windows".into()))
        }
    }

    pub fn reset_stock(&self, gpu_idx: u32) -> Result<String> {
        let stock = GpuOcProfile::stock();
        self.apply_profile(gpu_idx, &stock)
    }
}

#[cfg(windows)]
mod win_ffi {
    use super::*;
    use std::ffi::CStr;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    pub type HModule = *mut c_void;
    pub type NvmlDevice = *mut c_void;

    #[repr(C)]
    #[derive(Debug, Copy, Clone, Default)]
    pub struct NvmlUtilization {
        pub gpu: u32,
        pub memory: u32,
    }

    #[repr(C)]
    #[derive(Debug, Copy, Clone, Default)]
    pub struct NvmlMemory {
        pub total: u64,
        pub free: u64,
        pub used: u64,
    }

    pub struct NvmlApi {
        lib: HModule,
        pub shutdown: Option<unsafe extern "C" fn() -> i32>,
        pub device_get_count: unsafe extern "C" fn(*mut u32) -> i32,
        pub device_get_handle: unsafe extern "C" fn(u32, *mut NvmlDevice) -> i32,
        pub device_get_name: unsafe extern "C" fn(NvmlDevice, *mut u8, u32) -> i32,
        pub device_get_temp: Option<unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> i32>,
        pub device_get_clock: Option<unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> i32>,
        pub device_get_util:
            Option<unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> i32>,
        pub device_get_mem: Option<unsafe extern "C" fn(NvmlDevice, *mut NvmlMemory) -> i32>,
        pub device_get_fan: Option<unsafe extern "C" fn(NvmlDevice, *mut u32) -> i32>,
        pub device_get_num_fans: Option<unsafe extern "C" fn(NvmlDevice, *mut u32) -> i32>,
        pub device_get_power_mw: Option<unsafe extern "C" fn(NvmlDevice, *mut u32) -> i32>,
        pub device_get_power_limit: Option<unsafe extern "C" fn(NvmlDevice, *mut u32) -> i32>,
        pub device_get_power_default: Option<unsafe extern "C" fn(NvmlDevice, *mut u32) -> i32>,
        pub device_get_power_constraints:
            Option<unsafe extern "C" fn(NvmlDevice, *mut u32, *mut u32) -> i32>,
        pub device_set_power_limit: Option<unsafe extern "C" fn(NvmlDevice, u32) -> i32>,
        pub device_get_gpc_offset: Option<unsafe extern "C" fn(NvmlDevice, *mut i32) -> i32>,
        pub device_set_gpc_offset: Option<unsafe extern "C" fn(NvmlDevice, i32) -> i32>,
        pub device_get_mem_offset: Option<unsafe extern "C" fn(NvmlDevice, *mut i32) -> i32>,
        pub device_set_mem_offset: Option<unsafe extern "C" fn(NvmlDevice, i32) -> i32>,
        pub device_set_fan_v2: Option<unsafe extern "C" fn(NvmlDevice, u32, u32) -> i32>,
        pub device_set_default_fan_v2: Option<unsafe extern "C" fn(NvmlDevice, u32) -> i32>,
    }

    unsafe impl Send for NvmlApi {}
    unsafe impl Sync for NvmlApi {}

    impl Drop for NvmlApi {
        fn drop(&mut self) {
            unsafe {
                if let Some(f) = self.shutdown {
                    let _ = f();
                }
                if !self.lib.is_null() {
                    FreeLibrary(self.lib as _);
                }
            }
        }
    }

    pub struct NvApi {
        lib: HModule,
        pub unload: Option<unsafe extern "C" fn() -> i32>,
        pub enum_physical_gpus:
            Option<unsafe extern "C" fn(*mut *mut c_void, *mut u32) -> i32>,
        pub get_full_name: Option<unsafe extern "C" fn(*mut c_void, *mut u8) -> i32>,
        pub get_thermal:
            Option<unsafe extern "C" fn(*mut c_void, u32, *mut NvGpuThermalSettings) -> i32>,
        pub get_dyn_pstates:
            Option<unsafe extern "C" fn(*mut c_void, *mut NvGpuDynamicPstatesInfoEx) -> i32>,
        pub get_all_clocks:
            Option<unsafe extern "C" fn(*mut c_void, *mut NvGpuClockFrequencies) -> i32>,
        pub get_tach: Option<unsafe extern "C" fn(*mut c_void, *mut u32) -> i32>,
        pub get_pstates20:
            Option<unsafe extern "C" fn(*mut c_void, *mut NvGpuPerfPstates20InfoV2) -> i32>,
        pub set_pstates20:
            Option<unsafe extern "C" fn(*mut c_void, *mut NvGpuPerfPstates20InfoV2) -> i32>,
    }

    unsafe impl Send for NvApi {}
    unsafe impl Sync for NvApi {}

    impl Drop for NvApi {
        fn drop(&mut self) {
            unsafe {
                if let Some(f) = self.unload {
                    let _ = f();
                }
                if !self.lib.is_null() {
                    FreeLibrary(self.lib as _);
                }
            }
        }
    }

    pub struct AdlApi {
        lib: HModule,
        pub context: *mut c_void,
        pub destroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
        pub num_adapters: Option<unsafe extern "C" fn(*mut c_void, *mut i32) -> i32>,
        pub adapter_info_get:
            Option<unsafe extern "C" fn(*mut c_void, *mut AdlAdapterInfo, i32) -> i32>,
        pub pmlog_get: Option<
            unsafe extern "C" fn(*mut c_void, i32, *mut AdlPmLogDataOutput) -> i32,
        >,
        pub odn_temp_get:
            Option<unsafe extern "C" fn(*mut c_void, i32, i32, *mut i32) -> i32>,
        pub odn_perf_status:
            Option<unsafe extern "C" fn(*mut c_void, i32, *mut AdlOdnPerformanceStatus) -> i32>,
        pub odn_fan_get:
            Option<unsafe extern "C" fn(*mut c_void, i32, *mut AdlOdnFanControl) -> i32>,
        pub odn_fan_set:
            Option<unsafe extern "C" fn(*mut c_void, i32, *mut AdlOdnFanControl) -> i32>,
        pub odn_power_set:
            Option<unsafe extern "C" fn(*mut c_void, i32, *mut AdlOdnPowerLimitSetting) -> i32>,
        pub od8_cur_get:
            Option<unsafe extern "C" fn(*mut c_void, i32, *mut AdlOd8CurrentSetting) -> i32>,
        pub od8_set: Option<
            unsafe extern "C" fn(
                *mut c_void,
                i32,
                *mut AdlOd8SetSetting,
                *mut AdlOd8CurrentSetting,
            ) -> i32,
        >,
    }

    /// Universal Windows PDH GPU Engine + Dedicated VRAM monitor (works on all AMD/Intel/NVIDIA GPUs)
    pub struct PdhGpuMonitor {
        lib: HModule,
        query: *mut c_void,
        counter_gpu_util: *mut c_void,
        counter_vram_used: *mut c_void,
        collect_fn: unsafe extern "system" fn(*mut c_void) -> i32,
        get_array_fn:
            unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut u32, *mut u8) -> i32,
        close_fn: unsafe extern "system" fn(*mut c_void) -> i32,
        collected_once: bool,
    }

    unsafe impl Send for PdhGpuMonitor {}

    impl Drop for PdhGpuMonitor {
        fn drop(&mut self) {
            unsafe {
                if !self.query.is_null() {
                    let _ = (self.close_fn)(self.query);
                }
                if !self.lib.is_null() {
                    FreeLibrary(self.lib as _);
                }
            }
        }
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct PdhFmtCounterValueItemW {
        sz_name: *mut u16,
        status: u32,
        _pad: u32,
        double_value: f64,
    }

    impl PdhGpuMonitor {
        pub fn new() -> Option<Self> {
            unsafe {
                let lib = load_first(&["pdh.dll", r"C:\Windows\System32\pdh.dll"]);
                if lib.is_null() {
                    return None;
                }
                let open_fn: unsafe extern "system" fn(*const u16, usize, *mut *mut c_void) -> i32 =
                    match sym(lib, b"PdhOpenQueryW\0") {
                        Some(f) => f,
                        None => {
                            FreeLibrary(lib as _);
                            return None;
                        }
                    };
                let add_fn: unsafe extern "system" fn(
                    *mut c_void,
                    *const u16,
                    usize,
                    *mut *mut c_void,
                ) -> i32 = match sym(lib, b"PdhAddEnglishCounterW\0") {
                    Some(f) => f,
                    None => {
                        FreeLibrary(lib as _);
                        return None;
                    }
                };
                let collect_fn: unsafe extern "system" fn(*mut c_void) -> i32 =
                    match sym(lib, b"PdhCollectQueryData\0") {
                        Some(f) => f,
                        None => {
                            FreeLibrary(lib as _);
                            return None;
                        }
                    };
                let get_array_fn: unsafe extern "system" fn(
                    *mut c_void,
                    u32,
                    *mut u32,
                    *mut u32,
                    *mut u8,
                ) -> i32 = match sym(lib, b"PdhGetFormattedCounterArrayW\0") {
                    Some(f) => f,
                    None => {
                        FreeLibrary(lib as _);
                        return None;
                    }
                };
                let close_fn: unsafe extern "system" fn(*mut c_void) -> i32 =
                    match sym(lib, b"PdhCloseQuery\0") {
                        Some(f) => f,
                        None => {
                            FreeLibrary(lib as _);
                            return None;
                        }
                    };

                let mut query: *mut c_void = std::ptr::null_mut();
                if open_fn(std::ptr::null(), 0, &mut query) != 0 || query.is_null() {
                    FreeLibrary(lib as _);
                    return None;
                }

                let p_util = to_wide_null(r"\GPU Engine(*engtype_3D)\Utilization Percentage");
                let mut c_util: *mut c_void = std::ptr::null_mut();
                let _ = add_fn(query, p_util.as_ptr(), 0, &mut c_util);

                let p_vram = to_wide_null(r"\GPU Adapter Memory(*)\Dedicated Usage");
                let mut c_vram: *mut c_void = std::ptr::null_mut();
                let _ = add_fn(query, p_vram.as_ptr(), 0, &mut c_vram);

                let collected_once = collect_fn(query) == 0;

                Some(Self {
                    lib,
                    query,
                    counter_gpu_util: c_util,
                    counter_vram_used: c_vram,
                    collect_fn,
                    get_array_fn,
                    close_fn,
                    collected_once,
                })
            }
        }

        pub fn sample(&mut self) -> (Option<u32>, Option<u64>) {
            unsafe {
                if (self.collect_fn)(self.query) != 0 {
                    return (None, None);
                }
                if !self.collected_once {
                    self.collected_once = true;
                    return (None, None);
                }
                let util = self.sum_counter(self.counter_gpu_util).map(|s| s.round().clamp(0.0, 100.0) as u32);
                let vram_mb = self
                    .sum_counter(self.counter_vram_used)
                    .map(|bytes| (bytes / (1024.0 * 1024.0)).round().max(0.0) as u64);
                (util, vram_mb)
            }
        }

        unsafe fn sum_counter(&self, counter: *mut c_void) -> Option<f64> {
            if counter.is_null() {
                return None;
            }
            const PDH_FMT_DOUBLE: u32 = 0x0000_0200;
            const PDH_MORE_DATA: i32 = 0x8000_07D2u32 as i32;
            let mut buf_size = 0u32;
            let mut item_count = 0u32;
            let rc = (self.get_array_fn)(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                std::ptr::null_mut(),
            );
            if rc != PDH_MORE_DATA || buf_size == 0 {
                return None;
            }
            let mut buf = vec![
                0u64;
                (buf_size as usize).div_ceil(std::mem::size_of::<u64>())
            ];
            if (self.get_array_fn)(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                buf.as_mut_ptr() as *mut u8,
            ) != 0
            {
                return None;
            }
            let item_size = std::mem::size_of::<PdhFmtCounterValueItemW>();
            let max_items = (buf_size as usize) / item_size;
            let count = (item_count as usize).min(max_items);
            let items = std::slice::from_raw_parts(
                buf.as_ptr() as *const PdhFmtCounterValueItemW,
                count,
            );
            let mut sum = 0.0_f64;
            let mut valid = false;
            for item in items {
                if item.status == 0 && item.double_value.is_finite() {
                    sum += item.double_value;
                    valid = true;
                }
            }
            if valid { Some(sum) } else { None }
        }
    }

    unsafe impl Send for AdlApi {}
    unsafe impl Sync for AdlApi {}

    impl Drop for AdlApi {
        fn drop(&mut self) {
            unsafe {
                if let Some(f) = self.destroy {
                    if !self.context.is_null() {
                        let _ = f(self.context);
                    }
                }
                if !self.lib.is_null() {
                    FreeLibrary(self.lib as _);
                }
            }
        }
    }

    unsafe fn sym<T>(lib: HModule, name: &[u8]) -> Option<T> {
        let ptr = GetProcAddress(lib as _, name.as_ptr());
        if ptr.is_none() {
            None
        } else {
            Some(std::mem::transmute_copy(&ptr))
        }
    }

    unsafe fn load_first(candidates: &[&str]) -> HModule {
        for c in candidates {
            let wide = to_wide_null(c);
            let h = LoadLibraryW(wide.as_ptr());
            if !h.is_null() {
                return h as HModule;
            }
        }
        std::ptr::null_mut()
    }

    pub fn load_nvml() -> Option<NvmlApi> {
        unsafe {
            let lib = load_first(&[
                "nvml.dll",
                r"C:\Windows\System32\nvml.dll",
                r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll",
            ]);
            if lib.is_null() {
                return None;
            }
            let init: unsafe extern "C" fn() -> i32 = match sym(lib, b"nvmlInit_v2\0") {
                Some(f) => f,
                None => {
                    FreeLibrary(lib as _);
                    return None;
                }
            };
            let device_get_count = match sym(lib, b"nvmlDeviceGetCount_v2\0") {
                Some(f) => f,
                None => {
                    FreeLibrary(lib as _);
                    return None;
                }
            };
            let device_get_handle = match sym(lib, b"nvmlDeviceGetHandleByIndex_v2\0") {
                Some(f) => f,
                None => {
                    FreeLibrary(lib as _);
                    return None;
                }
            };
            let device_get_name = match sym(lib, b"nvmlDeviceGetName\0") {
                Some(f) => f,
                None => {
                    FreeLibrary(lib as _);
                    return None;
                }
            };
            if init() != 0 {
                FreeLibrary(lib as _);
                return None;
            }
            Some(NvmlApi {
                lib,
                shutdown: sym(lib, b"nvmlShutdown\0"),
                device_get_count,
                device_get_handle,
                device_get_name,
                device_get_temp: sym(lib, b"nvmlDeviceGetTemperature\0"),
                device_get_clock: sym(lib, b"nvmlDeviceGetClockInfo\0"),
                device_get_util: sym(lib, b"nvmlDeviceGetUtilizationRates\0"),
                device_get_mem: sym(lib, b"nvmlDeviceGetMemoryInfo\0"),
                device_get_fan: sym(lib, b"nvmlDeviceGetFanSpeed\0"),
                device_get_num_fans: sym(lib, b"nvmlDeviceGetNumFans\0"),
                device_get_power_mw: sym(lib, b"nvmlDeviceGetPowerUsage\0"),
                device_get_power_limit: sym(lib, b"nvmlDeviceGetPowerManagementLimit\0"),
                device_get_power_default: sym(lib, b"nvmlDeviceGetPowerManagementDefaultLimit\0"),
                device_get_power_constraints: sym(
                    lib,
                    b"nvmlDeviceGetPowerManagementLimitConstraints\0",
                ),
                device_set_power_limit: sym(lib, b"nvmlDeviceSetPowerManagementLimit\0"),
                device_get_gpc_offset: sym(lib, b"nvmlDeviceGetGpcClkVfOffset\0"),
                device_set_gpc_offset: sym(lib, b"nvmlDeviceSetGpcClkVfOffset\0"),
                device_get_mem_offset: sym(lib, b"nvmlDeviceGetMemClkVfOffset\0"),
                device_set_mem_offset: sym(lib, b"nvmlDeviceSetMemClkVfOffset\0"),
                device_set_fan_v2: sym(lib, b"nvmlDeviceSetFanSpeed_v2\0"),
                device_set_default_fan_v2: sym(lib, b"nvmlDeviceSetDefaultFanSpeed_v2\0"),
            })
        }
    }

    pub fn load_nvapi() -> Option<NvApi> {
        unsafe {
            let lib = load_first(&["nvapi64.dll", r"C:\Windows\System32\nvapi64.dll"]);
            if lib.is_null() {
                return None;
            }
            let qi: unsafe extern "C" fn(u32) -> *mut c_void =
                match sym(lib, b"nvapi_QueryInterface\0") {
                    Some(f) => f,
                    None => {
                        FreeLibrary(lib as _);
                        return None;
                    }
                };
            let q = |id: u32| -> *mut c_void { qi(id) };
            let init_ptr = q(0x0150_E828);
            if init_ptr.is_null() {
                FreeLibrary(lib as _);
                return None;
            }
            let init_fn: unsafe extern "C" fn() -> i32 = std::mem::transmute_copy(&init_ptr);
            if init_fn() != 0 {
                FreeLibrary(lib as _);
                return None;
            }

            unsafe fn opt_fn<T>(ptr: *mut c_void) -> Option<T> {
                if ptr.is_null() {
                    None
                } else {
                    Some(std::mem::transmute_copy(&ptr))
                }
            }

            Some(NvApi {
                lib,
                unload: opt_fn(q(0xD22B_DD7E)),
                enum_physical_gpus: opt_fn(q(0xE5AC_921F)),
                get_full_name: opt_fn(q(0xCEEE_8E9F)),
                get_thermal: opt_fn(q(0xE364_0A56)),
                get_dyn_pstates: opt_fn(q(0x189A_1FDF)),
                get_all_clocks: opt_fn(q(0x60DE_D2ED)),
                get_tach: opt_fn(q(0x5F60_8315)),
                get_pstates20: opt_fn(q(0x6FF8_1213)),
                set_pstates20: opt_fn(q(0x0F4D_AE6B)),
            })
        }
    }

    unsafe extern "C" fn adl_malloc(size: i32) -> *mut c_void {
        if size <= 0 {
            return std::ptr::null_mut();
        }
        let layout = match std::alloc::Layout::from_size_align(size as usize, 8) {
            Ok(l) => l,
            Err(_) => return std::ptr::null_mut(),
        };
        std::alloc::alloc_zeroed(layout) as *mut c_void
    }

    pub fn load_adl2() -> Option<AdlApi> {
        unsafe {
            let lib = load_first(&["atiadlxx.dll", r"C:\Windows\System32\atiadlxx.dll"]);
            if lib.is_null() {
                return None;
            }
            let create: unsafe extern "C" fn(
                unsafe extern "C" fn(i32) -> *mut c_void,
                i32,
                *mut *mut c_void,
            ) -> i32 = match sym(lib, b"ADL2_Main_Control_Create\0") {
                Some(f) => f,
                None => {
                    FreeLibrary(lib as _);
                    return None;
                }
            };
            let mut ctx: *mut c_void = std::ptr::null_mut();
            if create(adl_malloc, 1, &mut ctx) != 0 || ctx.is_null() {
                FreeLibrary(lib as _);
                return None;
            }
            Some(AdlApi {
                lib,
                context: ctx,
                destroy: sym(lib, b"ADL2_Main_Control_Destroy\0"),
                num_adapters: sym(lib, b"ADL2_Adapter_NumberOfAdapters_Get\0"),
                adapter_info_get: sym(lib, b"ADL2_Adapter_AdapterInfo_Get\0"),
                pmlog_get: sym(lib, b"ADL2_New_QueryPMLogData_Get\0"),
                odn_temp_get: sym(lib, b"ADL2_OverdriveN_Temperature_Get\0"),
                odn_perf_status: sym(lib, b"ADL2_OverdriveN_PerformanceStatus_Get\0"),
                odn_fan_get: sym(lib, b"ADL2_OverdriveN_FanControl_Get\0"),
                odn_fan_set: sym(lib, b"ADL2_OverdriveN_FanControl_Set\0"),
                odn_power_set: sym(lib, b"ADL2_OverdriveN_PowerLimit_Set\0"),
                od8_cur_get: sym(lib, b"ADL2_Overdrive8_Current_Setting_Get\0"),
                od8_set: sym(lib, b"ADL2_Overdrive8_Setting_Set\0"),
            })
        }
    }

    pub fn cstr_buf(buf: &[u8]) -> String {
        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        CStr::from_bytes_with_nul(&[&buf[..len], &[0]].concat())
            .map(|c| c.to_string_lossy().trim().to_string())
            .unwrap_or_default()
    }
}

#[cfg(windows)]
use win_ffi::{load_adl2, load_nvapi, load_nvml, AdlApi, NvApi, NvmlApi, NvmlMemory, NvmlUtilization};

#[cfg(windows)]
impl GpuTunerEngine {
    fn detect_windows() -> Self {
        let nvml = load_nvml();
        let nvapi = load_nvapi();
        let adl = load_adl2();
        let mut gpus: Vec<GpuSlot> = Vec::new();
        let mut seen_names: HashSet<String> = HashSet::new();

        // Collect NVAPI physical GPU handles first so we can pair them cleanly with NVML
        let mut nvapi_handles: Vec<(*mut c_void, String)> = Vec::new();
        if let Some(ref api) = nvapi {
            unsafe {
                if let Some(enum_fn) = api.enum_physical_gpus {
                    let mut raw: [*mut c_void; 64] = [std::ptr::null_mut(); 64];
                    let mut cnt = 0u32;
                    if enum_fn(raw.as_mut_ptr(), &mut cnt) == 0 {
                        for h in raw.into_iter().take((cnt as usize).min(64)) {
                            if h.is_null() {
                                continue;
                            }
                            let mut name_buf = [0u8; 64];
                            let n = if let Some(gn) = api.get_full_name {
                                if gn(h, name_buf.as_mut_ptr()) == 0 {
                                    win_ffi::cstr_buf(&name_buf)
                                } else {
                                    "NVIDIA GeForce".into()
                                }
                            } else {
                                "NVIDIA GeForce".into()
                            };
                            nvapi_handles.push((h, n));
                        }
                    }
                }
            }
        }

        if let Some(ref nv) = nvml {
            unsafe {
                let mut count = 0u32;
                if (nv.device_get_count)(&mut count) == 0 {
                    for i in 0..count.min(8) {
                        let mut dev: *mut c_void = std::ptr::null_mut();
                        if (nv.device_get_handle)(i, &mut dev) != 0 || dev.is_null() {
                            continue;
                        }
                        let mut name_buf = [0u8; 96];
                        let name = if (nv.device_get_name)(dev, name_buf.as_mut_ptr(), 96) == 0 {
                            win_ffi::cstr_buf(&name_buf)
                        } else {
                            format!("NVIDIA GPU #{i}")
                        };
                        seen_names.insert(name.to_lowercase());

                        let mut def_mw = 200_000u32;
                        let mut min_mw = 100_000u32;
                        let mut max_mw = 240_000u32;
                        if let Some(f) = nv.device_get_power_default {
                            let _ = f(dev, &mut def_mw);
                        }
                        if let Some(f) = nv.device_get_power_constraints {
                            let _ = f(dev, &mut min_mw, &mut max_mw);
                        }
                        let def_w = (def_mw / 1000).max(50);
                        let min_w = (min_mw / 1000).max(30);
                        let max_w = (max_mw / 1000).max(def_w);
                        let min_pct = ((min_w as f32 / def_w as f32) * 100.0).round() as u32;
                        let max_pct = ((max_w as f32 / def_w as f32) * 100.0).round() as u32;

                        let mut fans = 0u32;
                        if let Some(f) = nv.device_get_num_fans {
                            let _ = f(dev, &mut fans);
                        }
                        if fans == 0 {
                            if let Some(f) = nv.device_get_fan {
                                let mut s = 0u32;
                                if f(dev, &mut s) == 0 {
                                    fans = 1;
                                }
                            }
                        }

                        let paired_handle = nvapi_handles
                            .get(i as usize)
                            .map(|(h, _)| *h as usize)
                            .unwrap_or(0);
                        let backend = if paired_handle != 0 {
                            GpuBackend::NvmlNvapi
                        } else {
                            GpuBackend::NvmlOnly
                        };

                        gpus.push(GpuSlot {
                            caps: GpuCapabilities {
                                index: gpus.len() as u32,
                                name,
                                backend,
                                min_power_w: min_w,
                                default_power_w: def_w,
                                max_power_w: max_w,
                                min_power_pct: min_pct.clamp(40, 100),
                                max_power_pct: max_pct.clamp(100, 150),
                                core_offset_min_mhz: -300,
                                core_offset_max_mhz: 350,
                                mem_offset_min_mhz: -500,
                                mem_offset_max_mhz: 1800,
                                supports_voltage_mv: paired_handle != 0,
                                voltage_min_mv: -150,
                                voltage_max_mv: 50,
                                supports_fan_control: fans > 0 || nv.device_set_fan_v2.is_some(),
                                fan_count: fans.max(1),
                                supports_temp_limit: false,
                                min_temp_c: 65,
                                max_temp_c: 92,
                            },
                            nvml_idx: Some(i),
                            nvapi_handle: paired_handle,
                            adl_adapter_idx: None,
                        });
                    }
                }
            }
        } else if !nvapi_handles.is_empty() {
            for (h, name) in nvapi_handles {
                seen_names.insert(name.to_lowercase());
                gpus.push(GpuSlot {
                    caps: GpuCapabilities {
                        index: gpus.len() as u32,
                        name,
                        backend: GpuBackend::NvapiOnly,
                        min_power_w: 100,
                        default_power_w: 200,
                        max_power_w: 250,
                        min_power_pct: 50,
                        max_power_pct: 120,
                        core_offset_min_mhz: -300,
                        core_offset_max_mhz: 350,
                        mem_offset_min_mhz: -500,
                        mem_offset_max_mhz: 1500,
                        supports_voltage_mv: true,
                        voltage_min_mv: -150,
                        voltage_max_mv: 50,
                        supports_fan_control: false,
                        fan_count: 1,
                        supports_temp_limit: false,
                        min_temp_c: 65,
                        max_temp_c: 90,
                    },
                    nvml_idx: None,
                    nvapi_handle: h as usize,
                    adl_adapter_idx: None,
                });
            }
        }

        // Probe AMD ADL2 adapters (deduplicate multi-output virtual display adapters by bus/device/name)
        if let Some(ref adl_api) = adl {
            unsafe {
                if let (Some(num_fn), Some(info_fn)) = (adl_api.num_adapters, adl_api.adapter_info_get) {
                    let mut n = 0i32;
                    if num_fn(adl_api.context, &mut n) == 0 && n > 0 {
                        let count = (n as usize).min(32);
                        let mut infos: Vec<AdlAdapterInfo> = vec![std::mem::zeroed(); count];
                        let bytes = (count * std::mem::size_of::<AdlAdapterInfo>()) as i32;
                        if info_fn(adl_api.context, infos.as_mut_ptr(), bytes) == 0 {
                            let mut seen_bdf: HashSet<(i32, i32, i32)> = HashSet::new();
                            for info in infos {
                                if info.present == 0 || info.vendor_id != 0x1002 {
                                    continue;
                                }
                                let bdf = (info.bus_number, info.device_number, info.function_number);
                                if !seen_bdf.insert(bdf) {
                                    continue;
                                }
                                let name = win_ffi::cstr_buf(&info.adapter_name);
                                if name.is_empty() || !seen_names.insert(name.to_lowercase()) {
                                    continue;
                                }
                                gpus.push(GpuSlot {
                                    caps: GpuCapabilities {
                                        index: gpus.len() as u32,
                                        name,
                                        backend: GpuBackend::AmdAdl2,
                                        min_power_w: 80,
                                        default_power_w: 200,
                                        max_power_w: 260,
                                        min_power_pct: 50,
                                        max_power_pct: 120,
                                        core_offset_min_mhz: -300,
                                        core_offset_max_mhz: 350,
                                        mem_offset_min_mhz: -300,
                                        mem_offset_max_mhz: 400,
                                        supports_voltage_mv: false,
                                        voltage_min_mv: -100,
                                        voltage_max_mv: 25,
                                        supports_fan_control: adl_api.odn_fan_set.is_some(),
                                        fan_count: 1,
                                        supports_temp_limit: true,
                                        min_temp_c: 65,
                                        max_temp_c: 95,
                                    },
                                    nvml_idx: None,
                                    nvapi_handle: 0,
                                    adl_adapter_idx: Some(info.adapter_index),
                                });
                            }
                        }
                    }
                }
            }
        }

        // Friendly read-only DXGI/registry adapter fallback if no NVML/NVAPI/ADL2 present
        if gpus.is_empty() {
            if let Some(name) = detect_primary_gpu_name_from_registry() {
                gpus.push(GpuSlot {
                    caps: GpuCapabilities {
                        index: 0,
                        name,
                        backend: GpuBackend::None,
                        min_power_w: 100,
                        default_power_w: 100,
                        max_power_w: 100,
                        min_power_pct: 100,
                        max_power_pct: 100,
                        core_offset_min_mhz: 0,
                        core_offset_max_mhz: 0,
                        mem_offset_min_mhz: 0,
                        mem_offset_max_mhz: 0,
                        supports_voltage_mv: false,
                        voltage_min_mv: 0,
                        voltage_max_mv: 0,
                        supports_fan_control: false,
                        fan_count: 0,
                        supports_temp_limit: false,
                        min_temp_c: 65,
                        max_temp_c: 90,
                    },
                    nvml_idx: None,
                    nvapi_handle: 0,
                    adl_adapter_idx: None,
                });
            }
        }

        Self {
            inner: Arc::new(EngineInner {
                nvml,
                nvapi,
                adl,
                pdh: Mutex::new(win_ffi::PdhGpuMonitor::new()),
                gpus,
            }),
        }
    }

    fn poll_windows(&self, slot: &GpuSlot) -> Option<GpuTelemetry> {
        let mut t = GpuTelemetry {
            gpu_index: slot.caps.index,
            name: slot.caps.name.clone(),
            backend: slot.caps.backend,
            temp_c: 0,
            hotspot_c: None,
            gpu_load_pct: 0,
            mem_load_pct: 0,
            core_clock_mhz: 0,
            mem_clock_mhz: 0,
            power_w: 0.0,
            power_limit_w: slot.caps.default_power_w as f32,
            fan_pct: 0,
            fan_rpm: 0,
            vram_used_mb: 0,
            vram_total_mb: 0,
            voltage_mv: None,
            core_offset_mhz: 0,
            mem_offset_mhz: 0,
        };

        if let (Some(nv), Some(nv_idx)) = (&self.inner.nvml, slot.nvml_idx) {
            unsafe {
                let mut dev: *mut c_void = std::ptr::null_mut();
                if (nv.device_get_handle)(nv_idx, &mut dev) == 0 && !dev.is_null() {
                    if let Some(f) = nv.device_get_temp {
                        let _ = f(dev, 0, &mut t.temp_c);
                    }
                    if let Some(f) = nv.device_get_clock {
                        let _ = f(dev, 0, &mut t.core_clock_mhz); // NVML_CLOCK_GRAPHICS
                        let _ = f(dev, 2, &mut t.mem_clock_mhz); // NVML_CLOCK_MEM
                    }
                    if let Some(f) = nv.device_get_util {
                        let mut u = NvmlUtilization::default();
                        if f(dev, &mut u) == 0 {
                            t.gpu_load_pct = u.gpu;
                            t.mem_load_pct = u.memory;
                        }
                    }
                    if let Some(f) = nv.device_get_mem {
                        let mut m = NvmlMemory::default();
                        if f(dev, &mut m) == 0 {
                            t.vram_used_mb = m.used / (1024 * 1024);
                            t.vram_total_mb = m.total / (1024 * 1024);
                        }
                    }
                    if let Some(f) = nv.device_get_fan {
                        let _ = f(dev, &mut t.fan_pct);
                    }
                    if let Some(f) = nv.device_get_power_mw {
                        let mut mw = 0u32;
                        if f(dev, &mut mw) == 0 {
                            t.power_w = mw as f32 / 1000.0;
                        }
                    }
                    if let Some(f) = nv.device_get_power_limit {
                        let mut lmw = 0u32;
                        if f(dev, &mut lmw) == 0 {
                            t.power_limit_w = lmw as f32 / 1000.0;
                        }
                    }
                    if let Some(f) = nv.device_get_gpc_offset {
                        let _ = f(dev, &mut t.core_offset_mhz);
                    }
                    if let Some(f) = nv.device_get_mem_offset {
                        let _ = f(dev, &mut t.mem_offset_mhz);
                    }
                }
            }
        }

        if let (Some(api), h_raw) = (&self.inner.nvapi, slot.nvapi_handle) {
            if h_raw != 0 {
                let h = h_raw as *mut c_void;
                unsafe {
                    if let Some(f) = api.get_tach {
                        let _ = f(h, &mut t.fan_rpm);
                    }
                    if t.temp_c == 0 {
                        if let Some(f) = api.get_thermal {
                            let mut th: NvGpuThermalSettings = std::mem::zeroed();
                            th.version = (std::mem::size_of::<NvGpuThermalSettings>() as u32) | (2 << 16);
                            if f(h, 0, &mut th) == 0 && th.count > 0 {
                                t.temp_c = th.sensors[0].current_temp.max(0) as u32;
                            }
                        }
                    }
                    if t.gpu_load_pct == 0 {
                        if let Some(f) = api.get_dyn_pstates {
                            let mut dp: NvGpuDynamicPstatesInfoEx = std::mem::zeroed();
                            dp.version =
                                (std::mem::size_of::<NvGpuDynamicPstatesInfoEx>() as u32) | (1 << 16);
                            if f(h, &mut dp) == 0 {
                                if dp.utilization[0].b_is_present != 0 {
                                    t.gpu_load_pct = dp.utilization[0].percentage;
                                }
                                if dp.utilization[2].b_is_present != 0 {
                                    t.mem_load_pct = dp.utilization[2].percentage;
                                }
                            }
                        }
                    }
                    if t.core_clock_mhz == 0 {
                        if let Some(f) = api.get_all_clocks {
                            let mut clk: NvGpuClockFrequencies = std::mem::zeroed();
                            clk.version =
                                (std::mem::size_of::<NvGpuClockFrequencies>() as u32) | (2 << 16);
                            clk.clock_type = 0; // current
                            if f(h, &mut clk) == 0 {
                                if clk.domain[0].b_is_present != 0 {
                                    t.core_clock_mhz = clk.domain[0].frequency_khz / 1000;
                                }
                                if clk.domain[4].b_is_present != 0 {
                                    t.mem_clock_mhz = clk.domain[4].frequency_khz / 1000;
                                }
                            }
                        }
                    }
                    if let Some(f) = api.get_pstates20 {
                        let mut ps: NvGpuPerfPstates20InfoV2 = std::mem::zeroed();
                        ps.version =
                            (std::mem::size_of::<NvGpuPerfPstates20InfoV2>() as u32) | (2 << 16);
                        if f(h, &mut ps) == 0 && ps.num_pstates > 0 {
                            let v = ps.pstates[0].base_voltages[0].volt_uv;
                            if v > 0 {
                                t.voltage_mv = Some(v / 1000);
                            }
                        }
                    }
                }
            }
        }

        if let (Some(adl), Some(adp_idx)) = (&self.inner.adl, slot.adl_adapter_idx) {
            unsafe {
                if let Some(pm_fn) = adl.pmlog_get {
                    let mut out: AdlPmLogDataOutput = std::mem::zeroed();
                    out.size = std::mem::size_of::<AdlPmLogDataOutput>() as i32;
                    if pm_fn(adl.context, adp_idx, &mut out) == 0 {
                        if out.sensors[1].supported != 0 {
                            t.core_clock_mhz = out.sensors[1].value.max(0) as u32;
                        }
                        if out.sensors[2].supported != 0 {
                            t.mem_clock_mhz = out.sensors[2].value.max(0) as u32;
                        }
                        if out.sensors[8].supported != 0 {
                            t.temp_c = out.sensors[8].value.max(0) as u32;
                        }
                        if out.sensors[27].supported != 0 {
                            t.hotspot_c = Some(out.sensors[27].value.max(0) as u32);
                        }
                        if out.sensors[14].supported != 0 {
                            t.fan_rpm = out.sensors[14].value.max(0) as u32;
                        }
                        if out.sensors[15].supported != 0 {
                            t.fan_pct = out.sensors[15].value.clamp(0, 100) as u32;
                        }
                        if out.sensors[19].supported != 0 {
                            t.gpu_load_pct = out.sensors[19].value.clamp(0, 100) as u32;
                        }
                        if out.sensors[23].supported != 0 {
                            t.power_w = out.sensors[23].value.max(0) as f32;
                        }
                    }
                }
                if t.temp_c == 0 {
                    if let Some(tf) = adl.odn_temp_get {
                        let mut milli_c = 0i32;
                        if tf(adl.context, adp_idx, 1, &mut milli_c) == 0 {
                            t.temp_c = (milli_c / 1000).max(0) as u32;
                        }
                    }
                }
                if t.core_clock_mhz == 0 || t.gpu_load_pct == 0 {
                    if let Some(ps_fn) = adl.odn_perf_status {
                        let mut ps = AdlOdnPerformanceStatus::default();
                        if ps_fn(adl.context, adp_idx, &mut ps) == 0 {
                            if t.core_clock_mhz == 0 && ps.core_clock > 0 {
                                t.core_clock_mhz = (ps.core_clock / 100) as u32;
                            }
                            if t.mem_clock_mhz == 0 && ps.memory_clock > 0 {
                                t.mem_clock_mhz = (ps.memory_clock / 100) as u32;
                            }
                            if t.gpu_load_pct == 0 && ps.gpu_activity_percent >= 0 {
                                t.gpu_load_pct = ps.gpu_activity_percent.clamp(0, 100) as u32;
                            }
                            if t.voltage_mv.is_none() && ps.vddc > 0 {
                                t.voltage_mv = Some(ps.vddc as u32);
                            }
                        }
                    }
                }
            }
        }

        if t.gpu_load_pct == 0 || t.vram_used_mb == 0 {
            if let Ok(mut pdh_guard) = self.inner.pdh.lock() {
                if let Some(ref mut pdh) = *pdh_guard {
                    let (pdh_util, pdh_vram) = pdh.sample();
                    if t.gpu_load_pct == 0 {
                        if let Some(u) = pdh_util {
                            t.gpu_load_pct = u;
                        }
                    }
                    if t.vram_used_mb == 0 {
                        if let Some(mb) = pdh_vram {
                            t.vram_used_mb = mb;
                        }
                    }
                }
            }
        }

        Some(t)
    }

    fn apply_profile_windows(&self, slot: &GpuSlot, profile: &GpuOcProfile) -> Result<String> {
        let mut p = profile.clone();
        p.clamp_to(&slot.caps);
        let mut notes: Vec<String> = Vec::new();
        let mut any_applied = false;

        // 1. NVIDIA NVML (Primary for Power Limit + Clocks on Turing/Ampere/Ada/Blackwell + Fans)
        if let (Some(nv), Some(nv_idx)) = (&self.inner.nvml, slot.nvml_idx) {
            unsafe {
                let mut dev: *mut c_void = std::ptr::null_mut();
                if (nv.device_get_handle)(nv_idx, &mut dev) == 0 && !dev.is_null() {
                    if let Some(set_pwr) = nv.device_set_power_limit {
                        let target_mw = ((slot.caps.default_power_w as f32
                            * (p.power_limit_pct as f32 / 100.0))
                            .round() as u32)
                            .clamp(slot.caps.min_power_w, slot.caps.max_power_w)
                            * 1000;
                        if set_pwr(dev, target_mw) == 0 {
                            notes.push(format!("Power {}W ({}%)", target_mw / 1000, p.power_limit_pct));
                            any_applied = true;
                        }
                    }

                    let mut nvml_clocks_ok = false;
                    if let (Some(set_gpc), Some(set_mem)) =
                        (nv.device_set_gpc_offset, nv.device_set_mem_offset)
                    {
                        let r1 = set_gpc(dev, p.core_offset_mhz);
                        let r2 = set_mem(dev, p.mem_offset_mhz);
                        if r1 == 0 || r2 == 0 {
                            notes.push(format!(
                                "Core {:+}MHz, Mem {:+}MHz (NVML)",
                                p.core_offset_mhz, p.mem_offset_mhz
                            ));
                            nvml_clocks_ok = true;
                            any_applied = true;
                        }
                    }

                    if !nvml_clocks_ok && slot.nvapi_handle != 0 {
                        if let Some(ref api) = self.inner.nvapi {
                            if apply_nvapi_pstates20(
                                api,
                                slot.nvapi_handle as *mut c_void,
                                p.core_offset_mhz,
                                p.mem_offset_mhz,
                                p.voltage_offset_mv,
                            ) {
                                notes.push(format!(
                                    "Core {:+}MHz, Mem {:+}MHz, V {:+}mV (NVAPI)",
                                    p.core_offset_mhz, p.mem_offset_mhz, p.voltage_offset_mv
                                ));
                                any_applied = true;
                            }
                        }
                    } else if slot.nvapi_handle != 0 {
                        if let Some(ref api) = self.inner.nvapi {
                            if apply_nvapi_voltage_only(
                                api,
                                slot.nvapi_handle as *mut c_void,
                                p.voltage_offset_mv,
                            ) {
                                notes.push(format!("Volt {:+}mV (NVAPI)", p.voltage_offset_mv));
                                any_applied = true;
                            }
                        }
                    }
                }
            }
        } else if slot.nvapi_handle != 0 {
            if let Some(ref api) = self.inner.nvapi {
                unsafe {
                    if apply_nvapi_pstates20(
                        api,
                        slot.nvapi_handle as *mut c_void,
                        p.core_offset_mhz,
                        p.mem_offset_mhz,
                        p.voltage_offset_mv,
                    ) {
                        notes.push(format!(
                            "Core {:+}MHz, Mem {:+}MHz, V {:+}mV (NVAPI)",
                            p.core_offset_mhz, p.mem_offset_mhz, p.voltage_offset_mv
                        ));
                        any_applied = true;
                    }
                }
            }
        }

        // 2. AMD ADL2 (Overdrive 8 + OverdriveN fallback)
        if let (Some(adl), Some(adp_idx)) = (&self.inner.adl, slot.adl_adapter_idx) {
            unsafe {
                let mut od8_applied = false;
                if let (Some(get8), Some(set8)) = (adl.od8_cur_get, adl.od8_set) {
                    let mut cur: AdlOd8CurrentSetting = std::mem::zeroed();
                    cur.count = OD8_BUF_COUNT as i32;
                    if get8(adl.context, adp_idx, &mut cur) == 0 && cur.count > 0 {
                        let valid_cnt = (cur.count as usize).min(OD8_BUF_COUNT);
                        let mut req: AdlOd8SetSetting = std::mem::zeroed();
                        req.count = valid_cnt as i32;
                        if p.core_offset_mhz == 0 && p.mem_offset_mhz == 0 && p.power_limit_pct == 100
                        {
                            // Reset entries explicitly requested
                            for idx in [0usize, 8, 9, 13] {
                                if idx < valid_cnt {
                                    req.table[idx].reset = 1;
                                }
                            }
                        } else {
                            // 0 = OD8_GFXCLK_FMAX, 8 = OD8_UCLK_FMAX, 9 = OD8_POWER_PERCENTAGE, 13 = OD8_OPERATING_TEMP_MAX
                            if valid_cnt > 0 {
                                req.table[0].value = (cur.table[0] + p.core_offset_mhz).max(500);
                                req.table[0].requested = 1;
                            }
                            if valid_cnt > 8 {
                                req.table[8].value = (cur.table[8] + p.mem_offset_mhz).max(500);
                                req.table[8].requested = 1;
                            }
                            if valid_cnt > 9 {
                                req.table[9].value = (p.power_limit_pct as i32) - 100;
                                req.table[9].requested = 1;
                            }
                            if valid_cnt > 13 {
                                if let Some(tl) = p.temp_limit_c {
                                    req.table[13].value = tl as i32;
                                    req.table[13].requested = 1;
                                }
                            }
                        }
                        if set8(adl.context, adp_idx, &mut req, &mut cur) == 0 {
                            notes.push(format!(
                                "OD8 Core {:+}MHz, Mem {:+}MHz, Power {}%",
                                p.core_offset_mhz, p.mem_offset_mhz, p.power_limit_pct
                            ));
                            any_applied = true;
                            od8_applied = true;
                        }
                    }
                }
                if !od8_applied {
                    if let Some(pset) = adl.odn_power_set {
                        let mut pw = AdlOdnPowerLimitSetting {
                            mode: if p.power_limit_pct == 100 { 0 } else { 1 },
                            tdp_limit: (p.power_limit_pct as i32) - 100,
                            max_operating_temp: p.temp_limit_c.unwrap_or(85) as i32,
                        };
                        if pset(adl.context, adp_idx, &mut pw) == 0 {
                            notes.push(format!("ODN Power {}%", p.power_limit_pct));
                            any_applied = true;
                        }
                    }
                }
            }
        }

        // 3. Fan initial state
        let fan_target = match p.fan_curve.mode {
            FanControlMode::AutoDriver => 0,
            FanControlMode::FixedManual => p.fan_curve.fixed_pct,
            FanControlMode::CustomCurve => p.fan_curve.evaluate_raw(55.0),
        };
        if self
            .apply_fan_windows(slot, p.fan_curve.mode, fan_target)
            .is_ok()
        {
            let fan_desc = match p.fan_curve.mode {
                FanControlMode::AutoDriver => "Fan Auto".to_string(),
                FanControlMode::FixedManual => format!("Fan Fixo {}%", p.fan_curve.fixed_pct),
                FanControlMode::CustomCurve => "Fan Curva Custom".to_string(),
            };
            notes.push(fan_desc);
            any_applied = true;
        }

        if !any_applied {
            return Err(Win32Error::Api {
                api: "GPU Tuner".into(),
                code: 5,
            });
        }
        Ok(notes.join(" | "))
    }

    fn apply_fan_windows(
        &self,
        slot: &GpuSlot,
        mode: FanControlMode,
        target_pct: u32,
    ) -> Result<()> {
        let clamped = target_pct.clamp(0, 100);
        let mut applied = false;

        if let (Some(nv), Some(nv_idx)) = (&self.inner.nvml, slot.nvml_idx) {
            unsafe {
                let mut dev: *mut c_void = std::ptr::null_mut();
                if (nv.device_get_handle)(nv_idx, &mut dev) == 0 && !dev.is_null() {
                    let fans = slot.caps.fan_count.max(1);
                    for f_idx in 0..fans {
                        let rc = match mode {
                            FanControlMode::AutoDriver => {
                                if let Some(f) = nv.device_set_default_fan_v2 {
                                    f(dev, f_idx)
                                } else {
                                    -1
                                }
                            }
                            FanControlMode::CustomCurve | FanControlMode::FixedManual => {
                                if let Some(f) = nv.device_set_fan_v2 {
                                    f(dev, f_idx, clamped)
                                } else {
                                    -1
                                }
                            }
                        };
                        if rc == 0 {
                            applied = true;
                        }
                    }
                }
            }
        }

        if !applied {
            if let (Some(adl), Some(adp_idx)) = (&self.inner.adl, slot.adl_adapter_idx) {
                unsafe {
                    if let (Some(fget), Some(fset)) = (adl.odn_fan_get, adl.odn_fan_set) {
                        let mut fc = AdlOdnFanControl::default();
                        let _ = fget(adl.context, adp_idx, &mut fc);
                        match mode {
                            FanControlMode::AutoDriver => fc.mode = 0,
                            FanControlMode::CustomCurve | FanControlMode::FixedManual => {
                                fc.mode = 1;
                                fc.fan_control_mode = 1;
                                fc.target_fan_speed = clamped as i32;
                            }
                        }
                        if fset(adl.context, adp_idx, &mut fc) == 0 {
                            applied = true;
                        }
                    }
                }
            }
        }

        if applied {
            Ok(())
        } else {
            Err(Win32Error::Api {
                api: "GpuFanControl".into(),
                code: 50,
            })
        }
    }
}

#[cfg(windows)]
unsafe fn apply_nvapi_pstates20(
    api: &NvApi,
    gpu_handle: *mut c_void,
    core_offset_mhz: i32,
    mem_offset_mhz: i32,
    voltage_offset_mv: i32,
) -> bool {
    let (Some(get_ps), Some(set_ps)) = (api.get_pstates20, api.set_pstates20) else {
        return false;
    };
    let mut current: NvGpuPerfPstates20InfoV2 = std::mem::zeroed();
    current.version = (std::mem::size_of::<NvGpuPerfPstates20InfoV2>() as u32) | (2 << 16);
    if get_ps(gpu_handle, &mut current) != 0 {
        return false;
    }

    let mut req: NvGpuPerfPstates20InfoV2 = std::mem::zeroed();
    req.version = current.version;
    req.b_is_editable = 1;
    req.num_pstates = 1;
    req.num_clocks = 2;
    req.pstates[0].pstate_id = 0; // P0 maximum performance state
    req.pstates[0].b_is_editable = 1;

    req.pstates[0].clocks[0].domain_id = 0; // Graphics / Core
    req.pstates[0].clocks[0].b_is_editable = 1;
    req.pstates[0].clocks[0].freq_delta_khz.value = core_offset_mhz * 1000;

    req.pstates[0].clocks[1].domain_id = 4; // Memory
    req.pstates[0].clocks[1].b_is_editable = 1;
    req.pstates[0].clocks[1].freq_delta_khz.value = mem_offset_mhz * 1000;

    if voltage_offset_mv != 0 || current.ov.num_voltages > 0 {
        req.ov.num_voltages = 1;
        req.ov.voltages[0].domain_id = 0;
        req.ov.voltages[0].b_is_editable = 1;
        req.ov.voltages[0].volt_delta_uv.value = voltage_offset_mv * 1000;
    }

    set_ps(gpu_handle, &mut req) == 0
}

#[cfg(windows)]
unsafe fn apply_nvapi_voltage_only(
    api: &NvApi,
    gpu_handle: *mut c_void,
    voltage_offset_mv: i32,
) -> bool {
    let Some(set_ps) = api.set_pstates20 else {
        return false;
    };
    let mut req: NvGpuPerfPstates20InfoV2 = std::mem::zeroed();
    req.version = (std::mem::size_of::<NvGpuPerfPstates20InfoV2>() as u32) | (2 << 16);
    req.b_is_editable = 1;
    req.ov.num_voltages = 1;
    req.ov.voltages[0].domain_id = 0;
    req.ov.voltages[0].b_is_editable = 1;
    req.ov.voltages[0].volt_delta_uv.value = voltage_offset_mv * 1000;
    set_ps(gpu_handle, &mut req) == 0
}

#[cfg(windows)]
fn detect_primary_gpu_name_from_registry() -> Option<String> {
    use crate::registry::{read_value, RegHive, RegValue};
    for i in 0..8 {
        let sub = format!(
            r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{i:04}"
        );
        if let Ok(Some(RegValue::Sz(desc))) = read_value(RegHive::Hklm, &sub, "DriverDesc") {
            let trimmed = desc.trim().to_string();
            if !trimmed.is_empty() && !trimmed.to_lowercase().contains("basic display") {
                return Some(trimmed);
            }
        }
    }
    None
}

// Keep unused imports clean across platforms
#[allow(dead_code)]
fn _keep_helpers_referenced() {
    let _ = to_wide_null("");
    let _ = from_wide_slice(&[]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvapi_struct_sizes_match_abi() {
        assert_eq!(std::mem::size_of::<NvGpuThermalSettings>(), 68);
        assert_eq!(std::mem::size_of::<NvGpuDynamicPstatesInfoEx>(), 72);
        assert_eq!(std::mem::size_of::<NvGpuClockFrequencies>(), 264);
        assert_eq!(std::mem::size_of::<NvGpuPerfPstates20InfoV2>(), 7416);
        assert_eq!(std::mem::size_of::<AdlSingleSensorData>(), 8);
    }

    #[test]
    fn fan_curve_evaluation_clamps_interpolates_and_respects_hysteresis() {
        let mut fc = FanCurveConfig::preset_balanced();
        fc.mode = FanControlMode::CustomCurve;
        fc.hysteresis_c = 3.0;
        fc.zero_rpm_below_c = Some(40.0);

        // Zero RPM below 40 C
        assert_eq!(fc.evaluate_raw(35.0), 0);
        // Exact point (50 -> 42)
        assert_eq!(fc.evaluate_raw(50.0), 42);
        // Midpoint between (50, 42) and (65, 62) at 57.5 C => 52%
        assert_eq!(fc.evaluate_raw(57.5), 52);
        // Clamped max above last point
        assert_eq!(fc.evaluate_raw(95.0), 100);

        // Hysteresis holds previous higher speed on small cooldown (< 3 C)
        let mut last_temp = 0.0_f32;
        let mut last_pct = u32::MAX;
        assert_eq!(fc.evaluate(65.0, &mut last_temp, &mut last_pct), 62);
        assert_eq!(fc.evaluate(63.5, &mut last_temp, &mut last_pct), 62);
        // Drops once temp cools more than hysteresis (3 C)
        assert!(fc.evaluate(60.0, &mut last_temp, &mut last_pct) < 62);
    }

    #[test]
    fn gpu_profiles_store_round_trip_and_clamp() {
        let caps = GpuCapabilities {
            index: 0,
            name: "Test GPU".into(),
            backend: GpuBackend::NvmlNvapi,
            min_power_w: 120,
            default_power_w: 200,
            max_power_w: 230,
            min_power_pct: 60,
            max_power_pct: 115,
            core_offset_min_mhz: -250,
            core_offset_max_mhz: 250,
            mem_offset_min_mhz: -400,
            mem_offset_max_mhz: 1200,
            supports_voltage_mv: true,
            voltage_min_mv: -100,
            voltage_max_mv: 25,
            supports_fan_control: true,
            fan_count: 2,
            supports_temp_limit: true,
            min_temp_c: 65,
            max_temp_c: 88,
        };

        let mut crazy = GpuOcProfile {
            name: "Extreme Test".into(),
            core_offset_mhz: 999,
            mem_offset_mhz: 5000,
            power_limit_pct: 200,
            temp_limit_c: Some(120),
            voltage_offset_mv: 150,
            fan_curve: FanCurveConfig::preset_aggressive(),
        };
        crazy.clamp_to(&caps);
        assert_eq!(crazy.core_offset_mhz, 250);
        assert_eq!(crazy.mem_offset_mhz, 1200);
        assert_eq!(crazy.power_limit_pct, 115);
        assert_eq!(crazy.temp_limit_c, Some(88));
        assert_eq!(crazy.voltage_offset_mv, 25);

        let store = GpuProfilesStore::default();
        let json = serde_json::to_string(&store).unwrap();
        let parsed: GpuProfilesStore = serde_json::from_str(&json).unwrap();
        assert_eq!(store, parsed);
    }
}
