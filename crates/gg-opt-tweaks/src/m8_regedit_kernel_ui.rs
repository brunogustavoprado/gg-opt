use gg_opt_core::{
    DeclarativeTweak, DiffItem, GuardFn, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory,
    TweakMeta, TweakOp, TweakState,
};
use gg_opt_sysinfo::{GpuVendor, SystemContext};
use gg_opt_win32::registry::{self, RegHive, RegValue};

const PROFILES_ALL: &[ProfileTier] = &[
    ProfileTier::Safe,
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const PROFILES_ADVANCED: &[ProfileTier] = &[
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const CONTROL_PATH: &str = r"SYSTEM\CurrentControlSet\Control";
const KERNEL_SESSION_PATH: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel";
const POWER_SESSION_PATH: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Power";
const POWER_THROTTLING_PATH: &str = r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling";
const CRASH_CONTROL_PATH: &str = r"SYSTEM\CurrentControlSet\Control\CrashControl";
const DESKTOP_PATH: &str = r"Control Panel\Desktop";
const WINDOW_METRICS_PATH: &str = r"Control Panel\Desktop\WindowMetrics";
const VISUAL_FX_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects";
const EXPLORER_ADVANCED_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const STICKY_KEYS_PATH: &str = r"Control Panel\Accessibility\StickyKeys";
const KEYBOARD_RESPONSE_PATH: &str = r"Control Panel\Accessibility\Keyboard Response";
const TOGGLE_KEYS_PATH: &str = r"Control Panel\Accessibility\ToggleKeys";
const MOUSE_KEYS_PATH: &str = r"Control Panel\Accessibility\MouseKeys";
const GRAPHICS_DRIVERS_PATH: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
const GRAPHICS_POWER_PATH: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers\Power";
const DWM_PATH: &str = r"SOFTWARE\Microsoft\Windows\Dwm";
const NVLDDMKM_NVTWEAK_PATH: &str =
    r"SYSTEM\CurrentControlSet\Services\nvlddmkm\Global\NVTweak";

const IFEO_DEBUGGER_STUB: &str = r"%windir%\System32\systray.exe";
const IFEO_PATHS: &[&str] = &[
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\CompatTelRunner.exe",
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\DeviceCensus.exe",
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\WerFault.exe",
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\wermgr.exe",
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\MicrosoftEdgeUpdate.exe",
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\GoogleCrashHandler.exe",
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\AdobeARM.exe",
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\CCXProcess.exe",
];

/// Returns all Module 8 (Regedit Kernel & UI) tweaks (#57 through #68).
pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        Box::new(SvchostConsolidationTweak),
        tweak_58_kernel_timers_deep(),
        tweak_59_power_throttling_crashdump(),
        tweak_60_ui_instant_response(),
        tweak_61_visual_fx_best_perf(),
        tweak_62_accessibility_hooks_off(),
        tweak_63_win11_24h2_mpo_kernel(),
        tweak_64_gpu_tdr_iommu_miracast(),
        tweak_65_dxgkrnl_power_latency(),
        Box::new(NvidiaHdcpDpcTweak),
        Box::new(AmdStutterDelagUmdTweak),
        tweak_68_ifeo_bloat_shield(),
    ]
}

/// Computes `SvcHostSplitThresholdInKB` in kilobytes from physical RAM (minimum 4 GB).
pub fn compute_svchost_threshold_kb(total_ram_gb: u64) -> u32 {
    (total_ram_gb.clamp(4, u32::MAX as u64) as u32).saturating_mul(1024 * 1024)
}

fn guard_laptop_battery(ctx: &SystemContext) -> Option<String> {
    if ctx.is_laptop {
        Some(
            "Laptop battery detected: disabling timer coalescing or power throttling increases idle wakeups and reduces battery runtime."
                .to_string(),
        )
    } else {
        None
    }
}

struct OwnedRegRule {
    hive: RegHive,
    path: String,
    name: &'static str,
    apply_value: RegValue,
    revert_value: Option<RegValue>,
}

fn read_display(hive: RegHive, path: &str, name: &str) -> String {
    registry::read_value(hive, path, name)
        .ok()
        .flatten()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "<unset>".into())
}

