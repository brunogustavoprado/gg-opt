use gg_opt_core::{
    DeclarativeTweak, DiffItem, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory, TweakMeta,
    TweakOp, TweakState,
};
use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::registry::{enum_subkeys, read_value, RegHive, RegValue};

const ALL_PROFILES: &[ProfileTier] = &[
    ProfileTier::Safe,
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const ADVANCED_PROFILES: &[ProfileTier] = &[
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const TCPIP_INTERFACES_KEY: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";

fn reg_dword(
    hive: RegHive,
    path: &'static str,
    name: &'static str,
    apply: u32,
    revert: Option<u32>,
) -> Rule {
    Rule::Reg {
        hive,
        path,
        name,
        apply_value: RegValue::Dword(apply),
        revert_value: revert.map(RegValue::Dword),
    }
}

fn task_disable(path: &'static str) -> Rule {
    Rule::Task {
        path,
        disable_on_apply: true,
    }
}

fn guard_stornvme_idle_off(ctx: &SystemContext) -> Option<String> {
    if ctx.is_laptop {
        return Some(
            "Blocked on battery-powered laptops to preserve battery life and thermal headroom."
                .to_string(),
        );
    }
    if !ctx.has_nvme {
        return Some("No NVMe storage controller detected on this system.".to_string());
    }
    None
}

fn reg_value_has_non_empty_ip(val: &RegValue) -> bool {
    let is_valid_ip_str = |s: &str| {
        let trimmed = s.trim();
        !trimmed.is_empty() && trimmed != "0.0.0.0"
    };

    match val {
        RegValue::Sz(s) | RegValue::ExpandSz(s) => is_valid_ip_str(s),
        // REG_MULTI_SZ (used for Tcpip\...\IPAddress) is read as raw UTF-16LE bytes by `read_value`.
        RegValue::Binary(bytes) => {
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let decoded = String::from_utf16_lossy(&units);
            decoded.split('\0').any(is_valid_ip_str)
        }
        _ => false,
    }
}

fn active_tcpip_interface_paths() -> Vec<String> {
    let Ok(subkeys) = enum_subkeys(RegHive::Hklm, TCPIP_INTERFACES_KEY) else {
        return Vec::new();
    };

    let mut active = Vec::new();
    for sub in subkeys {
        let iface_path = format!(r"{TCPIP_INTERFACES_KEY}\{sub}");
        let has_dhcp = read_value(RegHive::Hklm, &iface_path, "DhcpIPAddress")
            .ok()
            .flatten()
            .as_ref()
            .is_some_and(reg_value_has_non_empty_ip);
        let has_static = read_value(RegHive::Hklm, &iface_path, "IPAddress")
            .ok()
            .flatten()
            .as_ref()
            .is_some_and(reg_value_has_non_empty_ip);

        if has_dhcp || has_static {
            active.push(iface_path);
        }
    }
    active
}

fn read_dword_display(hive: RegHive, path: &str, name: &str) -> String {
    read_value(hive, path, name)
        .ok()
        .flatten()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "<unset>".to_string())
}

struct TcpNagleInterfacesTweak;

impl Tweak for TcpNagleInterfacesTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "reg_tcp_nagle_interfaces",
            number: 70,
            name: "TCP Nagle & Delayed-ACK Disable (Active Interfaces)",
            summary: "Enumerates active Tcpip\\Parameters\\Interfaces with a valid DhcpIPAddress or IPAddress and sets TcpAckFrequency=1 and TCPNoDelay=1.",
            category: TweakCategory::RegeditNetStorage,
            risk: RiskLevel::Advanced,
            profiles: ADVANCED_PROFILES,
            requires_reboot: true,
            warning: Some(
                "Disabling Nagle and delayed ACKs lowers interactive/gaming TCP latency at a minor packet-overhead cost.",
            ),
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let interfaces = active_tcpip_interface_paths();
        if interfaces.is_empty() {
            return TweakState::NotApplied;
        }

        let total_checks = interfaces.len() * 2;
        let mut matched = 0usize;

        for path in &interfaces {
            for name in ["TcpAckFrequency", "TCPNoDelay"] {
                if let Ok(Some(RegValue::Dword(1))) = read_value(RegHive::Hklm, path, name) {
                    matched += 1;
                }
            }
        }

        if matched == total_checks {
            TweakState::Applied
        } else if matched == 0 {
            TweakState::NotApplied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let interfaces = active_tcpip_interface_paths();
        let mut items = Vec::with_capacity(interfaces.len() * 2);

        for path in interfaces {
            for name in ["TcpAckFrequency", "TCPNoDelay"] {
                let target_val = RegValue::Dword(1);
                items.push(DiffItem {
                    target: format!(r"HKLM\{path}\{name}"),
                    before: read_dword_display(RegHive::Hklm, &path, name),
                    after: target_val.to_string(),
                    op: TweakOp::RegSet {
                        hive: RegHive::Hklm,
                        path: path.clone(),
                        name: name.to_string(),
                        value: target_val,
                    },
                });
            }
        }

        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let interfaces = active_tcpip_interface_paths();
        let mut items = Vec::with_capacity(interfaces.len() * 2);

        for path in interfaces {
            for name in ["TcpAckFrequency", "TCPNoDelay"] {
                items.push(DiffItem {
                    target: format!(r"HKLM\{path}\{name}"),
                    before: read_dword_display(RegHive::Hklm, &path, name),
                    after: "<deleted>".to_string(),
                    op: TweakOp::RegDeleteValue {
                        hive: RegHive::Hklm,
                        path: path.clone(),
                        name: name.to_string(),
                    },
                });
            }
        }

        items
    }
}

pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        // #69 AFD UDP Fast-Path & NIC Buffer Bypass
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_afd_udp_fastpath",
                number: 69,
                name: "AFD UDP Fast-Path & NIC Buffer Bypass",
                summary: "Sets FastSendDatagramThreshold=1500, FastCopyReceiveThreshold=1500, and DoNotHoldNicBuffers=1 under AFD\\Parameters to streamline UDP fast-path I/O.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: true,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\AFD\Parameters",
                    "FastSendDatagramThreshold",
                    1500,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\AFD\Parameters",
                    "FastCopyReceiveThreshold",
                    1500,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\AFD\Parameters",
                    "DoNotHoldNicBuffers",
                    1,
                    None,
                ),
            ],
            guard: None,
        }),
        // #70 TCP Nagle & Delayed-ACK Disable (Active Interfaces)
        Box::new(TcpNagleInterfacesTweak),
        // #71 DNS Client Negative Cache Disable
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_dnscache_no_negative",
                number: 71,
                name: "DNS Client Negative Cache Disable",
                summary: "Sets MaxNegativeCacheTtl=0 and NetFailureCacheTime=0 in Dnscache\\Parameters so transient DNS lookup failures are not cached.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\Dnscache\Parameters",
                    "MaxNegativeCacheTtl",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\Dnscache\Parameters",
                    "NetFailureCacheTime",
                    0,
                    None,
                ),
            ],
            guard: None,
        }),
        // #72 SMB Lanman Workstation & Server Performance
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_smb_lanman_perf",
                number: 72,
                name: "SMB Lanman Workstation & Server Throughput",
                summary: "Disables SMB bandwidth throttling, enables Large MTU on LanmanWorkstation, and raises IRPStackSize=32 and SizReqBuf=16384 on LanmanServer.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: true,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters",
                    "DisableBandwidthThrottling",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\LanmanWorkstation\Parameters",
                    "DisableLargeMtu",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\LanmanServer\Parameters",
                    "IRPStackSize",
                    32,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Services\LanmanServer\Parameters",
                    "SizReqBuf",
                    16384,
                    None,
                ),
            ],
            guard: None,
        }),
        // #73 NTFS Modern LastAccess Bitmask & MFT Zone
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_ntfs_modern_bitmask",
                number: 73,
                name: "NTFS Modern LastAccess Bitmask & MFT Zone",
                summary: "Sets NtfsDisableLastAccessUpdate=0x80000001 (system-managed disabled), NtfsMftZoneReservation=2, and DontVerifyRandomDrivers=1 under Control\\FileSystem.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: true,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\FileSystem",
                    "NtfsDisableLastAccessUpdate",
                    0x8000_0001,
                    Some(0x8000_0002),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\FileSystem",
                    "NtfsMftZoneReservation",
                    2,
                    Some(1),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\FileSystem",
                    "DontVerifyRandomDrivers",
                    1,
                    None,
                ),
            ],
            guard: None,
        }),
        // #74 NVMe StorNVMe Idle Power Mode Disable
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_stornvme_idle_off",
                number: 74,
                name: "NVMe StorNVMe Idle Power Mode Disable",
                summary: "Sets IdlePowerMode=0 under stornvme\\Parameters\\Device to eliminate NVMe autonomous idle power-state wake latency on desktop NVMe systems.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Advanced,
                profiles: ADVANCED_PROFILES,
                requires_reboot: true,
                warning: Some(
                    "Slightly increases idle NVMe power draw and temperature; guarded on laptops and non-NVMe systems.",
                ),
            },
            rules: vec![reg_dword(
                RegHive::Hklm,
                r"SYSTEM\CurrentControlSet\Services\stornvme\Parameters\Device",
                "IdlePowerMode",
                0,
                None,
            )],
            guard: Some(guard_stornvme_idle_off),
        }),
        // #75 StorPort Storage Telemetry Disable
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_storport_telemetry_off",
                number: 75,
                name: "StorPort Storage Telemetry Disable",
                summary: "Disables TelemetryPerformanceEnabled, TelemetryErrorDataEnabled, and TelemetryDeviceHealthEnabled under Control\\StorPort.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: true,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\StorPort",
                    "TelemetryPerformanceEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\StorPort",
                    "TelemetryErrorDataEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\StorPort",
                    "TelemetryDeviceHealthEnabled",
                    0,
                    None,
                ),
            ],
            guard: None,
        }),
        // #76 Prefetcher & BootTrace Disable (SSD)
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_prefetch_ssd_off",
                number: 76,
                name: "Prefetcher & BootTrace Disable (SSD)",
                summary: "Sets EnablePrefetcher=0 and EnableBootTrace=0 under PrefetchParameters to stop unnecessary prefetch background I/O on SSDs.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: true,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management\PrefetchParameters",
                    "EnablePrefetcher",
                    0,
                    Some(3),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management\PrefetchParameters",
                    "EnableBootTrace",
                    0,
                    Some(0),
                ),
            ],
            guard: None,
        }),
        // #77 Lock Screen & Touch Keyboard Auto-Invoke Disable
        // Note: Explicitly preserves TextInputHost.exe so Win+V clipboard history and Win+. emoji picker keep working.
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_lockscreen_tabtip_off",
                number: 77,
                name: "Lock Screen & Touch Keyboard Auto-Invoke Disable",
                summary: "Disables the Windows Lock Screen policy and TabletTip desktop auto-invoke while explicitly preserving TextInputHost.exe for Win+V and Win+.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\Personalization",
                    "NoLockScreen",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\TabletTip\1.7",
                    "EnableDesktopModeAutoInvoke",
                    0,
                    None,
                ),
            ],
            guard: None,
        }),
        // #78 Windows Update Wake-from-Sleep & Reboot Task Disable
        Box::new(DeclarativeTweak {
            meta: TweakMeta {
                id: "reg_wu_no_sleep_wake",
                number: 78,
                name: "Windows Update Sleep-Wake & Reboot Task Disable",
                summary: "Sets AUPowerManagement=0 under WindowsUpdate\\AU policy and disables the UpdateOrchestrator\\Reboot scheduled task.",
                category: TweakCategory::RegeditNetStorage,
                risk: RiskLevel::Safe,
                profiles: ALL_PROFILES,
                requires_reboot: false,
                warning: None,
            },
            rules: vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU",
                    "AUPowerManagement",
                    0,
                    None,
                ),
                task_disable(r"\Microsoft\Windows\UpdateOrchestrator\Reboot"),
            ],
            guard: None,
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use gg_opt_sysinfo::GpuVendor;
    use std::collections::HashSet;

    fn sample_ctx(is_laptop: bool, has_nvme: bool) -> SystemContext {
        SystemContext {
            os_build: 22631,
            display_version: "23H2".to_string(),
            is_win11: true,
            total_ram_gb: 32,
            cpu_logical_cores: 16,
            is_laptop,
            has_nvme,
            gpu_vendor: GpuVendor::Nvidia,
            gpu_subkey: None,
            is_admin: true,
            cpu_name: "Test CPU".to_string(),
        }
    }

    #[test]
    fn m9_regedit_net_storage_catalog_integrity() {
        let items = tweaks();
        assert_eq!(items.len(), 10, "Module 9 must provide exactly 10 tweaks");

        let mut ids = HashSet::new();
        let mut numbers = Vec::new();

        for t in &items {
            let m = t.meta();
            assert_eq!(m.category, TweakCategory::RegeditNetStorage);
            assert!(ids.insert(m.id), "Duplicate tweak id: {}", m.id);
            numbers.push(m.number);
        }

        numbers.sort_unstable();
        let expected: Vec<u16> = (69..=78).collect();
        assert_eq!(numbers, expected, "Tool numbers must cover 69..=78");
    }

    #[test]
    fn stornvme_guard_blocks_laptop_and_non_nvme() {
        assert!(guard_stornvme_idle_off(&sample_ctx(true, true)).is_some());
        assert!(guard_stornvme_idle_off(&sample_ctx(false, false)).is_some());
        assert!(guard_stornvme_idle_off(&sample_ctx(false, true)).is_none());
    }

    #[test]
    fn ip_filter_accepts_valid_sz_and_multisz_and_rejects_empty() {
        assert!(reg_value_has_non_empty_ip(&RegValue::Sz(
            "192.168.1.50".to_string()
        )));
        assert!(!reg_value_has_non_empty_ip(&RegValue::Sz(String::new())));
        assert!(!reg_value_has_non_empty_ip(&RegValue::Sz(
            "0.0.0.0".to_string()
        )));

        let multi_sz_valid: Vec<u8> = "10.0.0.12\0\0"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert!(reg_value_has_non_empty_ip(&RegValue::Binary(
            multi_sz_valid
        )));

        let multi_sz_zero: Vec<u8> = "0.0.0.0\0\0"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert!(!reg_value_has_non_empty_ip(&RegValue::Binary(
            multi_sz_zero
        )));
    }
}
