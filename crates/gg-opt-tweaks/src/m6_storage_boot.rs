use gg_opt_core::{
    DeclarativeTweak, DiffItem, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory, TweakMeta,
    TweakOp, TweakState,
};
use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::commands::run_hidden;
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

const POWER_SETTINGS_BASE: &str = r"SYSTEM\CurrentControlSet\Control\Power\PowerSettings";
const SUB_DISK_GUID: &str = "0012ee47-9041-4b5d-9b77-535fba8b1442";
const SUB_PCIEXPRESS_GUID: &str = "501a4d13-42af-4429-9fd1-a8218c268e20";

const NVME_PRIMARY_IDLE_GUID: &str = "d639518a-e56d-4345-8af2-b9f32fb26109";
const NVME_SECONDARY_IDLE_GUID: &str = "d3d55efd-c1ff-424e-9dc3-441be7833010";
const NVME_LATENCY_TOL_GUID: &str = "fc95af4d-40e7-4b6d-835a-56d131dbc80e";
const PCIE_ASPM_GUID: &str = "ee12f906-d277-404b-b6da-e5fa1a576df5";

const FS_PATH: &str = r"SYSTEM\CurrentControlSet\Control\FileSystem";
const POWER_SESSION_PATH: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Power";
const EXPLORER_SERIALIZE_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize";
const EXPLORER_ADVANCED_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

struct PowerSettingSpec {
    subgroup_guid: &'static str,
    setting_guid: &'static str,
    label: &'static str,
    default_ac_value: &'static str,
    unhide_on_apply: bool,
}

const NVME_ASPM_SETTINGS: &[PowerSettingSpec] = &[
    PowerSettingSpec {
        subgroup_guid: SUB_DISK_GUID,
        setting_guid: NVME_PRIMARY_IDLE_GUID,
        label: "Primary NVMe Idle Timeout",
        default_ac_value: "200",
        unhide_on_apply: true,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_DISK_GUID,
        setting_guid: NVME_SECONDARY_IDLE_GUID,
        label: "Secondary NVMe Idle Timeout",
        default_ac_value: "2000",
        unhide_on_apply: true,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_DISK_GUID,
        setting_guid: NVME_LATENCY_TOL_GUID,
        label: "NVMe Transition Latency Tolerance",
        default_ac_value: "15",
        unhide_on_apply: true,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_PCIEXPRESS_GUID,
        setting_guid: PCIE_ASPM_GUID,
        label: "PCIe Link State Power Management (ASPM)",
        default_ac_value: "1",
        unhide_on_apply: false,
    },
];

pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        Box::new(NvmeApstAspmTweak),
        Box::new(NtfsWriteAmpTweak),
        Box::new(SsdTrimSmartTweak),
        Box::new(fast_startup_hiber_tweak()),
        Box::new(StartupAuditTweak),
    ]
}

fn read_reg_display(hive: RegHive, path: &str, name: &str) -> String {
    registry::read_value(hive, path, name)
        .ok()
        .flatten()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "<unset>".into())
}

fn reg_set_diff(hive: RegHive, path: &str, name: &str, value: RegValue) -> DiffItem {
    let before = read_reg_display(hive, path, name);
    DiffItem {
        target: format!(r"{hive}\{path}\{name}"),
        before,
        after: value.to_string(),
        op: TweakOp::RegSet {
            hive,
            path: path.to_string(),
            name: name.to_string(),
            value,
        },
    }
}

fn reg_delete_diff(hive: RegHive, path: &str, name: &str) -> DiffItem {
    let before = read_reg_display(hive, path, name);
    DiffItem {
        target: format!(r"{hive}\{path}\{name}"),
        before,
        after: "<deleted>".into(),
        op: TweakOp::RegDeleteValue {
            hive,
            path: path.to_string(),
            name: name.to_string(),
        },
    }
}

fn powercfg_diff(args: &[&str], before: &str, description: &str) -> DiffItem {
    DiffItem {
        target: format!("powercfg ({description})"),
        before: before.to_string(),
        after: args.join(" "),
        op: TweakOp::PowerCfg {
            args: args.iter().map(|s| (*s).to_string()).collect(),
            description: description.to_string(),
        },
    }
}

