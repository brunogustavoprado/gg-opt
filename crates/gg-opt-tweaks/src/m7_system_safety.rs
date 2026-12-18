use gg_opt_core::{
    DeclarativeTweak, DiffItem, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory, TweakMeta,
    TweakOp, TweakState,
};
use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::registry::{self, RegHive, RegValue};
use gg_opt_win32::services::{self, ServiceStartType};
use std::path::PathBuf;

const ALL_PROFILES: &[ProfileTier] = &[
    ProfileTier::Safe,
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const EXTREME_ONLY: &[ProfileTier] = &[ProfileTier::Extreme];

const WU_POLICY_PATH: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate";
const WU_AU_POLICY_PATH: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU";
const DO_POLICY_PATH: &str = r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization";
const DRIVER_SEARCHING_POLICY_PATH: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\DriverSearching";
const SR_STATE_PATH: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore";
const SR_POLICY_PATH: &str = r"SOFTWARE\Policies\Microsoft\Windows NT\SystemRestore";

/// Returns all Module 7 (Updates & System Safety) tweaks (#53 through #56).
pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        Box::new(WindowsUpdatePolicyTweak),
        vbs_hvci_toggle(),
        cpu_mitigations_defender(),
        Box::new(PreflightDriverGuardTweak),
    ]
}

/// Resolves the target Windows `ProductVersion` and `TargetReleaseVersionInfo`
/// from the detected `SystemContext`, falling back to current branch baselines
/// when `DisplayVersion` is unavailable.
fn resolve_target_release(ctx: &SystemContext) -> (&'static str, String) {
    let product = if ctx.is_win11 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    let trimmed = ctx.display_version.trim();
    let release = if !trimmed.is_empty()
        && !trimmed.eq_ignore_ascii_case("unknown")
        && trimmed.len() <= 16
    {
        trimmed.to_string()
    } else if ctx.is_win11 {
        "24H2".to_string()
    } else {
        "22H2".to_string()
    };
    (product, release)
}

/// #53: Windows Update "Security Updates Only" & Block Driver Overwrites.
struct WindowsUpdatePolicyTweak;

impl WindowsUpdatePolicyTweak {
    fn meta_def() -> TweakMeta {
        TweakMeta {
            id: "safety_windows_update_policy",
            number: 53,
            name: "Windows Update \"Security Updates Only\" & Block Driver Overwrites",
            summary: "Locks Windows Update to the current feature release, blocks automatic driver overwrites, disables forced reboots while logged on, and disables P2P Delivery Optimization uploads.",
            category: TweakCategory::SystemSafety,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }

    fn build_declarative(&self, ctx: &SystemContext) -> DeclarativeTweak {
        let (product_version, release_info) = resolve_target_release(ctx);
        DeclarativeTweak {
            meta: Self::meta_def(),
            rules: vec![
                Rule::Reg {
                    hive: RegHive::Hklm,
                    path: WU_POLICY_PATH,
                    name: "TargetReleaseVersion",
                    apply_value: RegValue::Dword(1),
                    revert_value: None,
                },
                Rule::Reg {
                    hive: RegHive::Hklm,
                    path: WU_POLICY_PATH,
                    name: "ExcludeWUDriversInQualityUpdate",
                    apply_value: RegValue::Dword(1),
                    revert_value: None,
                },
                Rule::Reg {
                    hive: RegHive::Hklm,
                    path: WU_POLICY_PATH,
                    name: "ProductVersion",
                    apply_value: RegValue::Sz(product_version.to_string()),
                    revert_value: None,
                },
                Rule::Reg {
                    hive: RegHive::Hklm,
                    path: WU_POLICY_PATH,
                    name: "TargetReleaseVersionInfo",
                    apply_value: RegValue::Sz(release_info),
                    revert_value: None,
                },
                Rule::Reg {
                    hive: RegHive::Hklm,
                    path: WU_AU_POLICY_PATH,
                    name: "NoAutoRebootWithLoggedOnUsers",
                    apply_value: RegValue::Dword(1),
                    revert_value: None,
                },
                Rule::Reg {
                    hive: RegHive::Hklm,
                    path: WU_AU_POLICY_PATH,
                    name: "AUOptions",
                    apply_value: RegValue::Dword(2),
                    revert_value: None,
                },
                Rule::Reg {
                    hive: RegHive::Hklm,
                    path: DO_POLICY_PATH,
                    name: "DODownloadMode",
                    apply_value: RegValue::Dword(0),
                    revert_value: None,
                },
            ],
            guard: None,
        }
    }
}

impl Tweak for WindowsUpdatePolicyTweak {
    fn meta(&self) -> TweakMeta {
        Self::meta_def()
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        self.build_declarative(ctx).detect(ctx)
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        self.build_declarative(ctx).plan_apply(ctx)
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        self.build_declarative(ctx).plan_revert(ctx)
    }
}

/// #54: VBS / HVCI (Memory Integrity / Core Isolation) Gaming Toggle.
fn vbs_hvci_toggle() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "safety_vbs_hvci_toggle",
            number: 54,
            name: "VBS / HVCI (Memory Integrity / Core Isolation) Gaming Toggle",
            summary: "Disables Virtualization-Based Security (VBS), Hypervisor-Enforced Code Integrity (HVCI), and the Hyper-V boot hypervisor to eliminate virtualization overhead in CPU-bound games.",
            category: TweakCategory::SystemSafety,
            risk: RiskLevel::Extreme,
            profiles: EXTREME_ONLY,
            requires_reboot: true,
            warning: Some(
                "CRITICAL COMPATIBILITY WARNING: Disabling VBS/HVCI and setting `hypervisorlaunchtype off` BREAKS WSL2, Docker Desktop, Hyper-V, Windows Sandbox, and kernel anti-cheats that require VBS/HVCI or IOMMU (such as Valorant Vanguard and FACEIT). Only apply if you do not rely on these workloads.",
            ),
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: r"SYSTEM\CurrentControlSet\Control\DeviceGuard",
                name: "EnableVirtualizationBasedSecurity",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(1)),
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity",
                name: "Enabled",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(1)),
            },
            Rule::BcdEdit {
                apply_args: &["/set", "hypervisorlaunchtype", "off"],
                revert_args: &["/set", "hypervisorlaunchtype", "auto"],
                description: "Set hypervisorlaunchtype to off",
            },
        ],
        guard: None,
    })
}

