use gg_opt_core::{
    DeclarativeTweak, DiffItem, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory, TweakMeta,
    TweakOp, TweakState,
};
use gg_opt_sysinfo::{GpuVendor, SystemContext};
use gg_opt_win32::display_edid::{
    calculate_cvt_rb2, calculate_qft_lvt, hot_restart_gpu_driver, read_active_monitors_edid,
    MonitorInfo,
};
use gg_opt_win32::registry::{self, RegHive, RegValue};
use std::path::Path;

const ALL_PROFILES: &[ProfileTier] = &[
    ProfileTier::Safe,
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const GAMER_PLUS_PROFILES: &[ProfileTier] = &[
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const EXTREME_ONLY_PROFILES: &[ProfileTier] = &[ProfileTier::Extreme];

const MONITOR_DATA_STORE_PATH: &str =
    r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers\MonitorDataStore";
const ICM_DISPLAY_PROFILE_PATH: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ICM\ProfileAssociations\Display\{4d36e96e-e325-11ce-bfc1-08002be10318}";

/// Triggers a native SetupAPI `DIF_PROPERTYCHANGE` hot-restart of present display adapters.
pub fn execute_gpu_hot_restart() -> gg_opt_win32::Result<usize> {
    hot_restart_gpu_driver()
}

pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        Box::new(MonitorOcEdidTweak),
        Box::new(QftLvtTweak),
        Box::new(VrrRangeAuditorTweak),
        Box::new(GpuHotRestartTweak),
        Box::new(dwm_mpo_hags_fso_tweak()),
        Box::new(PresentMonAuditorTweak),
        Box::new(NvidiaDrsPolicyTweak),
        Box::new(GpuPowerStateStabilizerTweak),
        Box::new(SrgbVibranceColorTweak),
        Box::new(DdcciOsdControlTweak),
        Box::new(shader_cache_cleaner_tweak()),
    ]
}

// ============================================================================
// #25 — Monitor Overclock & Safe EDID Override (CRU-Lite + 15s Watchdog)
// ============================================================================

struct MonitorOcEdidTweak;