fn detect_owned_rules(rules: &[OwnedRegRule]) -> TweakState {
    if rules.is_empty() {
        return TweakState::NotApplied;
    }
    let mut matched = 0usize;
    for rule in rules {
        if let Ok(Some(cur)) = registry::read_value(rule.hive, &rule.path, rule.name) {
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

fn plan_apply_owned_rules(rules: Vec<OwnedRegRule>) -> Vec<DiffItem> {
    rules
        .into_iter()
        .map(|rule| {
            let before = read_display(rule.hive, &rule.path, rule.name);
            DiffItem {
                target: format!(r"{}\{}\{}", rule.hive, rule.path, rule.name),
                before,
                after: rule.apply_value.to_string(),
                op: TweakOp::RegSet {
                    hive: rule.hive,
                    path: rule.path,
                    name: rule.name.to_string(),
                    value: rule.apply_value,
                },
            }
        })
        .collect()
}

fn plan_revert_owned_rules(rules: Vec<OwnedRegRule>) -> Vec<DiffItem> {
    rules
        .into_iter()
        .map(|rule| {
            let before = read_display(rule.hive, &rule.path, rule.name);
            match rule.revert_value {
                Some(rv) => DiffItem {
                    target: format!(r"{}\{}\{}", rule.hive, rule.path, rule.name),
                    before,
                    after: rv.to_string(),
                    op: TweakOp::RegSet {
                        hive: rule.hive,
                        path: rule.path,
                        name: rule.name.to_string(),
                        value: rv,
                    },
                },
                None => DiffItem {
                    target: format!(r"{}\{}\{}", rule.hive, rule.path, rule.name),
                    before,
                    after: "<deleted>".into(),
                    op: TweakOp::RegDeleteValue {
                        hive: rule.hive,
                        path: rule.path,
                        name: rule.name.to_string(),
                    },
                },
            }
        })
        .collect()
}

// ============================================================================
// #57 — Dynamic SvcHost Consolidation (SvcHostSplitThresholdInKB)
// ============================================================================

struct SvchostConsolidationTweak;

impl SvchostConsolidationTweak {
    fn rules(&self, ctx: &SystemContext) -> Vec<OwnedRegRule> {
        let threshold_kb = compute_svchost_threshold_kb(ctx.total_ram_gb);
        vec![OwnedRegRule {
            hive: RegHive::Hklm,
            path: CONTROL_PATH.to_string(),
            name: "SvcHostSplitThresholdInKB",
            apply_value: RegValue::Dword(threshold_kb),
            revert_value: Some(RegValue::Dword(3_670_016)),
        }]
    }
}

impl Tweak for SvchostConsolidationTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "reg_svchost_consolidation",
            number: 57,
            name: "Dynamic SvcHost Consolidation (SvcHostSplitThresholdInKB)",
            summary: "Sets SvcHostSplitThresholdInKB dynamically from installed RAM to consolidate split svchost.exe service groups and cut process/handle overhead.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_ADVANCED,
            requires_reboot: true,
            warning: Some(
                "Consolidating svchost.exe services reduces service crash isolation; a single failing service can affect sibling services sharing the same host process.",
            ),
        }
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        detect_owned_rules(&self.rules(ctx))
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        plan_apply_owned_rules(self.rules(ctx))
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        plan_revert_owned_rules(self.rules(ctx))
    }
}

// ============================================================================
// #58 — Deep Kernel Timers & Coalescing Disable
// ============================================================================

fn tweak_58_kernel_timers_deep() -> Box<dyn Tweak> {
    let guard: GuardFn = guard_laptop_battery;
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_kernel_timers_deep",
            number: 58,
            name: "Deep Kernel Timers & Coalescing Disable",
            summary: "Distributes kernel timers across cores, minimizes timer expiration serialization, and disables background timer coalescing.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_ADVANCED,
            requires_reboot: true,
            warning: Some(
                "Disabling timer coalescing increases periodic CPU wakeups and reduces battery runtime on laptops.",
            ),
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: KERNEL_SESSION_PATH,
                name: "DistributeTimers",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: KERNEL_SESSION_PATH,
                name: "SerializeTimerExpiration",
                apply_value: RegValue::Dword(2),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: POWER_SESSION_PATH,
                name: "CoalescingTimerInterval",
                apply_value: RegValue::Dword(0),
                revert_value: None,
            },
        ],
        guard: Some(guard),
    })
}