fn fsutil_diff(args: &[&str], before: &str, description: &str) -> DiffItem {
    DiffItem {
        target: format!("fsutil ({description})"),
        before: before.to_string(),
        after: args.join(" "),
        op: TweakOp::FsUtil {
            args: args.iter().map(|s| (*s).to_string()).collect(),
            description: description.to_string(),
        },
    }
}

/// Parses the Current AC Power Setting Index from `powercfg /q` output.
///
/// Works across localized Windows builds and both enumerated and range-based
/// settings because AC and DC indices are always the last two `: 0x<hex>` lines.
fn parse_powercfg_ac_index(output: &str) -> Option<u32> {
    let hex_values: Vec<u32> = output
        .lines()
        .filter_map(|line| {
            let (_, rhs) = line.rsplit_once("0x")?;
            let hex: String = rhs.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            if hex.is_empty() {
                return None;
            }
            u32::from_str_radix(&hex, 16).ok()
        })
        .collect();

    if hex_values.len() >= 2 {
        Some(hex_values[hex_values.len() - 2])
    } else {
        None
    }
}

fn query_power_setting_ac(sub_guid: &str, setting_guid: &str) -> Option<u32> {
    let output = run_hidden("powercfg.exe", &["/qh", "SCHEME_CURRENT", sub_guid, setting_guid]).ok()?;
    parse_powercfg_ac_index(&output)
}

// ---------------------------------------------------------------------------
// #48 - NVMe APST Idle Timeout & PCIe ASPM Power Controller
// ---------------------------------------------------------------------------

struct NvmeApstAspmTweak;

impl Tweak for NvmeApstAspmTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "storage_nvme_apst_aspm",
            number: 48,
            name: "NVMe APST Idle Timeout & PCIe ASPM Power Controller",
            summary: "Unhides NVMe APST power settings and disables Primary/Secondary NVMe Idle Timeout, Transition Latency Tolerance, and PCIe ASPM on AC power.",
            category: TweakCategory::StorageBoot,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_ADVANCED,
            requires_reboot: false,
            warning: Some(
                "Disabling NVMe APST and PCIe ASPM increases NVMe and PCIe controller idle power draw and temperature. Avoid on battery-powered laptops.",
            ),
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        match (!ctx.has_nvme, ctx.is_laptop) {
            (true, true) => Some(
                "No NVMe controller detected, and battery present: disabling PCIe ASPM/APST increases idle power draw, heat, and battery drain."
                    .into(),
            ),
            (true, false) => {
                Some("No NVMe controller detected (NVMe APST idle controls are not applicable).".into())
            }
            (false, true) => Some(
                "Laptop/battery detected: disabling NVMe APST and PCIe ASPM can raise SSD temperatures and reduce battery life."
                    .into(),
            ),
            (false, false) => None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let mut matched = 0usize;
        for spec in NVME_ASPM_SETTINGS {
            let attr_path = format!(
                r"{POWER_SETTINGS_BASE}\{}\{}",
                spec.subgroup_guid, spec.setting_guid
            );
            let is_visible = matches!(
                registry::read_value(RegHive::Hklm, &attr_path, "Attributes"),
                Ok(Some(RegValue::Dword(2)))
            );
            let ac_is_zero = query_power_setting_ac(spec.subgroup_guid, spec.setting_guid) == Some(0);
            if is_visible && ac_is_zero {
                matched += 1;
            }
        }

        if matched == 0 {
            TweakState::NotApplied
        } else if matched == NVME_ASPM_SETTINGS.len() {
            TweakState::Applied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::with_capacity(NVME_ASPM_SETTINGS.len() * 2 + 1);
        for spec in NVME_ASPM_SETTINGS {
            let attr_path = format!(
                r"{POWER_SETTINGS_BASE}\{}\{}",
                spec.subgroup_guid, spec.setting_guid
            );
            items.push(reg_set_diff(
                RegHive::Hklm,
                &attr_path,
                "Attributes",
                RegValue::Dword(2),
            ));

            let current_ac = query_power_setting_ac(spec.subgroup_guid, spec.setting_guid)
                .map(|v| format!("AC={v}"))
                .unwrap_or_else(|| "Hidden/Default".into());
            items.push(powercfg_diff(
                &[
                    "/setacvalueindex",
                    "SCHEME_CURRENT",
                    spec.subgroup_guid,
                    spec.setting_guid,
                    "0",
                ],
                &current_ac,
                spec.label,
            ));
        }

        items.push(powercfg_diff(
            &["/setactive", "SCHEME_CURRENT"],
            "Active scheme",
            "Reactivate current power scheme",
        ));
        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::with_capacity(NVME_ASPM_SETTINGS.len() * 2 + 1);
        for spec in NVME_ASPM_SETTINGS {
            let current_ac = query_power_setting_ac(spec.subgroup_guid, spec.setting_guid)
                .map(|v| format!("AC={v}"))
                .unwrap_or_else(|| "Modified".into());
            items.push(powercfg_diff(
                &[
                    "/setacvalueindex",
                    "SCHEME_CURRENT",
                    spec.subgroup_guid,
                    spec.setting_guid,
                    spec.default_ac_value,
                ],
                &current_ac,
                spec.label,
            ));

            if spec.unhide_on_apply {
                let attr_path = format!(
                    r"{POWER_SETTINGS_BASE}\{}\{}",
                    spec.subgroup_guid, spec.setting_guid
                );
                items.push(reg_set_diff(
                    RegHive::Hklm,
                    &attr_path,
                    "Attributes",
                    RegValue::Dword(1),
                ));
            }
        }

        items.push(powercfg_diff(
            &["/setactive", "SCHEME_CURRENT"],
            "Modified",
            "Reactivate current power scheme",
        ));
        items
    }
}