impl Tweak for MonitorOcEdidTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_monitor_oc_edid",
            number: 25,
            name: "Monitor Overclock & Safe EDID Override (CRU-Lite + 15s Watchdog)",
            summary: "Inspects active display EDIDs and EDID_OVERRIDE keys; pairs with the Module 3 interactive CVT-RB2 calculator and 15-second auto-revert watchdog.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Extreme,
            profiles: EXTREME_ONLY_PROFILES,
            requires_reboot: false,
            warning: Some(
                "Out-of-range pixel clocks or reduced blanking timings can cause black screens or display corruption; always validate with the 15-second auto-revert watchdog.",
            ),
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let monitors = read_active_monitors_edid();
        if monitors.iter().any(|m| m.has_override) {
            TweakState::Applied
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let monitors = read_active_monitors_edid();
        let override_count = monitors.iter().filter(|m| m.has_override).count();
        let sample_rb2 = calculate_cvt_rb2(1920, 1080, 240.0);
        let mon_summary = if monitors.is_empty() {
            "No active monitor EDID entries found".to_string()
        } else {
            monitors
                .iter()
                .map(|m| {
                    format!(
                        "{} (edid={}, override={})",
                        m.monitor_id, m.has_edid, m.has_override
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        };

        vec![DiffItem {
            target: "EDID_OVERRIDE & CVT-RB2 OC Watchdog".into(),
            before: format!(
                "{} active monitor(s), {} EDID_OVERRIDE active [{}]",
                monitors.len(),
                override_count,
                mon_summary
            ),
            after: format!(
                "Configure custom refresh/timings in Module 3 UI (sample CVT-RB2 1080p@240Hz: {:.3} MHz, HTotal={}, VTotal={}) with 15s watchdog",
                sample_rb2.pixel_clock_mhz, sample_rb2.h_total, sample_rb2.v_total
            ),
            op: TweakOp::Note {
                text: "Use the Module 3 Monitor OC panel to compute CVT-RB2 timings, test with the 15s watchdog, and write HKLM\\...\\Device Parameters\\EDID_OVERRIDE.".into(),
            },
        }]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let monitors = read_active_monitors_edid();
        let overridden: Vec<MonitorInfo> =
            monitors.into_iter().filter(|m| m.has_override).collect();

        if overridden.is_empty() {
            return vec![DiffItem {
                target: "EDID_OVERRIDE".into(),
                before: "No EDID_OVERRIDE keys present".into(),
                after: "Stock monitor EDID".into(),
                op: TweakOp::Note {
                    text: "No active EDID_OVERRIDE registry keys detected to remove.".into(),
                },
            }];
        }

        overridden
            .into_iter()
            .map(|m| {
                let ovr_path = format!(r"{}\EDID_OVERRIDE", m.reg_device_params_path);
                DiffItem {
                    target: format!(r"HKLM\{ovr_path}"),
                    before: "Custom EDID_OVERRIDE present".into(),
                    after: "<deleted key>".into(),
                    op: TweakOp::RegDeleteKey {
                        hive: RegHive::Hklm,
                        path: ovr_path,
                    },
                }
            })
            .collect()
    }
}

// ============================================================================
// #26 — Quick Frame Transport (QFT) & Large Vertical Total Engine
// ============================================================================

struct QftLvtTweak;

fn read_override_dtd0_vblank(mon: &MonitorInfo) -> Option<u32> {
    if !mon.has_override {
        return None;
    }
    let ovr_path = format!(r"{}\EDID_OVERRIDE", mon.reg_device_params_path);
    match registry::read_value(RegHive::Hklm, &ovr_path, "0") {
        Ok(Some(RegValue::Binary(block))) if block.len() >= 72 => {
            let v_blank = (((block[61] as u32) & 0x0F) << 8) | (block[60] as u32);
            Some(v_blank)
        }
        _ => None,
    }
}

impl Tweak for QftLvtTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_qft_lvt",
            number: 26,
            name: "Quick Frame Transport (QFT) & Large Vertical Total Engine",
            summary: "Computes Large Vertical Total (LVT) QFT timings that preserve max pixel clock to cut sub-max Hz scanout latency and backlight strobe crosstalk.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Advanced,
            profiles: GAMER_PLUS_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let monitors = read_active_monitors_edid();
        if monitors
            .iter()
            .filter_map(read_override_dtd0_vblank)
            .any(|v_blank| v_blank >= 150)
        {
            TweakState::Applied
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let monitors = read_active_monitors_edid();
        let rb2_120 = calculate_cvt_rb2(1920, 1080, 120.0);
        let qft_120 = calculate_qft_lvt(1920, 1080, 240.0, 120.0);

        vec![DiffItem {
            target: "QFT Large Vertical Total Timing Engine".into(),
            before: format!(
                "{} monitor(s); standard 1080p@120Hz RB2 VBlank={} lines (VTotal={}, {:.3} MHz)",
                monitors.len(),
                rb2_120.v_blank,
                rb2_120.v_total,
                rb2_120.pixel_clock_mhz
            ),
            after: format!(
                "QFT 240Hz->120Hz LVT VBlank={} lines (VTotal={}, {:.3} MHz) via Module 3 interactive panel",
                qft_120.v_blank, qft_120.v_total, qft_120.pixel_clock_mhz
            ),
            op: TweakOp::Note {
                text: "Open the Module 3 QFT/LVT calculator to select your panel's native max Hz and target strobe/VRR Hz, then apply with 15s watchdog.".into(),
            },
        }]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![DiffItem {
            target: "QFT Large Vertical Total Timing Engine".into(),
            before: "QFT LVT interactive profile".into(),
            after: "Revert via Tool #25 (EDID_OVERRIDE removal) or Module 3 panel".into(),
            op: TweakOp::Note {
                text: "To remove a QFT EDID_OVERRIDE, revert Tool #25 and hot-restart the GPU driver with Tool #28.".into(),
            },
        }]
    }
}

// ============================================================================
// #27 — FreeSync / G-SYNC Compatible VRR Range Auditor
// ============================================================================

struct VrrRangeAuditorTweak;

#[derive(Debug, Clone, PartialEq, Eq)]
struct VrrBounds {
    range_limits_0xfd: Option<(u16, u16)>,
    freesync_vsdb_00001a: Option<(u8, u8)>,
}

fn parse_edid_vrr_bounds(edid: &[u8]) -> VrrBounds {
    let mut range_limits_0xfd = None;
    let mut freesync_vsdb_00001a = None;

    if edid.len() >= 128 {
        for slot in 0..4 {
            let off = 54 + slot * 18;
            let d = &edid[off..off + 18];
            if d[0] == 0x00 && d[1] == 0x00 && d[2] == 0x00 && d[3] == 0xFD {
                let offset_flags = d[4];
                let min_v_offset = if (offset_flags & 0x03) == 0x03 {
                    255u16
                } else {
                    0u16
                };
                let max_v_offset = if (offset_flags & 0x02) == 0x02 {
                    255u16
                } else {
                    0u16
                };
                let min_v = d[5] as u16 + min_v_offset;
                let max_v = d[6] as u16 + max_v_offset;
                range_limits_0xfd = Some((min_v, max_v));
                break;
            }
        }
    }

    if edid.len() >= 256 {
        for ext in edid[128..].chunks_exact(128) {
            if ext[0] != 0x02 {
                continue;
            }
            let dtd_start = (ext[2] as usize).min(127);
            let mut pos = 4usize;
            while pos < dtd_start {
                let header = ext[pos];
                let tag = (header >> 5) & 0x07;
                let len = (header & 0x1F) as usize;
                let block_end = pos + 1 + len;
                if block_end > dtd_start {
                    break;
                }
                if tag == 3 && len >= 6 {
                    let payload = &ext[pos + 1..block_end];
                    // CTA-861 AMD FreeSync VSDB IEEE OUI 00-00-1A (little-endian: 1A 00 00)
                    if payload[0] == 0x1A && payload[1] == 0x00 && payload[2] == 0x00 {
                        freesync_vsdb_00001a = Some((payload[4], payload[5]));
                        break;
                    }
                }
                pos = block_end;
            }
            if freesync_vsdb_00001a.is_some() {
                break;
            }
        }
    }

    VrrBounds {
        range_limits_0xfd,
        freesync_vsdb_00001a,
    }
}

fn format_vrr_audit_report(monitors: &[MonitorInfo]) -> String {
    if monitors.is_empty() {
        return "No active monitor EDID blocks found in HKLM\\SYSTEM\\CurrentControlSet\\Enum\\DISPLAY.".into();
    }
    monitors
        .iter()
        .map(|m| {
            let b = parse_edid_vrr_bounds(&m.base_edid);
            let fd_str = b
                .range_limits_0xfd
                .map(|(min_v, max_v)| format!("{min_v}-{max_v} Hz"))
                .unwrap_or_else(|| "none".into());
            let fs_str = b
                .freesync_vsdb_00001a
                .map(|(min_v, max_v)| format!("{min_v}-{max_v} Hz"))
                .unwrap_or_else(|| "none".into());
            format!(
                "{} ({}B EDID, override={}): Range0xFD={}, FreeSyncVSDB(00-00-1A)={}",
                m.monitor_id,
                m.base_edid.len(),
                m.has_override,
                fd_str,
                fs_str
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

impl Tweak for VrrRangeAuditorTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_vrr_range_editor",
            number: 27,
            name: "FreeSync / G-SYNC Compatible VRR Range Auditor",
            summary: "Audits monitor EDID blocks for DisplayPort Range Limits (0xFD) and CTA-861 AMD FreeSync VSDB (00-00-1A) VRR bounds.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Advanced,
            profiles: GAMER_PLUS_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let monitors = read_active_monitors_edid();
        let any_vrr = monitors.iter().any(|m| {
            let b = parse_edid_vrr_bounds(&m.base_edid);
            b.range_limits_0xfd.is_some() || b.freesync_vsdb_00001a.is_some()
        });
        if any_vrr {
            TweakState::Applied
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let monitors = read_active_monitors_edid();
        let report = format_vrr_audit_report(&monitors);

        vec![DiffItem {
            target: "EDID VRR Range Audit (0xFD & 00-00-1A)".into(),
            before: format!("{} active display EDID(s) inspected", monitors.len()),
            after: report.clone(),
            op: TweakOp::Note { text: report },
        }]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![DiffItem {
            target: "EDID VRR Range Audit".into(),
            before: "Diagnostic audit".into(),
            after: "No changes required".into(),
            op: TweakOp::Note {
                text: "VRR Range Auditor is non-destructive; any custom EDID_OVERRIDE is reverted via Tool #25.".into(),
            },
        }]
    }
}

// ============================================================================
// #28 — One-Click GPU Driver Hot-Restarter (SetupAPI Native)
// ============================================================================

struct GpuHotRestartTweak;

impl Tweak for GpuHotRestartTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_hot_restart_setupapi",
            number: 28,
            name: "One-Click GPU Driver Hot-Restarter (SetupAPI Native)",
            summary: "Uses native SetupAPI DIF_PROPERTYCHANGE (restart64.exe replacement) to cycle display adapters and reload EDID_OVERRIDE without rebooting.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if ctx.gpu_subkey.is_none() {
            TweakState::Unsupported("No active display adapter class subkey detected".into())
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let monitors = read_active_monitors_edid();
        let override_count = monitors.iter().filter(|m| m.has_override).count();
        let gpu_info = ctx
            .gpu_subkey
            .as_deref()
            .unwrap_or("<unknown display class subkey>");

        vec![DiffItem {
            target: "SetupAPI Display Class DIF_PROPERTYCHANGE".into(),
            before: format!(
                "{} ({}, {} monitor EDID_OVERRIDE active)",
                ctx.gpu_vendor.label(),
                gpu_info,
                override_count
            ),
            after: "Cycle DICS_DISABLE -> 500ms -> DICS_ENABLE via native SetupDiCallClassInstaller"
                .into(),
            op: TweakOp::Note {
                text: "Invoke native SetupAPI hot-restart from the Module 3 UI/CLI action to reload EDID_OVERRIDE and WDDM state without rebooting.".into(),
            },
        }]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![DiffItem {
            target: "SetupAPI Display Class DIF_PROPERTYCHANGE".into(),
            before: "On-demand hot-restart action".into(),
            after: "No persistent changes to revert".into(),
            op: TweakOp::Note {
                text: "Driver hot-restart performs no persistent registry edits.".into(),
            },
        }]
    }
}

// ============================================================================
// #29 — DWM / MPO Disable, HAGS, Global FSO & Flip Model Pipeline
// ============================================================================

fn dwm_mpo_hags_fso_tweak() -> DeclarativeTweak {
    DeclarativeTweak {
        meta: TweakMeta {
            id: "gpu_dwm_mpo_hags_fso",
            number: 29,
            name: "DWM / MPO Disable, HAGS, Global FSO & Flip Model Pipeline",
            summary: "Disables Multi-Plane Overlay (MPO) flicker/stutter, enables Hardware-Accelerated GPU Scheduling (HAGS), locks Fullscreen Optimizations, and enables DXGI Flip Model upgrades.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: true,
            warning: None,
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: r"SOFTWARE\Microsoft\Windows\Dwm",
                name: "OverlayTestMode",
                apply_value: RegValue::Dword(5),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
                name: "HwSchMode",
                apply_value: RegValue::Dword(2),
                revert_value: Some(RegValue::Dword(1)),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: r"System\GameConfigStore",
                name: "GameDVR_FSEBehaviorMode",
                apply_value: RegValue::Dword(2),
                revert_value: Some(RegValue::Dword(0)),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: r"System\GameConfigStore",
                name: "GameDVR_HonorUserFSEBehaviorMode",
                apply_value: RegValue::Dword(1),
                revert_value: Some(RegValue::Dword(0)),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: r"System\GameConfigStore",
                name: "GameDVR_DXGIHonorFSEWindowsCompatible",
                apply_value: RegValue::Dword(1),
                revert_value: Some(RegValue::Dword(0)),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: r"System\GameConfigStore",
                name: "GameDVR_Enabled",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(1)),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: r"Software\Microsoft\DirectX\UserGpuPreferences",
                name: "DirectXUserGlobalSettings",
                apply_value: RegValue::Sz(String::from("SwapEffectUpgradeEnable=1;")),
                revert_value: None,
            },
        ],
        guard: None,
    }
}