// ============================================================================
// #59 — Power Throttling Off & CrashDump Disable
// ============================================================================

fn tweak_59_power_throttling_crashdump() -> Box<dyn Tweak> {
    let guard: GuardFn = guard_laptop_battery;
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_power_throttling_crashdump",
            number: 59,
            name: "Power Throttling Off & Kernel CrashDump Disable",
            summary: "Disables Windows Power Throttling (EcoQoS frequency throttling) and disables kernel crash dump writes (CrashDumpEnabled=0).",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: true,
            warning: Some(
                "Prevents EcoQoS power throttling (higher battery draw on laptops) and disables automatic kernel memory dumps on BSOD.",
            ),
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: POWER_THROTTLING_PATH,
                name: "PowerThrottlingOff",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: CRASH_CONTROL_PATH,
                name: "CrashDumpEnabled",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(7)),
            },
        ],
        guard: Some(guard),
    })
}

// ============================================================================
// #60 — Instant UI & Shutdown/Hook Timeout Responsiveness
// ============================================================================

fn tweak_60_ui_instant_response() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_ui_instant_response",
            number: 60,
            name: "Instant UI & Shutdown Timeout Responsiveness",
            summary: "Sets MenuShowDelay=0, reduces hung-app and service shutdown wait timeouts, enables AutoEndTasks, and caps LowLevelHooksTimeout to 1000ms.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: DESKTOP_PATH,
                name: "MenuShowDelay",
                apply_value: RegValue::Sz("0".to_string()),
                revert_value: Some(RegValue::Sz("400".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: DESKTOP_PATH,
                name: "HungAppTimeout",
                apply_value: RegValue::Sz("1000".to_string()),
                revert_value: Some(RegValue::Sz("5000".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: DESKTOP_PATH,
                name: "WaitToKillAppTimeout",
                apply_value: RegValue::Sz("2000".to_string()),
                revert_value: Some(RegValue::Sz("20000".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: DESKTOP_PATH,
                name: "AutoEndTasks",
                apply_value: RegValue::Sz("1".to_string()),
                revert_value: Some(RegValue::Sz("0".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: DESKTOP_PATH,
                name: "LowLevelHooksTimeout",
                apply_value: RegValue::Dword(1000),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: CONTROL_PATH,
                name: "WaitToKillServiceTimeout",
                apply_value: RegValue::Sz("2000".to_string()),
                revert_value: Some(RegValue::Sz("5000".to_string())),
            },
        ],
        guard: None,
    })
}

// ============================================================================
// #61 — Visual Effects Best Performance (Zero Shell Animations)
// ============================================================================

fn tweak_61_visual_fx_best_perf() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_visual_fx_best_perf",
            number: 61,
            name: "Visual Effects Best Performance (Zero Shell Animations)",
            summary: "Applies 'Adjust for best performance' VisualFXSetting=2, updates UserPreferencesMask, and disables window drag contents, minimize animations, and taskbar animations.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: VISUAL_FX_PATH,
                name: "VisualFXSetting",
                apply_value: RegValue::Dword(2),
                revert_value: Some(RegValue::Dword(0)),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: DESKTOP_PATH,
                name: "UserPreferencesMask",
                apply_value: RegValue::Binary(vec![0x90, 0x12, 0x03, 0x80, 0x10, 0x00, 0x00, 0x00]),
                revert_value: Some(RegValue::Binary(vec![
                    0x9E, 0x1E, 0x07, 0x80, 0x12, 0x00, 0x00, 0x00,
                ])),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: DESKTOP_PATH,
                name: "DragFullWindows",
                apply_value: RegValue::Sz("0".to_string()),
                revert_value: Some(RegValue::Sz("1".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: WINDOW_METRICS_PATH,
                name: "MinAnimate",
                apply_value: RegValue::Sz("0".to_string()),
                revert_value: Some(RegValue::Sz("1".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: EXPLORER_ADVANCED_PATH,
                name: "TaskbarAnimations",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(1)),
            },
        ],
        guard: None,
    })
}

// ============================================================================
// #62 — Disable Accessibility Keyboard & Mouse Hook Triggers
// ============================================================================

fn tweak_62_accessibility_hooks_off() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_accessibility_hooks_off",
            number: 62,
            name: "Disable Accessibility Hotkey & Hook Triggers",
            summary: "Disables StickyKeys, FilterKeys (Keyboard Response), ToggleKeys, and MouseKeys hotkey popups to prevent mid-game focus loss.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: STICKY_KEYS_PATH,
                name: "Flags",
                apply_value: RegValue::Sz("506".to_string()),
                revert_value: Some(RegValue::Sz("510".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: KEYBOARD_RESPONSE_PATH,
                name: "Flags",
                apply_value: RegValue::Sz("122".to_string()),
                revert_value: Some(RegValue::Sz("126".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: TOGGLE_KEYS_PATH,
                name: "Flags",
                apply_value: RegValue::Sz("50".to_string()),
                revert_value: Some(RegValue::Sz("58".to_string())),
            },
            Rule::Reg {
                hive: RegHive::Hkcu,
                path: MOUSE_KEYS_PATH,
                name: "Flags",
                apply_value: RegValue::Sz("58".to_string()),
                revert_value: Some(RegValue::Sz("62".to_string())),
            },
        ],
        guard: None,
    })
}