// ---------------------------------------------------------------------------
// #49 - NTFS Filesystem & Write-Amplification Optimizer
// ---------------------------------------------------------------------------

struct NtfsWriteAmpTweak;

impl NtfsWriteAmpTweak {
    fn is_last_access_disabled() -> bool {
        matches!(
            registry::read_value(RegHive::Hklm, FS_PATH, "NtfsDisableLastAccessUpdate"),
            Ok(Some(RegValue::Dword(v))) if v == 1 || v == 0x8000_0001
        )
    }

    fn is_8dot3_disabled() -> bool {
        matches!(
            registry::read_value(RegHive::Hklm, FS_PATH, "NtfsDisable8dot3NameCreation"),
            Ok(Some(RegValue::Dword(1)))
        )
    }

    fn is_memory_usage_raised() -> bool {
        matches!(
            registry::read_value(RegHive::Hklm, FS_PATH, "NtfsMemoryUsage"),
            Ok(Some(RegValue::Dword(2)))
        )
    }

    fn is_encrypt_pagefile_disabled() -> bool {
        !matches!(
            registry::read_value(RegHive::Hklm, FS_PATH, "NtfsEncryptPagingFile"),
            Ok(Some(RegValue::Dword(1)))
        )
    }
}

impl Tweak for NtfsWriteAmpTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "storage_ntfs_write_amp",
            number: 49,
            name: "NTFS Filesystem & Write-Amplification Optimizer",
            summary: "Disables NTFS last-access timestamp updates, 8.3 short-name creation, and pagefile encryption, and raises NTFS paged-pool memory usage on systems with >=16 GB RAM.",
            category: TweakCategory::StorageBoot,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: true,
            warning: None,
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        if ctx.total_ram_gb < 16 {
            Some(format!(
                "System has {} GB RAM (< 16 GB): NTFS MemoryUsage=2 will be skipped safely to preserve paged-pool headroom.",
                ctx.total_ram_gb
            ))
        } else {
            None
        }
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        let mut total = 2usize;
        let mut matched = 0usize;

        if Self::is_last_access_disabled() {
            matched += 1;
        }
        if Self::is_8dot3_disabled() {
            matched += 1;
        }
        if ctx.total_ram_gb >= 16 {
            total += 1;
            if Self::is_memory_usage_raised() {
                matched += 1;
            }
        }

        let encrypt_ok = Self::is_encrypt_pagefile_disabled();
        if matched == 0 {
            TweakState::NotApplied
        } else if matched == total && encrypt_ok {
            TweakState::Applied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let last_access_before = read_reg_display(RegHive::Hklm, FS_PATH, "NtfsDisableLastAccessUpdate");
        let short_name_before = read_reg_display(RegHive::Hklm, FS_PATH, "NtfsDisable8dot3NameCreation");
        let mem_before = read_reg_display(RegHive::Hklm, FS_PATH, "NtfsMemoryUsage");
        let pagefile_before = read_reg_display(RegHive::Hklm, FS_PATH, "NtfsEncryptPagingFile");

        let mut items = vec![
            fsutil_diff(
                &["behavior", "set", "DisableLastAccess", "1"],
                &last_access_before,
                "Disable NTFS last-access timestamp updates",
            ),
            fsutil_diff(
                &["behavior", "set", "Disable8dot3NameCreation", "1"],
                &short_name_before,
                "Disable 8.3 short filename creation",
            ),
        ];

        if ctx.total_ram_gb >= 16 {
            items.push(fsutil_diff(
                &["behavior", "set", "MemoryUsage", "2"],
                &mem_before,
                "Raise NTFS paged-pool memory limit (>=16 GB RAM)",
            ));
        } else {
            items.push(DiffItem {
                target: "fsutil (NTFS MemoryUsage)".into(),
                before: mem_before,
                after: "Kept default (< 16 GB RAM)".into(),
                op: TweakOp::Note {
                    text: format!(
                        "Skipped fsutil behavior set MemoryUsage 2 because total RAM is {} GB (< 16 GB).",
                        ctx.total_ram_gb
                    ),
                },
            });
        }

        items.push(fsutil_diff(
            &["behavior", "set", "EncryptPagingFile", "0"],
            &pagefile_before,
            "Disable NTFS pagefile encryption",
        ));

        items
    }

    fn plan_revert(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = vec![
            fsutil_diff(
                &["behavior", "set", "DisableLastAccess", "2"],
                &read_reg_display(RegHive::Hklm, FS_PATH, "NtfsDisableLastAccessUpdate"),
                "Restore Windows system-managed last-access updates",
            ),
            fsutil_diff(
                &["behavior", "set", "Disable8dot3NameCreation", "2"],
                &read_reg_display(RegHive::Hklm, FS_PATH, "NtfsDisable8dot3NameCreation"),
                "Restore per-volume 8.3 short filename creation",
            ),
        ];

        if ctx.total_ram_gb >= 16 {
            items.push(fsutil_diff(
                &["behavior", "set", "MemoryUsage", "1"],
                &read_reg_display(RegHive::Hklm, FS_PATH, "NtfsMemoryUsage"),
                "Restore default NTFS paged-pool memory limit",
            ));
        }

        items
    }
}