// ============================================================================
// #30 — Real-Time Presentation Mode & DWM Bypass Auditor (ETW)
// ============================================================================

struct PresentMonAuditorTweak;

struct FlipReadinessSnapshot {
    swap_effect_upgrade: bool,
    mpo_disabled: bool,
    fso_forced: bool,
    hags_enabled: bool,
}

impl FlipReadinessSnapshot {
    fn collect() -> Self {
        let swap_effect_upgrade = matches!(
            registry::read_value(
                RegHive::Hkcu,
                r"Software\Microsoft\DirectX\UserGpuPreferences",
                "DirectXUserGlobalSettings",
            ),
            Ok(Some(RegValue::Sz(s))) if s.contains("SwapEffectUpgradeEnable=1")
        );
        let mpo_disabled = matches!(
            registry::read_value(RegHive::Hklm, r"SOFTWARE\Microsoft\Windows\Dwm", "OverlayTestMode"),
            Ok(Some(RegValue::Dword(5)))
        );
        let fso_forced = matches!(
            registry::read_value(
                RegHive::Hkcu,
                r"System\GameConfigStore",
                "GameDVR_FSEBehaviorMode",
            ),
            Ok(Some(RegValue::Dword(2)))
        );
        let hags_enabled = matches!(
            registry::read_value(
                RegHive::Hklm,
                r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
                "HwSchMode",
            ),
            Ok(Some(RegValue::Dword(2)))
        );
        Self {
            swap_effect_upgrade,
            mpo_disabled,
            fso_forced,
            hags_enabled,
        }
    }