/// #55: CPU Side-Channel Mitigations (Spectre/Meltdown) & Defender Privacy.
fn cpu_mitigations_defender() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "safety_cpu_mitigations_defender",
            number: 55,
            name: "CPU Side-Channel Mitigations (Spectre/Meltdown) & Defender Privacy",
            summary: "Disables Windows Spectre/Meltdown speculative-execution software mitigations for syscall-heavy workloads and disables Defender Spynet cloud sample uploads while keeping real-time protection intact.",
            category: TweakCategory::SystemSafety,
            risk: RiskLevel::Extreme,
            profiles: EXTREME_ONLY,
            requires_reboot: true,
            warning: Some(
                "SECURITY WARNING: Disabling CPU side-channel mitigations exposes the system to speculative execution vulnerabilities (CVE-2017-5753 Spectre / CVE-2017-5754 Meltdown) if running untrusted code. Additionally, Windows Defender Tamper Protection may block or revert Spynet policy changes unless managed directly.",
            ),
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management",
                name: "FeatureSettingsOverride",
                apply_value: RegValue::Dword(3),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management",
                name: "FeatureSettingsOverrideMask",
                apply_value: RegValue::Dword(3),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: r"SOFTWARE\Policies\Microsoft\Windows Defender\Spynet",
                name: "SubmitSamplesConsent",
                apply_value: RegValue::Dword(2),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: r"SOFTWARE\Policies\Microsoft\Windows Defender\Spynet",
                name: "SpynetReporting",
                apply_value: RegValue::Dword(0),
                revert_value: None,
            },
        ],
        guard: None,
    })
}

fn snapshots_dir() -> PathBuf {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    PathBuf::from(base).join("GG-OPT").join("snapshots")
}

fn inspect_snapshot_store() -> (PathBuf, usize) {
    let dir = snapshots_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return (dir, 0);
    };
    let count = entries
        .flatten()
        .filter(|entry| {
            let path = entry.path();
            path.is_dir() && path.join("manifest.json").is_file()
        })
        .count();
    (dir, count)
}