// ---------------------------------------------------------------------------
// #50 - SSD TRIM Verifier, ReTrim Trigger & SMART Health
// ---------------------------------------------------------------------------

struct SsdTrimSmartTweak;

impl SsdTrimSmartTweak {
    fn query_disable_delete_notify() -> Option<String> {
        run_hidden("fsutil.exe", &["behavior", "query", "DisableDeleteNotify"]).ok()
    }
}

impl Tweak for SsdTrimSmartTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "storage_ssd_trim_smart",
            number: 50,
            name: "SSD TRIM Verifier, ReTrim Trigger & SMART Health",
            summary: "Ensures NTFS/ReFS TRIM (DisableDeleteNotify=0) is enabled, queries SSD SMART health, and triggers an SSD-only Optimize-Volume ReTrim.",
            category: TweakCategory::StorageBoot,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        if let Some(out) = Self::query_disable_delete_notify() {
            let mut has_zero = false;
            let mut has_nonzero = false;
            for line in out.lines() {
                if let Some((_, rhs)) = line.split_once('=') {
                    let digit = rhs.trim().split_whitespace().next().unwrap_or("");
                    if digit == "0" {
                        has_zero = true;
                    } else if !digit.is_empty() {
                        has_nonzero = true;
                    }
                }
            }
            return match (has_zero, has_nonzero) {
                (true, false) => TweakState::Applied,
                (true, true) => TweakState::Partial,
                _ => TweakState::NotApplied,
            };
        }

        match registry::read_value(RegHive::Hklm, FS_PATH, "DisableDeleteNotification") {
            Ok(Some(RegValue::Dword(0))) | Ok(None) => TweakState::Applied,
            _ => TweakState::NotApplied,
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let trim_before = Self::query_disable_delete_notify()
            .and_then(|s| s.lines().next().map(|l| l.trim().to_string()))
            .unwrap_or_else(|| "Unknown".into());

        let ps_retrim_script = concat!(
            "Get-PhysicalDisk | Where-Object { $_.MediaType -eq 'SSD' } | ForEach-Object { ",
            "$d = $_; ",
            "Write-Output (\"{0} | Health={1} | OpStatus={2}\" -f $d.FriendlyName, $d.HealthStatus, $d.OperationalStatus); ",
            "Get-Disk -Number $d.DeviceId -ErrorAction SilentlyContinue | ",
            "Get-Partition -ErrorAction SilentlyContinue | ",
            "Get-Volume -ErrorAction SilentlyContinue | ",
            "Where-Object { $_.DriveLetter -and ($_.FileSystemType -in @('NTFS','ReFS')) } | ",
            "ForEach-Object { Optimize-Volume -DriveLetter $_.DriveLetter -ReTrim -Verbose } ",
            "}"
        );

        vec![
            fsutil_diff(
                &["behavior", "set", "DisableDeleteNotify", "0"],
                &trim_before,
                "Enable TRIM (DisableDeleteNotify=0)",
            ),
            DiffItem {
                target: "PowerShell Storage (SSD SMART & ReTrim)".into(),
                before: "Pending verification".into(),
                after: "Query SSD HealthStatus & Optimize-Volume -ReTrim (SSD only)".into(),
                op: TweakOp::Command {
                    program: "powershell.exe".into(),
                    args: vec![
                        "-NoProfile".into(),
                        "-NonInteractive".into(),
                        "-ExecutionPolicy".into(),
                        "Bypass".into(),
                        "-Command".into(),
                        ps_retrim_script.into(),
                    ],
                    description: "Verify SSD SMART health and execute SSD-only ReTrim".into(),
                },
            },
        ]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![DiffItem {
            target: "SSD TRIM & ReTrim".into(),
            before: "TRIM Enabled (DisableDeleteNotify=0)".into(),
            after: "No change required".into(),
            op: TweakOp::Note {
                text: "DisableDeleteNotify=0 is the Windows default for SSD health, and ReTrim is an idempotent maintenance operation.".into(),
            },
        }]
    }
}