    fn score(&self) -> usize {
        [
            self.swap_effect_upgrade,
            self.mpo_disabled,
            self.fso_forced,
            self.hags_enabled,
        ]
        .into_iter()
        .filter(|&b| b)
        .count()
    }
}

impl Tweak for PresentMonAuditorTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_presentmon_auditor",
            number: 30,
            name: "Real-Time Presentation Mode & DWM Bypass Auditor (ETW)",
            summary: "Audits DXGI Flip Model readiness and explains Hardware: Independent Flip (DWM bypass) vs Composed: Flip presentation paths via ETW.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let snap = FlipReadinessSnapshot::collect();
        match snap.score() {
            4 => TweakState::Applied,
            0 => TweakState::NotApplied,
            _ => TweakState::Partial,
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let snap = FlipReadinessSnapshot::collect();
        let status = format!(
            "FlipModelUpgrade={}, MPO_Disabled={}, FSO_Mode2={}, HAGS={}",
            snap.swap_effect_upgrade, snap.mpo_disabled, snap.fso_forced, snap.hags_enabled
        );
        let target_mode = if snap.swap_effect_upgrade && snap.fso_forced {
            "Ready for Hardware: Independent Flip (DWM Bypass)"
        } else {
            "Risk of Composed: Flip (+1 frame DWM composition latency) — apply Tool #29"
        };

        vec![DiffItem {
            target: "DWM Bypass & Flip Model Readiness (ETW PresentMon)".into(),
            before: status,
            after: target_mode.into(),
            op: TweakOp::Note {
                text: format!(
                    "ETW Microsoft-Windows-DXGI/DxgKrnl Present auditing targets 'Hardware: Independent Flip' (direct scanout) over 'Composed: Flip'. Current state: {target_mode}."
                ),
            },
        }]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![DiffItem {
            target: "DWM Bypass & Flip Model Readiness Auditor".into(),
            before: "Read-only ETW / pipeline audit".into(),
            after: "No changes required".into(),
            op: TweakOp::Note {
                text: "Presentation Mode Auditor does not modify system state.".into(),
            },
        }]
    }
}