fn read_sz(hive: RegHive, path: &str, name: &str) -> Option<String> {
    match registry::read_value(hive, path, name) {
        Ok(Some(RegValue::Sz(s))) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn read_dword(hive: RegHive, path: &str, name: &str) -> Option<u32> {
    match registry::read_value(hive, path, name) {
        Ok(Some(RegValue::Dword(v))) => Some(v),
        _ => None,
    }
}

fn inspect_system_restore() -> String {
    let disable_sr = read_dword(RegHive::Hklm, SR_POLICY_PATH, "DisableSR").unwrap_or(0);
    let disable_cfg = read_dword(RegHive::Hklm, SR_POLICY_PATH, "DisableConfig").unwrap_or(0);
    let rp_interval = read_dword(RegHive::Hklm, SR_STATE_PATH, "RPSessionInterval");
    let vss_start = services::query_service_start_type("vss")
        .ok()
        .flatten()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Unknown".to_string());

    if disable_sr == 1 || disable_cfg == 1 {
        return format!(
            "Blocked by policy (DisableSR={disable_sr}, DisableConfig={disable_cfg}, VSS={vss_start})"
        );
    }

    if matches!(
        services::query_service_start_type("vss"),
        Ok(Some(ServiceStartType::Disabled))
    ) {
        return format!("Unavailable (VSS service is Disabled; RPSessionInterval={:?})", rp_interval);
    }

    match rp_interval {
        Some(v) if v > 0 => format!("Available (RPSessionInterval={v}, VSS={vss_start})"),
        Some(0) => format!("Disabled on system drive (RPSessionInterval=0, VSS={vss_start})"),
        Some(v) => format!("Configured (RPSessionInterval={v}, VSS={vss_start})"),
        None => format!("Not configured yet (RPSessionInterval unset, VSS={vss_start})"),
    }
}

fn inspect_gpu_driver(ctx: &SystemContext) -> String {
    let Some(subkey) = ctx.gpu_subkey.as_deref() else {
        return format!(
            "No primary GPU class subkey detected (vendor: {})",
            ctx.gpu_vendor.label()
        );
    };

    if !registry::key_exists(RegHive::Hklm, subkey) {
        return format!("GPU subkey missing: HKLM\\{subkey}");
    }

    let desc = read_sz(RegHive::Hklm, subkey, "DriverDesc")
        .unwrap_or_else(|| ctx.gpu_vendor.label().to_string());
    let ver = read_sz(RegHive::Hklm, subkey, "DriverVersion").unwrap_or_else(|| "Unknown".into());
    let date = read_sz(RegHive::Hklm, subkey, "DriverDate").unwrap_or_else(|| "Unknown".into());
    format!("{desc} | Driver {ver} ({date}) | HKLM\\{subkey}")
}

/// #56: Pre-Flight Safety Engine, Snapshot Store & GPU Driver-Update Guard.
struct PreflightDriverGuardTweak;

impl PreflightDriverGuardTweak {
    fn meta_def() -> TweakMeta {
        TweakMeta {
            id: "safety_preflight_driver_guard",
            number: 56,
            name: "Pre-Flight Safety Engine, Snapshot Store & GPU Driver-Update Guard",
            summary: "Inspects %ProgramData%\\GG-OPT\\snapshots count, verifies System Restore availability, reads primary GPU driver subkey state, and guards against automatic Windows driver-update overwrites.",
            category: TweakCategory::SystemSafety,
            risk: RiskLevel::Safe,
            profiles: ALL_PROFILES,
            requires_reboot: false,
            warning: None,
        }
    }
}

impl Tweak for PreflightDriverGuardTweak {
    fn meta(&self) -> TweakMeta {
        Self::meta_def()
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let guarded = read_dword(RegHive::Hklm, DRIVER_SEARCHING_POLICY_PATH, "SearchOrderConfig")
            == Some(0);
        if guarded {
            TweakState::Applied
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let (snap_dir, snap_count) = inspect_snapshot_store();
        let sr_status = inspect_system_restore();
        let gpu_status = inspect_gpu_driver(ctx);
        let current_search_order = registry::read_value(
            RegHive::Hklm,
            DRIVER_SEARCHING_POLICY_PATH,
            "SearchOrderConfig",
        )
        .ok()
        .flatten()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "<unset>".into());

        vec![
            DiffItem {
                target: "Pre-Flight: GG-OPT Snapshot Store".into(),
                before: format!("{} ({} snapshot(s))", snap_dir.display(), snap_count),
                after: if snap_count > 0 {
                    format!("{snap_count} rollback snapshot(s) ready")
                } else {
                    "0 snapshots yet (created automatically before apply)".into()
                },
                op: TweakOp::Note {
                    text: format!(
                        "Snapshot store at {} currently contains {} valid snapshot(s).",
                        snap_dir.display(),
                        snap_count
                    ),
                },
            },
            DiffItem {
                target: "Pre-Flight: System Restore Availability".into(),
                before: sr_status.clone(),
                after: "Verified System Restore readiness".into(),
                op: TweakOp::Note {
                    text: format!("System Restore status: {sr_status}"),
                },
            },
            DiffItem {
                target: "Pre-Flight: Primary GPU Driver State".into(),
                before: gpu_status.clone(),
                after: "Verified GPU driver class subkey".into(),
                op: TweakOp::Note {
                    text: format!("GPU driver state: {gpu_status}"),
                },
            },
            DiffItem {
                target: format!(r"HKLM\{DRIVER_SEARCHING_POLICY_PATH}\SearchOrderConfig"),
                before: current_search_order,
                after: RegValue::Dword(0).to_string(),
                op: TweakOp::RegSet {
                    hive: RegHive::Hklm,
                    path: DRIVER_SEARCHING_POLICY_PATH.to_string(),
                    name: "SearchOrderConfig".to_string(),
                    value: RegValue::Dword(0),
                },
            },
        ]
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let (snap_dir, snap_count) = inspect_snapshot_store();
        let gpu_status = inspect_gpu_driver(ctx);
        let current_search_order = registry::read_value(
            RegHive::Hklm,
            DRIVER_SEARCHING_POLICY_PATH,
            "SearchOrderConfig",
        )
        .ok()
        .flatten()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "<unset>".into());

        vec![
            DiffItem {
                target: format!(r"HKLM\{DRIVER_SEARCHING_POLICY_PATH}\SearchOrderConfig"),
                before: current_search_order,
                after: RegValue::Dword(1).to_string(),
                op: TweakOp::RegSet {
                    hive: RegHive::Hklm,
                    path: DRIVER_SEARCHING_POLICY_PATH.to_string(),
                    name: "SearchOrderConfig".to_string(),
                    value: RegValue::Dword(1),
                },
            },
            DiffItem {
                target: "Pre-Flight: Snapshot Store & GPU State".into(),
                before: format!("{snap_count} snapshot(s) | {gpu_status}"),
                after: "Preserved intact".into(),
                op: TweakOp::Note {
                    text: format!(
                        "Existing {} snapshot(s) at {} are preserved for rollback.",
                        snap_count,
                        snap_dir.display()
                    ),
                },
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gg_opt_sysinfo::GpuVendor;
    use std::collections::HashSet;

    fn mock_ctx(is_win11: bool, display_version: &str) -> SystemContext {
        SystemContext {
            os_build: if is_win11 { 26100 } else { 19045 },
            display_version: display_version.to_string(),
            is_win11,
            total_ram_gb: 32,
            cpu_logical_cores: 16,
            is_laptop: false,
            has_nvme: true,
            gpu_vendor: GpuVendor::Nvidia,
            gpu_subkey: None,
            is_admin: false,
            cpu_name: "Test CPU".to_string(),
        }
    }

    #[test]
    fn module7_has_4_unique_tweaks_53_to_56() {
        let list = tweaks();
        assert_eq!(list.len(), 4);

        let mut numbers = HashSet::new();
        let mut ids = HashSet::new();
        for t in &list {
            let meta = t.meta();
            assert_eq!(meta.category, TweakCategory::SystemSafety);
            assert!(
                (53..=56).contains(&meta.number),
                "Unexpected number {}",
                meta.number
            );
            assert!(numbers.insert(meta.number), "Duplicate number {}", meta.number);
            assert!(ids.insert(meta.id), "Duplicate id {}", meta.id);
        }
        assert_eq!(numbers.len(), 4);
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn windows_update_release_resolution_respects_os_and_fallback() {
        let w11_ctx = mock_ctx(true, "24H2");
        assert_eq!(
            resolve_target_release(&w11_ctx),
            ("Windows 11", "24H2".to_string())
        );

        let w11_unknown = mock_ctx(true, "Unknown");
        assert_eq!(
            resolve_target_release(&w11_unknown),
            ("Windows 11", "24H2".to_string())
        );

        let w10_unknown = mock_ctx(false, "");
        assert_eq!(
            resolve_target_release(&w10_unknown),
            ("Windows 10", "22H2".to_string())
        );

        let w10_22h2 = mock_ctx(false, "22H2");
        let plan = WindowsUpdatePolicyTweak.plan_apply(&w10_22h2);
        assert_eq!(plan.len(), 7);
    }

    #[test]
    fn preflight_plan_contains_diagnostics_and_driver_guard() {
        let ctx = mock_ctx(true, "24H2");
        let preflight = PreflightDriverGuardTweak;
        let apply_items = preflight.plan_apply(&ctx);
        assert_eq!(apply_items.len(), 4);
        assert!(matches!(apply_items[0].op, TweakOp::Note { .. }));
        assert!(matches!(apply_items[1].op, TweakOp::Note { .. }));
        assert!(matches!(apply_items[2].op, TweakOp::Note { .. }));
        assert!(matches!(apply_items[3].op, TweakOp::RegSet { .. }));

        let revert_items = preflight.plan_revert(&ctx);
        assert_eq!(revert_items.len(), 2);
        assert!(matches!(
            revert_items[0].op,
            TweakOp::RegSet {
                value: RegValue::Dword(1),
                ..
            }
        ));
    }
}