// ---------------------------------------------------------------------------
// #51 - Clean Cold Boot (HiberbootEnabled=0) & Hibernation (hiberfil.sys)
// ---------------------------------------------------------------------------

fn fast_startup_hiber_tweak() -> DeclarativeTweak {
    DeclarativeTweak {
        meta: TweakMeta {
            id: "storage_fast_startup_hiber",
            number: 51,
            name: "Clean Cold Boot (HiberbootEnabled=0) & Hibernation (hiberfil.sys)",
            summary: "Disables Windows Fast Startup (HiberbootEnabled=0) and Hibernation (powercfg /h off) for clean kernel cold boots and disk space savings.",
            category: TweakCategory::StorageBoot,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: true,
            warning: Some(
                "Sleep (standby) stays enabled, while Hibernate and Windows Fast Startup are turned off and hiberfil.sys is deleted.",
            ),
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: POWER_SESSION_PATH,
                name: "HiberbootEnabled",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(1)),
            },
            Rule::PowerCfg {
                apply_args: &["/h", "off"],
                revert_args: &["/h", "on"],
                description: "Disable hibernation and remove hiberfil.sys",
            },
        ],
        guard: None,
    }
}

// ---------------------------------------------------------------------------
// #52 - Startup Bloat & Explorer ShellEx Quarantine Auditor
// ---------------------------------------------------------------------------