// ============================================================================
// #31 — NVIDIA Low-Latency & Shader Cache Driver Policy
// ============================================================================

struct NvidiaDrsPolicyTweak;

const NVIDIA_PREEMPTION_PATH_SUBKEY_KEYS: &[(&str, u32)] = &[
    ("DisablePreemption", 1),
    ("RmGpsPsEnablePerCpuCoreDpc", 1),
];

impl Tweak for NvidiaDrsPolicyTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_nvidia_drs_profile",
            number: 31,
            name: "NVIDIA Low-Latency & Shader Cache Driver Policy",
            summary: "Applies NVIDIA driver latency registry policies (DisablePreemption, RmGpsPsEnablePerCpuCoreDpc) and documents NVAPI DRS Ultra Low Latency & Unlimited Shader Cache.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: true,
            warning: None,
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        if ctx.gpu_vendor != GpuVendor::Nvidia {
            Some(format!(
                "Requires NVIDIA GPU (detected: {})",
                ctx.gpu_vendor.label()
            ))
        } else {
            None
        }
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if let Some(reason) = self.check_hardware_guard(ctx) {
            return TweakState::Unsupported(reason);
        }
        let Some(subkey) = &ctx.gpu_subkey else {
            return TweakState::NotApplied;
        };

        let mut matched = 0usize;
        for &(name, target) in NVIDIA_PREEMPTION_PATH_SUBKEY_KEYS {
            if matches!(
                registry::read_value(RegHive::Hklm, subkey, name),
                Ok(Some(RegValue::Dword(v))) if v == target
            ) {
                matched += 1;
            }
        }
        match matched {
            0 => TweakState::NotApplied,
            n if n == NVIDIA_PREEMPTION_PATH_SUBKEY_KEYS.len() => TweakState::Applied,
            _ => TweakState::Partial,
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        if ctx.gpu_vendor != GpuVendor::Nvidia {
            return vec![];
        }
        let mut items = Vec::new();
        if let Some(subkey) = &ctx.gpu_subkey {
            for &(name, target) in NVIDIA_PREEMPTION_PATH_SUBKEY_KEYS {
                let before = registry::read_value(RegHive::Hklm, subkey, name)
                    .ok()
                    .flatten()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "<unset>".into());
                items.push(DiffItem {
                    target: format!(r"HKLM\{subkey}\{name}"),
                    before,
                    after: RegValue::Dword(target).to_string(),
                    op: TweakOp::RegSet {
                        hive: RegHive::Hklm,
                        path: subkey.clone(),
                        name: name.to_string(),
                        value: RegValue::Dword(target),
                    },
                });
            }
        }
        items.push(DiffItem {
            target: "NVAPI DRS Global Profile Policy".into(),
            before: "Driver Default DRS".into(),
            after: "Low Latency Mode = Ultra, Shader Cache Size = Unlimited".into(),
            op: TweakOp::Note {
                text: "Verify in NVIDIA Control Panel / NVAPI DRS: Low Latency Mode = Ultra, Shader Cache Size = Unlimited, Power Management Mode = Prefer Maximum Performance.".into(),
            },
        });
        items
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        if ctx.gpu_vendor != GpuVendor::Nvidia {
            return vec![];
        }
        let mut items = Vec::new();
        if let Some(subkey) = &ctx.gpu_subkey {
            for &(name, _) in NVIDIA_PREEMPTION_PATH_SUBKEY_KEYS {
                let before = registry::read_value(RegHive::Hklm, subkey, name)
                    .ok()
                    .flatten()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "<unset>".into());
                items.push(DiffItem {
                    target: format!(r"HKLM\{subkey}\{name}"),
                    before,
                    after: "<deleted>".into(),
                    op: TweakOp::RegDeleteValue {
                        hive: RegHive::Hklm,
                        path: subkey.clone(),
                        name: name.to_string(),
                    },
                });
            }
        }
        items.push(DiffItem {
            target: "NVAPI DRS Global Profile Policy".into(),
            before: "Low Latency Ultra / Unlimited Cache".into(),
            after: "Driver Default DRS".into(),
            op: TweakOp::Note {
                text: "Restore NVIDIA Control Panel Global Settings to Driver Defaults if desired.".into(),
            },
        });
        items
    }
}

// ============================================================================
// #32 — GPU Power-State Stabilizer (NVIDIA P0 / AMD ULPS & Deep Sleep)
// ============================================================================

struct GpuPowerStateStabilizerTweak;

struct VendorRegRule {
    path: String,
    name: &'static str,
    apply_value: RegValue,
    revert_value: Option<RegValue>,
}