// ============================================================================
// #63 — Win11 24H2 MPO & Kernel Overlay Mitigation
// ============================================================================

fn tweak_63_win11_24h2_mpo_kernel() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_win11_24h2_mpo_kernel",
            number: 63,
            name: "Win11 24H2 MPO & DWM Overlay Mitigation",
            summary: "Sets GraphicsDrivers\\DisableOverlays=1 and Dwm\\OverlayMinFPS=0 to bypass Multi-Plane Overlay (MPO) flicker, black-screen alt-tabbing, and compositor stalls.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: true,
            warning: None,
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: GRAPHICS_DRIVERS_PATH,
                name: "DisableOverlays",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: DWM_PATH,
                name: "OverlayMinFPS",
                apply_value: RegValue::Dword(0),
                revert_value: None,
            },
        ],
        guard: None,
    })
}

// ============================================================================
// #64 — GPU TDR Thresholds, Contiguous IOMMU & Miracast Off
// ============================================================================

fn tweak_64_gpu_tdr_iommu_miracast() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_gpu_tdr_iommu_miracast",
            number: 64,
            name: "GPU TDR Tolerance, Contiguous IOMMU & Miracast Off",
            summary: "Raises GPU TDR timeouts (TdrDelay=8, TdrDdiDelay=10), enables DpiMapIommuContiguous=1, and disables Miracast wireless display projection.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_ADVANCED,
            requires_reboot: true,
            warning: Some(
                "Disabling PlatformSupportMiracast turns off Miracast wireless display projection, and higher TDR delays wait longer before resetting a hung GPU.",
            ),
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: GRAPHICS_DRIVERS_PATH,
                name: "TdrDelay",
                apply_value: RegValue::Dword(8),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: GRAPHICS_DRIVERS_PATH,
                name: "TdrDdiDelay",
                apply_value: RegValue::Dword(10),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: GRAPHICS_DRIVERS_PATH,
                name: "DpiMapIommuContiguous",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: GRAPHICS_DRIVERS_PATH,
                name: "PlatformSupportMiracast",
                apply_value: RegValue::Dword(0),
                revert_value: None,
            },
        ],
        guard: None,
    })
}

// ============================================================================
// #65 — DxgKrnl Power & Display Transition Latency
// ============================================================================

fn tweak_65_dxgkrnl_power_latency() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_dxgkrnl_power_latency",
            number: 65,
            name: "DxgKrnl Power & Display Transition Latency",
            summary: "Minimizes DxgKrnl display power-state transition tolerances (MonitorLatencyTolerance, MonitorRefreshLatencyTolerance, TransitionLatency = 1).",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: true,
            warning: None,
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: GRAPHICS_POWER_PATH,
                name: "MonitorLatencyTolerance",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: GRAPHICS_POWER_PATH,
                name: "MonitorRefreshLatencyTolerance",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: GRAPHICS_POWER_PATH,
                name: "TransitionLatency",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
        ],
        guard: None,
    })
}