struct StartupAuditTweak;

#[derive(Debug, Clone, PartialEq, Eq)]
struct RegEntry {
    scope: String,
    name: String,
    reg_type: String,
    data: String,
}

fn parse_reg_query_values(output: &str) -> Vec<(String, String, String)> {
    let mut entries = Vec::new();
    for line in output.lines() {
        let trimmed_start = line.trim_start();
        if trimmed_start.is_empty() || !line.starts_with("    ") {
            continue;
        }
        if let Some((left, right)) = trimmed_start.split_once("    REG_") {
            let name = left.trim().to_string();
            let (type_suffix, data) = match right.split_once("    ") {
                Some((t, d)) => (t.trim(), d.trim()),
                None => (right.trim(), ""),
            };
            entries.push((name, format!("REG_{type_suffix}"), data.to_string()));
        }
    }
    entries
}

fn is_microsoft_startup_entry(name: &str, data: &str) -> bool {
    let combined = format!("{} {}", name.to_lowercase(), data.to_lowercase());
    let ms_markers = [
        r"\windows\system32\",
        r"\windows\syswow64\",
        r"%windir%\system32\",
        r"%systemroot%\system32\",
        "securityhealthsystray.exe",
        "ctfmon.exe",
        r"microsoft\windows\",
    ];
    ms_markers.iter().any(|m| combined.contains(m))
}

fn is_microsoft_shellex(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    let builtin = [
        "enhancedstorageshell",
        "offline files",
        "sharingprivate",
        "workfolders",
        "open with",
        "epp",
        "encryptionmenu",
        "playto",
        "send to",
    ];
    builtin.iter().any(|b| lower.contains(b)) || lower.starts_with('{')
}