fn gpu_power_rules(ctx: &SystemContext) -> Vec<VendorRegRule> {
    let Some(subkey) = &ctx.gpu_subkey else {
        return vec![];
    };
    match ctx.gpu_vendor {
        GpuVendor::Nvidia => vec![
            VendorRegRule {
                path: subkey.clone(),
                name: "DisableDynamicPstate",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            VendorRegRule {
                path: subkey.clone(),
                name: "PowerMizerEnable",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(1)),
            },
        ],
        GpuVendor::Amd => vec![
            VendorRegRule {
                path: subkey.clone(),
                name: "EnableUlps",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(1)),
            },
            VendorRegRule {
                path: subkey.clone(),
                name: "PP_SclkDeepSleepDisable",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            VendorRegRule {
                path: format!(r"{subkey}\UMD"),
                name: "ShaderCache",
                apply_value: RegValue::Binary(vec![0x32, 0x00]),
                revert_value: Some(RegValue::Binary(vec![0x31, 0x00])),
            },
        ],
        GpuVendor::Intel | GpuVendor::Unknown => vec![],
    }
}

impl Tweak for GpuPowerStateStabilizerTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_power_state_stabilizer",
            number: 32,
            name: "GPU Power-State Stabilizer (NVIDIA P0 / AMD ULPS & Deep Sleep)",
            summary: "Prevents GPU clock down-throttling and micro-stutter by disabling dynamic P-state / PowerMizer on NVIDIA or ULPS / SCLK Deep Sleep and locking AMD UMD ShaderCache.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Advanced,
            profiles: GAMER_PLUS_PROFILES,
            requires_reboot: true,
            warning: Some(
                "Locking GPU P0 power states or disabling ULPS and SCLK Deep Sleep increases idle power draw and GPU temperatures.",
            ),
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        if ctx.gpu_vendor != GpuVendor::Nvidia && ctx.gpu_vendor != GpuVendor::Amd {
            return Some(format!(
                "Requires NVIDIA or AMD GPU (detected: {})",
                ctx.gpu_vendor.label()
            ));
        }
        if ctx.gpu_subkey.is_none() {
            return Some("Primary GPU registry class subkey not found".into());
        }
        None
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if let Some(reason) = self.check_hardware_guard(ctx) {
            return TweakState::Unsupported(reason);
        }
        let rules = gpu_power_rules(ctx);
        if rules.is_empty() {
            return TweakState::NotApplied;
        }
        let mut matched = 0usize;
        for rule in &rules {
            if let Ok(Some(cur)) = registry::read_value(RegHive::Hklm, &rule.path, rule.name) {
                if cur == rule.apply_value {
                    matched += 1;
                }
            }
        }
        if matched == rules.len() {
            TweakState::Applied
        } else if matched == 0 {
            TweakState::NotApplied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        gpu_power_rules(ctx)
            .into_iter()
            .map(|rule| {
                let before = registry::read_value(RegHive::Hklm, &rule.path, rule.name)
                    .ok()
                    .flatten()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "<unset>".into());
                DiffItem {
                    target: format!(r"HKLM\{}\{}", rule.path, rule.name),
                    before,
                    after: rule.apply_value.to_string(),
                    op: TweakOp::RegSet {
                        hive: RegHive::Hklm,
                        path: rule.path,
                        name: rule.name.to_string(),
                        value: rule.apply_value,
                    },
                }
            })
            .collect()
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        gpu_power_rules(ctx)
            .into_iter()
            .map(|rule| {
                let before = registry::read_value(RegHive::Hklm, &rule.path, rule.name)
                    .ok()
                    .flatten()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "<unset>".into());
                match rule.revert_value {
                    Some(rv) => DiffItem {
                        target: format!(r"HKLM\{}\{}", rule.path, rule.name),
                        before,
                        after: rv.to_string(),
                        op: TweakOp::RegSet {
                            hive: RegHive::Hklm,
                            path: rule.path,
                            name: rule.name.to_string(),
                            value: rv,
                        },
                    },
                    None => DiffItem {
                        target: format!(r"HKLM\{}\{}", rule.path, rule.name),
                        before,
                        after: "<deleted>".into(),
                        op: TweakOp::RegDeleteValue {
                            hive: RegHive::Hklm,
                            path: rule.path,
                            name: rule.name.to_string(),
                        },
                    },
                }
            })
            .collect()
    }
}

// ============================================================================
// #33 — Hardware Color Management & sRGB / Vibrance Ready
// ============================================================================

struct SrgbVibranceColorTweak;

impl SrgbVibranceColorTweak {
    fn monitor_datastore_paths() -> Vec<String> {
        registry::enum_subkeys(RegHive::Hklm, MONITOR_DATA_STORE_PATH)
            .unwrap_or_default()
            .into_iter()
            .map(|sub| format!(r"{MONITOR_DATA_STORE_PATH}\{sub}"))
            .collect()
    }
}