// ============================================================================
// #66 — NVIDIA Per-Core DPC & HDCP Disable
// ============================================================================

struct NvidiaHdcpDpcTweak;

impl NvidiaHdcpDpcTweak {
    fn rules(&self, ctx: &SystemContext) -> Vec<OwnedRegRule> {
        let Some(subkey) = &ctx.gpu_subkey else {
            return vec![];
        };
        if ctx.gpu_vendor != GpuVendor::Nvidia {
            return vec![];
        }
        vec![
            OwnedRegRule {
                hive: RegHive::Hklm,
                path: NVLDDMKM_NVTWEAK_PATH.to_string(),
                name: "RmGpsPsEnablePerCpuCoreDpc",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            OwnedRegRule {
                hive: RegHive::Hklm,
                path: subkey.clone(),
                name: "RMHdcpKeyglobZero",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
        ]
    }
}

impl Tweak for NvidiaHdcpDpcTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "reg_nvidia_hdcp_dpc",
            number: 66,
            name: "NVIDIA Per-Core DPC & HDCP Disable",
            summary: "Enables per-CPU-core DPC routing in nvlddmkm (RmGpsPsEnablePerCpuCoreDpc=1) and disables NVIDIA HDCP negotiation (RMHdcpKeyglobZero=1).",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_ADVANCED,
            requires_reboot: true,
            warning: Some(
                "Disabling HDCP (RMHdcpKeyglobZero=1) breaks Netflix 4K, Prime Video HD/4K, and other protected DRM video streaming playback!",
            ),
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        if ctx.gpu_vendor != GpuVendor::Nvidia {
            return Some(format!(
                "Requires NVIDIA GPU (detected: {})",
                ctx.gpu_vendor.label()
            ));
        }
        if ctx.gpu_subkey.is_none() {
            return Some("Primary NVIDIA GPU registry class subkey not found".to_string());
        }
        None
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if let Some(reason) = self.check_hardware_guard(ctx) {
            return TweakState::Unsupported(reason);
        }
        detect_owned_rules(&self.rules(ctx))
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        if self.check_hardware_guard(ctx).is_some() {
            return vec![];
        }
        plan_apply_owned_rules(self.rules(ctx))
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        if self.check_hardware_guard(ctx).is_some() {
            return vec![];
        }
        plan_revert_owned_rules(self.rules(ctx))
    }
}

// ============================================================================
// #67 — AMD StutterMode, DeLag, LargePage & UMD FlipQueueSize
// ============================================================================

struct AmdStutterDelagUmdTweak;

impl AmdStutterDelagUmdTweak {
    fn rules(&self, ctx: &SystemContext) -> Vec<OwnedRegRule> {
        let Some(subkey) = &ctx.gpu_subkey else {
            return vec![];
        };
        if ctx.gpu_vendor != GpuVendor::Amd {
            return vec![];
        }
        let umd_subkey = format!(r"{subkey}\UMD");
        vec![
            OwnedRegRule {
                hive: RegHive::Hklm,
                path: subkey.clone(),
                name: "StutterMode",
                apply_value: RegValue::Dword(0),
                revert_value: None,
            },
            OwnedRegRule {
                hive: RegHive::Hklm,
                path: subkey.clone(),
                name: "KMD_DeLagEnabled",
                apply_value: RegValue::Dword(1),
                revert_value: None,
            },
            OwnedRegRule {
                hive: RegHive::Hklm,
                path: subkey.clone(),
                name: "KMD_EnableInternalLargePage",
                apply_value: RegValue::Dword(2),
                revert_value: None,
            },
            OwnedRegRule {
                hive: RegHive::Hklm,
                path: umd_subkey.clone(),
                name: "FlipQueueSize",
                apply_value: RegValue::Binary(vec![0x31, 0x00]),
                revert_value: None,
            },
            OwnedRegRule {
                hive: RegHive::Hklm,
                path: umd_subkey,
                name: "Main3D_DEF",
                apply_value: RegValue::Sz("0".to_string()),
                revert_value: None,
            },
        ]
    }
}

impl Tweak for AmdStutterDelagUmdTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "reg_amd_stutter_delag_umd",
            number: 67,
            name: "AMD StutterMode, DeLag, LargePage & UMD FlipQueueSize",
            summary: "Disables AMD KMD StutterMode, enables KMD_DeLagEnabled and internal large pages, and locks UMD FlipQueueSize=1 (0x31,0x00) and Main3D_DEF=0.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_ADVANCED,
            requires_reboot: true,
            warning: Some(
                "Modifies AMD kernel-mode and UMD flip-queue parameters; may increase GPU power draw or alter frame pacing in older DX9/DX11 titles.",
            ),
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        if ctx.gpu_vendor != GpuVendor::Amd {
            return Some(format!(
                "Requires AMD GPU (detected: {})",
                ctx.gpu_vendor.label()
            ));
        }
        if ctx.gpu_subkey.is_none() {
            return Some("Primary AMD GPU registry class subkey not found".to_string());
        }
        None
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if let Some(reason) = self.check_hardware_guard(ctx) {
            return TweakState::Unsupported(reason);
        }
        detect_owned_rules(&self.rules(ctx))
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        if self.check_hardware_guard(ctx).is_some() {
            return vec![];
        }
        plan_apply_owned_rules(self.rules(ctx))
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        if self.check_hardware_guard(ctx).is_some() {
            return vec![];
        }
        plan_revert_owned_rules(self.rules(ctx))
    }
}

// ============================================================================
// #68 — IFEO Tier-1 Telemetry, Crash Reporter & Updater Shield
// ============================================================================