fn collect_startup_audit_notes() -> Vec<DiffItem> {
    let targets = [
        (
            RegHive::Hkcu,
            "HKCU",
            r"Software\Microsoft\Windows\CurrentVersion\Run",
        ),
        (
            RegHive::Hklm,
            "HKLM",
            r"Software\Microsoft\Windows\CurrentVersion\Run",
        ),
        (
            RegHive::Hklm,
            "HKLM",
            r"Software\Microsoft\Windows\CurrentVersion\RunOnce",
        ),
    ];

    let mut non_ms_entries: Vec<RegEntry> = Vec::new();
    let mut subkey_notes: Vec<String> = Vec::new();

    for (hive, hive_prefix, path) in targets {
        let full_key = format!(r"{hive_prefix}\{path}");
        if let Ok(subkeys) = registry::enum_subkeys(hive, path) {
            if !subkeys.is_empty() {
                subkey_notes.push(format!("{full_key} subkeys: {}", subkeys.join(", ")));
            }
        }
        if let Ok(out) = run_hidden("reg.exe", &["query", &full_key]) {
            for (name, reg_type, data) in parse_reg_query_values(&out) {
                if !is_microsoft_startup_entry(&name, &data) {
                    non_ms_entries.push(RegEntry {
                        scope: full_key.clone(),
                        name,
                        reg_type,
                        data,
                    });
                }
            }
        }
    }

    let mut non_ms_shellex = Vec::new();
    if let Ok(overlays) = registry::enum_subkeys(
        RegHive::Hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\ShellIconOverlayIdentifiers",
    ) {
        for item in overlays {
            if !is_microsoft_shellex(&item) {
                non_ms_shellex.push(format!("Overlay:{item}"));
            }
        }
    }
    if let Ok(ctx_handlers) = registry::enum_subkeys(RegHive::Hkcr, r"*\shellex\ContextMenuHandlers") {
        for item in ctx_handlers {
            if !is_microsoft_shellex(&item) {
                non_ms_shellex.push(format!("ContextMenu:{item}"));
            }
        }
    }

    let mut notes = Vec::new();
    if non_ms_entries.is_empty() {
        notes.push(DiffItem {
            target: "Startup Run/RunOnce Audit".into(),
            before: "Scanned HKCU/HKLM Run & HKLM RunOnce".into(),
            after: "0 non-Microsoft startup values found".into(),
            op: TweakOp::Note {
                text: "Audit clean: no non-Microsoft entries found in HKCU\\Run, HKLM\\Run, or HKLM\\RunOnce.".into(),
            },
        });
    } else {
        for entry in non_ms_entries {
            notes.push(DiffItem {
                target: format!("Startup Audit: {}\\{}", entry.scope, entry.name),
                before: format!("{} = {}", entry.reg_type, entry.data),
                after: "Flagged (non-Microsoft startup entry)".into(),
                op: TweakOp::Note {
                    text: format!(
                        "Non-Microsoft startup entry in {}: {} ({}) -> {}",
                        entry.scope, entry.name, entry.reg_type, entry.data
                    ),
                },
            });
        }
    }

    if !subkey_notes.is_empty() {
        notes.push(DiffItem {
            target: "Startup Run/RunOnce Subkeys".into(),
            before: "Present".into(),
            after: format!("{} scope(s) with subkeys", subkey_notes.len()),
            op: TweakOp::Note {
                text: subkey_notes.join(" | "),
            },
        });
    }

    notes.push(DiffItem {
        target: "Explorer ShellEx Audit".into(),
        before: "Overlay & ContextMenu handlers".into(),
        after: format!("{} non-Microsoft ShellEx entries", non_ms_shellex.len()),
        op: TweakOp::Note {
            text: if non_ms_shellex.is_empty() {
                "No third-party Explorer overlay or file context-menu ShellEx handlers detected."
                    .into()
            } else {
                format!(
                    "Non-Microsoft Explorer ShellEx handlers ({}): {}",
                    non_ms_shellex.len(),
                    non_ms_shellex.join(", ")
                )
            },
        },
    });

    notes
}