impl Tweak for SrgbVibranceColorTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_srgb_vibrance_color",
            number: 33,
            name: "Hardware Color Management & sRGB / Vibrance Ready",
            summary: "Disables Windows Auto Color Management (ACM) clamp in MonitorDataStore and enables per-user ICM associations for accurate sRGB and GPU Digital Vibrance.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let mut total = 1usize;
        let mut matched = 0usize;

        if matches!(
            registry::read_value(RegHive::Hklm, ICM_DISPLAY_PROFILE_PATH, "UsePerUserProfiles"),
            Ok(Some(RegValue::Dword(1)))
        ) {
            matched += 1;
        }

        for path in Self::monitor_datastore_paths() {
            total += 1;
            if matches!(
                registry::read_value(RegHive::Hklm, &path, "AutoColorManagement"),
                Ok(Some(RegValue::Dword(0)))
            ) {
                matched += 1;
            }
        }

        if matched == total {
            TweakState::Applied
        } else if matched == 0 {
            TweakState::NotApplied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::new();

        let icm_before =
            registry::read_value(RegHive::Hklm, ICM_DISPLAY_PROFILE_PATH, "UsePerUserProfiles")
                .ok()
                .flatten()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "<unset>".into());
        items.push(DiffItem {
            target: format!(r"HKLM\{ICM_DISPLAY_PROFILE_PATH}\UsePerUserProfiles"),
            before: icm_before,
            after: RegValue::Dword(1).to_string(),
            op: TweakOp::RegSet {
                hive: RegHive::Hklm,
                path: ICM_DISPLAY_PROFILE_PATH.to_string(),
                name: "UsePerUserProfiles".to_string(),
                value: RegValue::Dword(1),
            },
        });

        for path in Self::monitor_datastore_paths() {
            let before = registry::read_value(RegHive::Hklm, &path, "AutoColorManagement")
                .ok()
                .flatten()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "<unset>".into());
            items.push(DiffItem {
                target: format!(r"HKLM\{path}\AutoColorManagement"),
                before,
                after: RegValue::Dword(0).to_string(),
                op: TweakOp::RegSet {
                    hive: RegHive::Hklm,
                    path,
                    name: "AutoColorManagement".to_string(),
                    value: RegValue::Dword(0),
                },
            });
        }

        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::new();

        let icm_before =
            registry::read_value(RegHive::Hklm, ICM_DISPLAY_PROFILE_PATH, "UsePerUserProfiles")
                .ok()
                .flatten()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "<unset>".into());
        items.push(DiffItem {
            target: format!(r"HKLM\{ICM_DISPLAY_PROFILE_PATH}\UsePerUserProfiles"),
            before: icm_before,
            after: "<deleted>".into(),
            op: TweakOp::RegDeleteValue {
                hive: RegHive::Hklm,
                path: ICM_DISPLAY_PROFILE_PATH.to_string(),
                name: "UsePerUserProfiles".to_string(),
            },
        });

        for path in Self::monitor_datastore_paths() {
            let before = registry::read_value(RegHive::Hklm, &path, "AutoColorManagement")
                .ok()
                .flatten()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "<unset>".into());
            items.push(DiffItem {
                target: format!(r"HKLM\{path}\AutoColorManagement"),
                before,
                after: "<deleted>".into(),
                op: TweakOp::RegDeleteValue {
                    hive: RegHive::Hklm,
                    path,
                    name: "AutoColorManagement".to_string(),
                },
            });
        }

        items
    }
}

// ============================================================================
// #34 — DDC/CI Hardware Monitor Control & Strobe/Overdrive Automator
// ============================================================================

struct DdcciOsdControlTweak;

impl DdcciOsdControlTweak {
    fn dxva2_present() -> bool {
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        Path::new(&sys_root).join("System32").join("dxva2.dll").exists()
    }
}

impl Tweak for DdcciOsdControlTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "gpu_ddcci_osd_control",
            number: 34,
            name: "DDC/CI Hardware Monitor Control & Strobe/Overdrive Automator",
            summary: "Verifies dxva2.dll DDC/CI VCP readiness for hardware brightness, overdrive, and backlight strobe control via monitor OSD automation.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let monitors = read_active_monitors_edid();
        if Self::dxva2_present() && !monitors.is_empty() {
            TweakState::Applied
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let monitors = read_active_monitors_edid();
        let dxva2 = Self::dxva2_present();
        let ids = if monitors.is_empty() {
            "none".to_string()
        } else {
            monitors
                .iter()
                .map(|m| m.monitor_id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };

        vec![DiffItem {
            target: "DDC/CI VCP Interface (dxva2.dll)".into(),
            before: format!("dxva2.dll={dxva2}, {} active monitor(s) [{ids}]", monitors.len()),
            after: "Ready for VCP 0x10 (Brightness), 0x12 (Contrast), Overdrive & Strobe presets"
                .into(),
            op: TweakOp::Note {
                text: "Ensure DDC/CI is enabled in your monitor's physical OSD menu; use the Module 3 DDC/CI panel to send dxva2.dll SetVCPFeature commands.".into(),
            },
        }]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![DiffItem {
            target: "DDC/CI VCP Interface (dxva2.dll)".into(),
            before: "Live hardware VCP control".into(),
            after: "No persistent OS edits".into(),
            op: TweakOp::Note {
                text: "DDC/CI monitor settings reside in monitor NVRAM and can be reset directly from the monitor OSD.".into(),
            },
        }]
    }
}