fn tweak_68_ifeo_bloat_shield() -> Box<dyn Tweak> {
    let rules = IFEO_PATHS
        .iter()
        .map(|&path| Rule::Reg {
            hive: RegHive::Hklm,
            path,
            name: "Debugger",
            apply_value: RegValue::Sz(IFEO_DEBUGGER_STUB.to_string()),
            revert_value: None,
        })
        .collect();

    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "reg_ifeo_bloat_shield",
            number: 68,
            name: "IFEO Telemetry, Crash Reporter & Updater Shield",
            summary: "Redirects 8 standalone telemetry, crash-reporting, and background updater executables via Image File Execution Options Debugger stubbing.",
            category: TweakCategory::RegeditKernelUi,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: Some(
                "Blocks execution of CompatTelRunner, DeviceCensus, WerFault, wermgr, MicrosoftEdgeUpdate, GoogleCrashHandler, AdobeARM, and CCXProcess while active.",
            ),
        },
        rules,
        guard: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn mock_ctx(total_ram_gb: u64, is_laptop: bool, gpu_vendor: GpuVendor, gpu_subkey: Option<&str>) -> SystemContext {
        SystemContext {
            os_build: 26100,
            display_version: "24H2".to_string(),
            is_win11: true,
            total_ram_gb,
            cpu_logical_cores: 16,
            is_laptop,
            has_nvme: true,
            gpu_vendor,
            gpu_subkey: gpu_subkey.map(str::to_string),
            is_admin: true,
            cpu_name: "Test CPU".to_string(),
        }
    }

    #[test]
    fn module8_has_12_unique_tweaks_57_to_68() {
        let list = tweaks();
        assert_eq!(list.len(), 12);

        let mut numbers = HashSet::new();
        let mut ids = HashSet::new();
        for t in &list {
            let meta = t.meta();
            assert_eq!(meta.category, TweakCategory::RegeditKernelUi);
            assert!(
                (57..=68).contains(&meta.number),
                "Unexpected tool number {}",
                meta.number
            );
            assert!(numbers.insert(meta.number), "Duplicate number {}", meta.number);
            assert!(ids.insert(meta.id), "Duplicate id {}", meta.id);
        }
        assert_eq!(numbers.len(), 12);
        assert_eq!(ids.len(), 12);
    }

    #[test]
    fn svchost_threshold_math_scales_and_clamps_correctly() {
        assert_eq!(compute_svchost_threshold_kb(0), 4_194_304);
        assert_eq!(compute_svchost_threshold_kb(2), 4_194_304);
        assert_eq!(compute_svchost_threshold_kb(4), 4_194_304);
        assert_eq!(compute_svchost_threshold_kb(16), 16_777_216);
        assert_eq!(compute_svchost_threshold_kb(32), 33_554_432);
        assert_eq!(compute_svchost_threshold_kb(64), 67_108_864);
        assert_eq!(compute_svchost_threshold_kb(8192), u32::MAX);

        let ctx = mock_ctx(32, false, GpuVendor::Nvidia, None);
        let apply = SvchostConsolidationTweak.plan_apply(&ctx);
        assert_eq!(apply.len(), 1);
        match &apply[0].op {
            TweakOp::RegSet { value, name, .. } => {
                assert_eq!(name, "SvcHostSplitThresholdInKB");
                assert_eq!(*value, RegValue::Dword(33_554_432));
            }
            other => panic!("Expected RegSet, got {other:?}"),
        }

        let revert = SvchostConsolidationTweak.plan_revert(&ctx);
        assert_eq!(revert.len(), 1);
        match &revert[0].op {
            TweakOp::RegSet { value, .. } => {
                assert_eq!(*value, RegValue::Dword(3_670_016));
            }
            other => panic!("Expected RegSet, got {other:?}"),
        }
    }

    #[test]
    fn laptop_battery_guards_trigger_for_58_and_59() {
        let laptop = mock_ctx(16, true, GpuVendor::Intel, None);
        let desktop = mock_ctx(16, false, GpuVendor::Intel, None);

        let t58 = tweak_58_kernel_timers_deep();
        let t59 = tweak_59_power_throttling_crashdump();

        assert!(t58.check_hardware_guard(&laptop).is_some());
        assert!(t59.check_hardware_guard(&laptop).is_some());
        assert!(t58.check_hardware_guard(&desktop).is_none());
        assert!(t59.check_hardware_guard(&desktop).is_none());
    }

    #[test]
    fn gpu_vendor_guards_and_plans_match_66_and_67() {
        let nv_sub = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000";
        let amd_sub = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0001";

        let nv_ctx = mock_ctx(32, false, GpuVendor::Nvidia, Some(nv_sub));
        let amd_ctx = mock_ctx(32, false, GpuVendor::Amd, Some(amd_sub));

        assert!(NvidiaHdcpDpcTweak.check_hardware_guard(&nv_ctx).is_none());
        assert!(NvidiaHdcpDpcTweak.check_hardware_guard(&amd_ctx).is_some());
        assert!(matches!(
            NvidiaHdcpDpcTweak.detect(&amd_ctx),
            TweakState::Unsupported(_)
        ));
        assert_eq!(NvidiaHdcpDpcTweak.plan_apply(&nv_ctx).len(), 2);
        assert!(NvidiaHdcpDpcTweak
            .meta()
            .warning
            .unwrap_or_default()
            .contains("HDCP"));

        assert!(AmdStutterDelagUmdTweak.check_hardware_guard(&amd_ctx).is_none());
        assert!(AmdStutterDelagUmdTweak.check_hardware_guard(&nv_ctx).is_some());
        assert!(matches!(
            AmdStutterDelagUmdTweak.detect(&nv_ctx),
            TweakState::Unsupported(_)
        ));
        assert_eq!(AmdStutterDelagUmdTweak.plan_apply(&amd_ctx).len(), 5);
    }

    #[test]
    fn ifeo_shield_covers_8_binaries_and_deletes_on_revert() {
        let ctx = mock_ctx(16, false, GpuVendor::Unknown, None);
        let t68 = tweak_68_ifeo_bloat_shield();
        let apply = t68.plan_apply(&ctx);
        let revert = t68.plan_revert(&ctx);

        assert_eq!(apply.len(), 8);
        assert_eq!(revert.len(), 8);
        assert!(revert
            .iter()
            .all(|d| matches!(d.op, TweakOp::RegDeleteValue { .. })));
    }
}