impl Tweak for StartupAuditTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "storage_autoruns_startup",
            number: 52,
            name: "Startup Bloat & Explorer ShellEx Quarantine Auditor",
            summary: "Audits HKCU/HKLM Run & RunOnce and Explorer ShellEx handlers for non-Microsoft startup bloat, disables balloon tips, and eliminates Explorer's 10-second startup delay.",
            category: TweakCategory::StorageBoot,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let serialize_zero = matches!(
            registry::read_value(RegHive::Hkcu, EXPLORER_SERIALIZE_PATH, "StartupDelayInMSec"),
            Ok(Some(RegValue::Dword(0)))
        );
        let balloon_zero = matches!(
            registry::read_value(RegHive::Hkcu, EXPLORER_ADVANCED_PATH, "EnableBalloonTips"),
            Ok(Some(RegValue::Dword(0)))
        );

        match (serialize_zero, balloon_zero) {
            (true, true) => TweakState::Applied,
            (true, false) | (false, true) => TweakState::Partial,
            (false, false) => TweakState::NotApplied,
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = vec![
            reg_set_diff(
                RegHive::Hkcu,
                EXPLORER_SERIALIZE_PATH,
                "StartupDelayInMSec",
                RegValue::Dword(0),
            ),
            reg_set_diff(
                RegHive::Hkcu,
                EXPLORER_ADVANCED_PATH,
                "EnableBalloonTips",
                RegValue::Dword(0),
            ),
        ];
        items.extend(collect_startup_audit_notes());
        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            reg_delete_diff(RegHive::Hkcu, EXPLORER_SERIALIZE_PATH, "StartupDelayInMSec"),
            reg_delete_diff(RegHive::Hkcu, EXPLORER_ADVANCED_PATH, "EnableBalloonTips"),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gg_opt_sysinfo::GpuVendor;
    use std::collections::HashSet;

    fn mock_sys(ram_gb: u64, is_laptop: bool, has_nvme: bool) -> SystemContext {
        SystemContext {
            os_build: 22631,
            display_version: "23H2".into(),
            is_win11: true,
            total_ram_gb: ram_gb,
            cpu_logical_cores: 16,
            is_laptop,
            has_nvme,
            gpu_vendor: GpuVendor::Nvidia,
            gpu_subkey: None,
            is_admin: true,
            cpu_name: "Test CPU".into(),
        }
    }

    #[test]
    fn module_count_numbers_and_unique_ids() {
        let list = tweaks();
        assert_eq!(list.len(), 5, "Module 6 must export exactly 5 tweaks");

        let mut ids = HashSet::new();
        let mut nums = Vec::new();
        for t in &list {
            let m = t.meta();
            assert_eq!(m.category, TweakCategory::StorageBoot);
            assert!(ids.insert(m.id), "Duplicate tweak id: {}", m.id);
            nums.push(m.number);
        }
        assert_eq!(nums, vec![48, 49, 50, 51, 52]);
        assert_eq!(
            list.iter().map(|t| t.meta().id).collect::<Vec<_>>(),
            vec![
                "storage_nvme_apst_aspm",
                "storage_ntfs_write_amp",
                "storage_ssd_trim_smart",
                "storage_fast_startup_hiber",
                "storage_autoruns_startup",
            ]
        );
    }

    #[test]
    fn nvme_guard_triggers_on_laptop_or_missing_nvme() {
        let tweak = NvmeApstAspmTweak;
        assert!(tweak.check_hardware_guard(&mock_sys(32, false, true)).is_none());
        assert!(tweak.check_hardware_guard(&mock_sys(32, true, true)).is_some());
        assert!(tweak.check_hardware_guard(&mock_sys(32, false, false)).is_some());
    }

    #[test]
    fn ntfs_memory_usage_respects_16gb_threshold() {
        let tweak = NtfsWriteAmpTweak;
        let low_ram_plan = tweak.plan_apply(&mock_sys(8, false, true));
        assert!(low_ram_plan
            .iter()
            .any(|d| matches!(d.op, TweakOp::Note { .. })));

        let high_ram_plan = tweak.plan_apply(&mock_sys(32, false, true));
        assert!(high_ram_plan.iter().any(|d| matches!(
            &d.op,
            TweakOp::FsUtil { args, .. }
                if args.as_slice() == ["behavior", "set", "MemoryUsage", "2"]
        )));
    }

    #[test]
    fn parse_powercfg_ac_index_handles_enum_and_range_outputs() {
        let enum_out = "\
Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)
  Subgroup GUID: 501a4d13-42af-4429-9fd1-a8218c268e20  (PCI Express)
    Power Setting GUID: ee12f906-d277-404b-b6da-e5fa1a576df5
      Possible Setting Index: 000
      Possible Setting Index: 001
    Current AC Power Setting Index: 0x00000001
    Current DC Power Setting Index: 0x00000002
";
        assert_eq!(parse_powercfg_ac_index(enum_out), Some(1));

        let range_out = "\
      Minimum Possible Setting: 0x00000000
      Maximum Possible Setting: 0x0000ea60
      Possible Settings increment: 0x00000001
    Current AC Power Setting Index: 0x000000c8
    Current DC Power Setting Index: 0x00000064
";
        assert_eq!(parse_powercfg_ac_index(range_out), Some(0xc8));
    }

    #[test]
    fn parse_reg_query_and_microsoft_filter_work() {
        let sample = "\
HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Run
    SecurityHealth    REG_EXPAND_SZ    %windir%\\system32\\SecurityHealthSystray.exe
    Discord    REG_SZ    \"C:\\Users\\user\\AppData\\Local\\Discord\\Update.exe\"
";
        let parsed = parse_reg_query_values(sample);
        assert_eq!(parsed.len(), 2);
        assert!(is_microsoft_startup_entry(&parsed[0].0, &parsed[0].2));
        assert!(!is_microsoft_startup_entry(&parsed[1].0, &parsed[1].2));
    }
}