// ============================================================================
// #35 — DirectX / NVIDIA / AMD / Vulkan Shader Cache Cleaner
// ============================================================================

fn shader_cache_cleaner_tweak() -> DeclarativeTweak {
    DeclarativeTweak {
        meta: TweakMeta {
            id: "gpu_shader_cache_cleaner",
            number: 35,
            name: "DirectX / NVIDIA / AMD / Vulkan Shader Cache Cleaner",
            summary: "Safely purges DirectX, NVIDIA DXCache/GLCache, and AMD DxCache shader caches to eliminate post-driver-update shader compilation stutter.",
            category: TweakCategory::GpuDisplay,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: false,
            warning: None,
        },
        rules: vec![Rule::Command {
            program: "powershell.exe",
            apply_args: &[
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                "foreach ($d in @(\"$env:LOCALAPPDATA\\D3DSCache\", \"$env:LOCALAPPDATA\\NVIDIA\\DXCache\", \"$env:LOCALAPPDATA\\NVIDIA\\GLCache\", \"$env:LOCALAPPDATA\\AMD\\DxCache\")) { if (Test-Path $d) { Get-ChildItem -Path $d -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue } }",
            ],
            revert_args: None,
            description: "Purge D3DSCache, NVIDIA DXCache/GLCache, and AMD DxCache",
        }],
        guard: None,
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn mock_ctx(vendor: GpuVendor, subkey: Option<&str>) -> SystemContext {
        SystemContext {
            os_build: 22631,
            display_version: "23H2".into(),
            is_win11: true,
            total_ram_gb: 32,
            cpu_logical_cores: 16,
            is_laptop: false,
            has_nvme: true,
            gpu_vendor: vendor,
            gpu_subkey: subkey.map(String::from),
            is_admin: true,
            cpu_name: "Test CPU".into(),
        }
    }

    #[test]
    fn module3_catalog_has_11_unique_tweaks_25_to_35() {
        let list = tweaks();
        assert_eq!(list.len(), 11, "Module 3 must have exactly 11 tweaks");

        let mut ids = HashSet::new();
        let mut nums = Vec::new();
        for t in &list {
            let m = t.meta();
            assert_eq!(m.category, TweakCategory::GpuDisplay);
            assert!(ids.insert(m.id), "Duplicate tweak id: {}", m.id);
            nums.push(m.number);
        }
        nums.sort_unstable();
        assert_eq!(nums, (25..=35).collect::<Vec<u16>>());
    }

    #[test]
    fn vrr_parser_extracts_0xfd_and_freesync_vsdb() {
        let mut edid = vec![0u8; 256];
        // Slot 0 (offset 54): Display Range Limits 0xFD, 48-240 Hz
        edid[54..58].copy_from_slice(&[0x00, 0x00, 0x00, 0xFD]);
        edid[58] = 0x00; // no +255 offset
        edid[59] = 48;
        edid[60] = 240;

        // Extension block 1 (offset 128): CTA-861 with AMD FreeSync VSDB (00-00-1A)
        edid[128] = 0x02; // CTA-861
        edid[129] = 0x03; // Rev 3
        edid[130] = 11; // DTDs start at byte 11 (data blocks 4..11)
        edid[132] = (3 << 5) | 6; // Vendor-specific block, length 6
        edid[133..136].copy_from_slice(&[0x1A, 0x00, 0x00]); // IEEE OUI 00-00-1A
        edid[136] = 0x01; // Version 1
        edid[137] = 48; // Min Hz
        edid[138] = 240; // Max Hz

        let bounds = parse_edid_vrr_bounds(&edid);
        assert_eq!(bounds.range_limits_0xfd, Some((48, 240)));
        assert_eq!(bounds.freesync_vsdb_00001a, Some((48, 240)));
    }

    #[test]
    fn vendor_guards_and_power_plans_match_gpu_vendor() {
        let nv_ctx = mock_ctx(
            GpuVendor::Nvidia,
            Some(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000"),
        );
        let amd_ctx = mock_ctx(
            GpuVendor::Amd,
            Some(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0001"),
        );
        let intel_ctx = mock_ctx(GpuVendor::Intel, None);

        let drs = NvidiaDrsPolicyTweak;
        assert!(drs.check_hardware_guard(&nv_ctx).is_none());
        assert!(drs.check_hardware_guard(&amd_ctx).is_some());

        let pwr = GpuPowerStateStabilizerTweak;
        assert!(pwr.check_hardware_guard(&nv_ctx).is_none());
        assert!(pwr.check_hardware_guard(&amd_ctx).is_none());
        assert!(pwr.check_hardware_guard(&intel_ctx).is_some());

        assert_eq!(pwr.plan_apply(&nv_ctx).len(), 2);
        assert_eq!(pwr.plan_apply(&amd_ctx).len(), 3);
        assert_eq!(pwr.plan_revert(&nv_ctx).len(), 2);
        assert_eq!(pwr.plan_revert(&amd_ctx).len(), 3);
    }
}
