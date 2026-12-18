use gg_opt_core::{
    DeclarativeTweak, DiffItem, GuardFn, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory,
    TweakMeta, TweakOp, TweakState,
};
use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::commands::run_hidden;
use gg_opt_win32::registry::{RegHive, RegValue};
use gg_opt_win32::services::ServiceStartType;

const PROFILES_ALL: &[ProfileTier] = &[
    ProfileTier::Safe,
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const PROFILES_GAMING: &[ProfileTier] = &[
    ProfileTier::Gamer,
    ProfileTier::ProLinuxMinimal,
    ProfileTier::Extreme,
];

const PROFILES_LEAN: &[ProfileTier] = &[ProfileTier::ProLinuxMinimal, ProfileTier::Extreme];

const PROFILES_EXTREME: &[ProfileTier] = &[ProfileTier::Extreme];

const SUB_PROCESSOR_GUID: &str = "54533251-82be-4824-96c1-47b60b740d00";
const SUB_INTSTEER_GUID: &str = "48672f38-7a9a-4bb2-8bf8-3d85be19de4e";
const SUB_SLEEP_GUID: &str = "238c9fa8-0aad-41ed-83f4-97be242c8f20";

const DISM_OPTIONAL_FEATURES_APPLY_PS: &str = "\
foreach ($f in @('Printing-XPSServices-Features','WorkFolders-Client','SMB1Protocol','MicrosoftWindowsPowerShellV2Root','MSRDC-Infrastructure')) { \
    $feat = Get-WindowsOptionalFeature -Online -FeatureName $f -ErrorAction SilentlyContinue; \
    if ($feat -and $feat.State -eq 'Enabled') { \
        Disable-WindowsOptionalFeature -Online -FeatureName $f -NoRestart -ErrorAction SilentlyContinue | Out-Null \
    } \
}";

const DISM_OPTIONAL_FEATURES_REVERT_PS: &str = "\
foreach ($f in @('Printing-XPSServices-Features','WorkFolders-Client','SMB1Protocol','MicrosoftWindowsPowerShellV2Root','MSRDC-Infrastructure')) { \
    $feat = Get-WindowsOptionalFeature -Online -FeatureName $f -ErrorAction SilentlyContinue; \
    if ($feat -and $feat.State -eq 'Disabled') { \
        Enable-WindowsOptionalFeature -Online -FeatureName $f -NoRestart -ErrorAction SilentlyContinue | Out-Null \
    } \
}";

const DISM_CAPABILITIES_STRIP_PS: &str = "\
Get-WindowsCapability -Online | Where-Object { $_.State -eq 'Installed' -and ($_.Name -like 'MathRecognizer*' -or $_.Name -like 'App.StepsRecorder*' -or $_.Name -like 'Microsoft.Windows.PowerShell.ISE*' -or $_.Name -like 'Microsoft.Windows.WordPad*' -or $_.Name -like 'Browser.InternetExplorer*' -or $_.Name -like 'Print.Fax.Scan*') } | Remove-WindowsCapability -Online -ErrorAction SilentlyContinue | Out-Null";

macro_rules! etw_rule {
    ($logger:literal) => {
        Rule::Reg {
            hive: RegHive::Hklm,
            path: concat!(r"SYSTEM\CurrentControlSet\Control\WMI\Autologger\", $logger),
            name: "Start",
            apply_value: RegValue::Dword(0),
            revert_value: Some(RegValue::Dword(1)),
        }
    };
}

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

fn reg_sz(
    hive: RegHive,
    path: &'static str,
    name: &'static str,
    apply: &str,
    revert: Option<&str>,
) -> Rule {
    Rule::Reg {
        hive,
        path,
        name,
        apply_value: RegValue::Sz(String::from(apply)),
        revert_value: revert.map(|s| RegValue::Sz(String::from(s))),
    }
}

fn svc_disable(name: &'static str, revert_start: ServiceStartType) -> Rule {
    Rule::Service {
        name,
        apply_start: ServiceStartType::Disabled,
        revert_start,
    }
}

fn guard_laptop_wifi_diag(ctx: &SystemContext) -> Option<String> {
    if ctx.is_laptop {
        Some(
            "Laptop detected: disabling WiFiSession and RadioMgr ETW AutoLoggers removes wireless/radio diagnostic traces when troubleshooting Wi-Fi drops."
                .to_string(),
        )
    } else {
        None
    }
}

fn guard_laptop_epp(ctx: &SystemContext) -> Option<String> {
    if ctx.is_laptop {
        Some(
            "Laptop battery detected: forcing HWP EPP = 0 on AC keeps CPU frequencies aggressive while plugged in and can raise fan noise and temperatures."
                .to_string(),
        )
    } else {
        None
    }
}

fn guard_laptop_sleep(ctx: &SystemContext) -> Option<String> {
    if ctx.is_laptop {
        Some(
            "Laptop detected: disabling Hybrid Sleep, Away Mode, and RTC wake timers on AC prevents scheduled wake events and hybrid hibernate state."
                .to_string(),
        )
    } else {
        None
    }
}

/// Parses the Current AC Power Setting Index from `powercfg /q` output.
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
    let output = run_hidden(
        "powercfg.exe",
        &["/q", "SCHEME_CURRENT", sub_guid, setting_guid],
    )
    .ok()?;
    parse_powercfg_ac_index(&output)
}

#[derive(Clone, Copy)]
struct PowerSettingSpec {
    subgroup_guid: &'static str,
    setting_guid: &'static str,
    alias: &'static str,
    apply_ac: u32,
    revert_ac: u32,
}

struct PowerCfgTweak {
    meta: TweakMeta,
    settings: &'static [PowerSettingSpec],
    guard: Option<GuardFn>,
}

impl Tweak for PowerCfgTweak {
    fn meta(&self) -> TweakMeta {
        self.meta.clone()
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        self.guard.and_then(|g| g(ctx))
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let mut checked = 0usize;
        let mut matched = 0usize;

        for spec in self.settings {
            if let Some(cur) = query_power_setting_ac(spec.subgroup_guid, spec.setting_guid) {
                checked += 1;
                if cur == spec.apply_ac {
                    matched += 1;
                }
            }
        }

        if checked == 0 || matched == 0 {
            TweakState::NotApplied
        } else if matched == self.settings.len() && checked == self.settings.len() {
            TweakState::Applied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::with_capacity(self.settings.len() + 1);
        for spec in self.settings {
            let before = query_power_setting_ac(spec.subgroup_guid, spec.setting_guid)
                .map(|v| format!("AC: {v}"))
                .unwrap_or_else(|| "Current AC index".to_string());
            let val_str = spec.apply_ac.to_string();
            items.push(DiffItem {
                target: format!("powercfg ({} = {})", spec.alias, spec.apply_ac),
                before,
                after: format!("AC: {}", spec.apply_ac),
                op: TweakOp::PowerCfg {
                    args: vec![
                        "/setacvalueindex".to_string(),
                        "SCHEME_CURRENT".to_string(),
                        spec.subgroup_guid.to_string(),
                        spec.setting_guid.to_string(),
                        val_str,
                    ],
                    description: format!("Set {} AC index to {}", spec.alias, spec.apply_ac),
                },
            });
        }
        items.push(DiffItem {
            target: "powercfg (/setactive SCHEME_CURRENT)".to_string(),
            before: "Pending power scheme changes".to_string(),
            after: "SCHEME_CURRENT active".to_string(),
            op: TweakOp::PowerCfg {
                args: vec!["/setactive".to_string(), "SCHEME_CURRENT".to_string()],
                description: "Re-activate current power scheme to apply changes".to_string(),
            },
        });
        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items = Vec::with_capacity(self.settings.len() + 1);
        for spec in self.settings {
            let before = query_power_setting_ac(spec.subgroup_guid, spec.setting_guid)
                .map(|v| format!("AC: {v}"))
                .unwrap_or_else(|| "Modified AC index".to_string());
            let val_str = spec.revert_ac.to_string();
            items.push(DiffItem {
                target: format!("powercfg ({} = {})", spec.alias, spec.revert_ac),
                before,
                after: format!("AC: {}", spec.revert_ac),
                op: TweakOp::PowerCfg {
                    args: vec![
                        "/setacvalueindex".to_string(),
                        "SCHEME_CURRENT".to_string(),
                        spec.subgroup_guid.to_string(),
                        spec.setting_guid.to_string(),
                        val_str,
                    ],
                    description: format!("Restore {} AC index to {}", spec.alias, spec.revert_ac),
                },
            });
        }
        items.push(DiffItem {
            target: "powercfg (/setactive SCHEME_CURRENT)".to_string(),
            before: "Pending power scheme changes".to_string(),
            after: "SCHEME_CURRENT active".to_string(),
            op: TweakOp::PowerCfg {
                args: vec!["/setactive".to_string(), "SCHEME_CURRENT".to_string()],
                description: "Re-activate current power scheme to apply restored values"
                    .to_string(),
            },
        });
        items
    }
}

const HWP_EPP_SETTINGS: &[PowerSettingSpec] = &[PowerSettingSpec {
    subgroup_guid: SUB_PROCESSOR_GUID,
    setting_guid: "36687f9e-e3a5-4dbf-b1dc-15eb381c6863",
    alias: "PERFEPP",
    apply_ac: 0,
    revert_ac: 50,
}];

const BOOST_ROCKET_SETTINGS: &[PowerSettingSpec] = &[
    PowerSettingSpec {
        subgroup_guid: SUB_PROCESSOR_GUID,
        setting_guid: "45bcc044-d885-43e2-8605-ee0ec6e96b59",
        alias: "PERFBOOSTPOL",
        apply_ac: 100,
        revert_ac: 60,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_PROCESSOR_GUID,
        setting_guid: "06cadf0e-64ed-448a-8927-ce7bf90eb35d",
        alias: "PERFINCTHRESHOLD",
        apply_ac: 10,
        revert_ac: 30,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_PROCESSOR_GUID,
        setting_guid: "12a0ab44-fe28-4fa9-b3bd-4b64f44960a6",
        alias: "PERFDECTHRESHOLD",
        apply_ac: 5,
        revert_ac: 10,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_PROCESSOR_GUID,
        setting_guid: "465e1f50-b610-473a-ab58-00d1077dc418",
        alias: "PERFINCPOL",
        apply_ac: 2,
        revert_ac: 1,
    },
];

const LATENCY_HINT_SETTINGS: &[PowerSettingSpec] = &[
    PowerSettingSpec {
        subgroup_guid: SUB_PROCESSOR_GUID,
        setting_guid: "619b7505-003b-4e82-b7a6-4dd29c300971",
        alias: "LATENCYHINTPERF",
        apply_ac: 100,
        revert_ac: 0,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_PROCESSOR_GUID,
        setting_guid: "616cdaa5-695e-4545-97ad-97dc2d1bdd88",
        alias: "LATENCYHINTUNPARK",
        apply_ac: 100,
        revert_ac: 0,
    },
];

const INTSTEER_LOCK_SETTINGS: &[PowerSettingSpec] = &[
    PowerSettingSpec {
        subgroup_guid: SUB_INTSTEER_GUID,
        setting_guid: "2bfc24f9-5ea2-4801-8213-3dbae01aa39d",
        alias: "INTSTEER_MODE",
        apply_ac: 4,
        revert_ac: 0,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_INTSTEER_GUID,
        setting_guid: "d6ba4903-386f-4c2c-8adb-5c21b3328d25",
        alias: "INTSTEER_UNPARKTIME",
        apply_ac: 0,
        revert_ac: 100,
    },
];

const SLEEP_CLEAN_SETTINGS: &[PowerSettingSpec] = &[
    PowerSettingSpec {
        subgroup_guid: SUB_SLEEP_GUID,
        setting_guid: "94ac6d29-73ce-41a6-809f-6363ba21b47e",
        alias: "HYBRIDSLEEP",
        apply_ac: 0,
        revert_ac: 1,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_SLEEP_GUID,
        setting_guid: "25dfa149-5dd1-4736-b5ab-e8a37b5b8187",
        alias: "AWAYMODE",
        apply_ac: 0,
        revert_ac: 0,
    },
    PowerSettingSpec {
        subgroup_guid: SUB_SLEEP_GUID,
        setting_guid: "bd3b718a-0680-4d9d-8ab2-e1d2b4ac806d",
        alias: "RTCWAKE",
        apply_ac: 0,
        revert_ac: 1,
    },
];

#[allow(clippy::too_many_arguments)]
fn declarative_tweak(
    id: &'static str,
    number: u16,
    name: &'static str,
    summary: &'static str,
    risk: RiskLevel,
    profiles: &'static [ProfileTier],
    requires_reboot: bool,
    warning: Option<&'static str>,
    guard: Option<GuardFn>,
    rules: Vec<Rule>,
) -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id,
            number,
            name,
            summary,
            category: TweakCategory::LinuxLeanDeep,
            risk,
            profiles,
            requires_reboot,
            warning,
        },
        rules,
        guard,
    })
}

fn powercfg_tweak(
    id: &'static str,
    number: u16,
    name: &'static str,
    summary: &'static str,
    risk: RiskLevel,
    profiles: &'static [ProfileTier],
    warning: Option<&'static str>,
    guard: Option<GuardFn>,
    settings: &'static [PowerSettingSpec],
) -> Box<dyn Tweak> {
    Box::new(PowerCfgTweak {
        meta: TweakMeta {
            id,
            number,
            name,
            summary,
            category: TweakCategory::LinuxLeanDeep,
            risk,
            profiles,
            requires_reboot: false,
            warning,
        },
        settings,
        guard,
    })
}

/// Returns all Module 10 (Linux-Lean & AutoLoggers) tweaks (#79 through #100).
pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        // #79 ETW AutoLoggers: Telemetry & SQM
        declarative_tweak(
            "etw_autologger_telemetry",
            79,
            "ETW AutoLoggers: Telemetry & SQM Disabler",
            "Disables DiagTrack, SQM, DiagLog, WdiContextLog, and DataMarket ETW AutoLogger sessions at boot.",
            RiskLevel::Safe,
            PROFILES_ALL,
            true,
            None,
            None,
            vec![
                etw_rule!("AutoLogger-Diagtrack-Listener"),
                etw_rule!("Diagtrack-Listener"),
                etw_rule!("SQMLogger"),
                etw_rule!("DiagLog"),
                etw_rule!("WdiContextLog"),
                etw_rule!("DataMarket"),
            ],
        ),
        // #80 ETW AutoLoggers: Kernel & Boot Trace
        declarative_tweak(
            "etw_autologger_kernel_boot",
            80,
            "ETW AutoLoggers: Kernel & Boot Trace Disabler",
            "Disables Circular Kernel Context Logger, ReadyBoot, CloudExperienceHostOobe, and Windows Setup ETW boot loggers.",
            RiskLevel::Safe,
            PROFILES_ALL,
            true,
            None,
            None,
            vec![
                etw_rule!("Circular Kernel Context Logger"),
                etw_rule!("ReadyBoot"),
                etw_rule!("CloudExperienceHostOobe"),
                etw_rule!("Microsoft-Windows-Setup"),
            ],
        ),
        // #81 ETW AutoLoggers: Network, NTFS & Spooler
        declarative_tweak(
            "etw_autologger_net_fs",
            81,
            "ETW AutoLoggers: Network, NTFS & Spooler Disabler",
            "Disables LwtNetLog, NetCore, NtfsLog, SpoolerLogger, and AppModel ETW AutoLogger sessions.",
            RiskLevel::Safe,
            PROFILES_ALL,
            true,
            None,
            None,
            vec![
                etw_rule!("LwtNetLog"),
                etw_rule!("NetCore"),
                etw_rule!("NtfsLog"),
                etw_rule!("SpoolerLogger"),
                etw_rule!("AppModel"),
            ],
        ),
        // #82 ETW AutoLoggers: RDP, Face & Power Study
        declarative_tweak(
            "etw_autologger_rdp_face_power",
            82,
            "ETW AutoLoggers: RDP, Face & Power Study Disabler",
            "Disables RDP graphics trace, Windows Hello Face telemetry/unlock loggers, and ScreenOnPowerStudyTraceSession.",
            RiskLevel::Safe,
            PROFILES_ALL,
            true,
            None,
            None,
            vec![
                etw_rule!("Microsoft-Windows-Rdp-Graphics-RdpIdd-Trace"),
                etw_rule!("FaceRecoTel"),
                etw_rule!("FaceUnlock"),
                etw_rule!("ScreenOnPowerStudyTraceSession"),
            ],
        ),
        // #83 ETW AutoLoggers: Wi-Fi, Radio & UBPM (Advanced)
        declarative_tweak(
            "etw_autologger_advanced",
            83,
            "ETW AutoLoggers: Wi-Fi, Radio & UBPM Disabler",
            "Disables WiFiSession, RadioMgr, and Unified Background Process Manager (UBPM) ETW trace sessions.",
            RiskLevel::Advanced,
            PROFILES_LEAN,
            true,
            Some(
                "Disables Wi-Fi, Radio Manager, and UBPM ETW trace loggers, which reduces wireless and power-event diagnostic visibility on laptops.",
            ),
            Some(guard_laptop_wifi_diag),
            vec![
                etw_rule!("WiFiSession"),
                etw_rule!("RadioMgr"),
                etw_rule!("UBPM"),
            ],
        ),
        // #84 PowerCfg: Hardware P-States EPP = 0 (AC)
        powercfg_tweak(
            "pwr_hwp_epp_zero",
            84,
            "PowerCfg: HWP Energy Performance Preference = 0 (AC)",
            "Sets Intel/AMD HWP PERFEPP to 0% (maximum performance bias) on AC power and re-activates SCHEME_CURRENT.",
            RiskLevel::Safe,
            PROFILES_ALL,
            None,
            Some(guard_laptop_epp),
            HWP_EPP_SETTINGS,
        ),
        // #85 PowerCfg: Rocket Boost & Ramp Thresholds
        powercfg_tweak(
            "pwr_boost_rocket",
            85,
            "PowerCfg: Rocket Boost & Aggressive Ramp Thresholds",
            "Sets PERFBOOSTPOL=100, PERFINCTHRESHOLD=10, PERFDECTHRESHOLD=5, and PERFINCPOL=2 (Rocket) on AC power.",
            RiskLevel::Safe,
            PROFILES_ALL,
            None,
            None,
            BOOST_ROCKET_SETTINGS,
        ),
        // #86 PowerCfg: Latency Hint Perf & Unpark = 100
        powercfg_tweak(
            "pwr_latency_hint_100",
            86,
            "PowerCfg: Latency Sensitivity Hint Perf & Unpark = 100",
            "Sets LATENCYHINTPERF=100 and LATENCYHINTUNPARK=100 on AC so latency-sensitive workloads immediately scale and unpark cores.",
            RiskLevel::Safe,
            PROFILES_ALL,
            None,
            None,
            LATENCY_HINT_SETTINGS,
        ),
        // #87 PowerCfg: Interrupt Steering Lock Routing
        powercfg_tweak(
            "pwr_interrupt_steering_lock",
            87,
            "PowerCfg: Interrupt Steering Lock Routing",
            "Sets SUB_INTSTEER MODE=4 (Lock Routing) and UNPARKTIME=0 on AC to reduce cross-core interrupt migration.",
            RiskLevel::Advanced,
            PROFILES_GAMING,
            Some(
                "Locks interrupt steering routing on AC power; benchmark frame times if using asymmetric hybrid P/E-core CPUs.",
            ),
            None,
            INTSTEER_LOCK_SETTINGS,
        ),
        // #88 PowerCfg: Clean Desktop Sleep (No Hybrid/Away/RTC)
        powercfg_tweak(
            "pwr_sleep_clean_desktop",
            88,
            "PowerCfg: Clean Desktop Sleep (Disable Hybrid/Away/RTC)",
            "Disables Hybrid Sleep, Away Mode, and RTC wake timers on AC power to eliminate spurious background wakeups.",
            RiskLevel::Safe,
            PROFILES_ALL,
            Some(
                "On laptops, disabling Hybrid Sleep and RTC wake timers prevents scheduled wakeups and hybrid hibernate state while on AC power.",
            ),
            Some(guard_laptop_sleep),
            SLEEP_CLEAN_SETTINGS,
        ),
        // #89 Services Tier 1: 100% Safe Background Bloat
        declarative_tweak(
            "svc_tier1_safe_18",
            89,
            "Services Tier 1: Safe Unused Background Services",
            "Disables AssignedAccess, Smart Card, Wallet, Insider, Parental Controls, Phone, Mixed Reality, DiagTrack, WAP Push, and RetailDemo services.",
            RiskLevel::Safe,
            PROFILES_ALL,
            true,
            None,
            None,
            vec![
                svc_disable("AssignedAccessManagerSvc", ServiceStartType::Demand),
                svc_disable("SCardSvr", ServiceStartType::Demand),
                svc_disable("ScDeviceEnum", ServiceStartType::Demand),
                svc_disable("SCPolicySvc", ServiceStartType::Demand),
                svc_disable("WalletService", ServiceStartType::Demand),
                svc_disable("wisvc", ServiceStartType::Demand),
                svc_disable("WpcMonSvc", ServiceStartType::Demand),
                svc_disable("PhoneSvc", ServiceStartType::Demand),
                svc_disable("SharedRealitySvc", ServiceStartType::Demand),
                svc_disable("DiagTrack", ServiceStartType::Auto),
                svc_disable("dmwappushservice", ServiceStartType::Demand),
                svc_disable("RetailDemo", ServiceStartType::Demand),
            ],
        ),
        // #90 Services Tier 2: Sync, Push & Clipboard Templates
        declarative_tweak(
            "svc_tier2_sync_push_templates",
            90,
            "Services Tier 2: Cloud Sync, Push & Clipboard Services",
            "Disables CDPSvc, CDPUserSvc, OneSyncSvc, WpnService, WpnUserService, and cbdhsvc for minimal Linux-like background footprint.",
            RiskLevel::Advanced,
            PROFILES_LEAN,
            true,
            Some(
                "Disables Win+V clipboard history (cbdhsvc), Windows toast/push notifications (WpnService/WpnUserService), and cross-device sync (OneSync/CDP).",
            ),
            None,
            vec![
                svc_disable("CDPSvc", ServiceStartType::Auto),
                svc_disable("CDPUserSvc", ServiceStartType::Auto),
                svc_disable("OneSyncSvc", ServiceStartType::Auto),
                svc_disable("WpnService", ServiceStartType::Auto),
                svc_disable("WpnUserService", ServiceStartType::Auto),
                svc_disable("cbdhsvc", ServiceStartType::Demand),
            ],
        ),
        // #91 Services Tier 2: Windows Search & Data Usage
        declarative_tweak(
            "svc_tier2_search_dusm",
            91,
            "Services Tier 2: Windows Search & Data Usage Disabler",
            "Disables WSearch (Windows Search indexer) and DusmSvc (Data Usage monitor) to eliminate background disk/CPU indexing.",
            RiskLevel::Advanced,
            PROFILES_LEAN,
            true,
            Some(
                "Disabling WSearch makes File Explorer searches fall back to slower unindexed directory scans.",
            ),
            None,
            vec![
                svc_disable("WSearch", ServiceStartType::Auto),
                svc_disable("DusmSvc", ServiceStartType::Auto),
            ],
        ),
        // #92 Services Tier 2: Sensors, WIA & WDI Diagnostics
        declarative_tweak(
            "svc_tier2_sensors_wia_wdi",
            92,
            "Services Tier 2: Sensors, WIA Scanners & WDI Diagnostics",
            "Disables SensorService, SensrSvc, SensorDataService, stisvc, WiaRpc, WdiServiceHost, and WdiSystemHost.",
            RiskLevel::Advanced,
            PROFILES_LEAN,
            true,
            Some(
                "Breaks automatic screen rotation/ambient light sensors, WIA flatbed scanners, and automated Windows Diagnostic Policy troubleshooters.",
            ),
            None,
            vec![
                svc_disable("SensorService", ServiceStartType::Demand),
                svc_disable("SensrSvc", ServiceStartType::Demand),
                svc_disable("SensorDataService", ServiceStartType::Demand),
                svc_disable("stisvc", ServiceStartType::Demand),
                svc_disable("WiaRpc", ServiceStartType::Demand),
                svc_disable("WdiServiceHost", ServiceStartType::Demand),
                svc_disable("WdiSystemHost", ServiceStartType::Demand),
            ],
        ),
        // #93 Services Tier 3: Printer & Bluetooth Stripper (Extreme)
        declarative_tweak(
            "svc_tier3_printer_bluetooth",
            93,
            "Services Tier 3: Printer Spooler & Bluetooth Disabler",
            "Disables Spooler, PrintNotify, bthserv, and BthAvctpSvc for dedicated headless/wired competitive setups.",
            RiskLevel::Extreme,
            PROFILES_EXTREME,
            true,
            Some(
                "EXTREME: Completely breaks all physical/PDF printers and all Bluetooth devices (audio, controllers, keyboards, mice).",
            ),
            None,
            vec![
                svc_disable("Spooler", ServiceStartType::Auto),
                svc_disable("PrintNotify", ServiceStartType::Demand),
                svc_disable("bthserv", ServiceStartType::Demand),
                svc_disable("BthAvctpSvc", ServiceStartType::Demand),
            ],
        ),
        // #94 Services Tier 3: Webcam FrameServer & Xbox Live Stripper (Extreme)
        declarative_tweak(
            "svc_tier3_webcam_xbox",
            94,
            "Services Tier 3: Webcam FrameServer & Xbox Services Disabler",
            "Disables FrameServer, XblAuthManager, XblGameSave, XboxGipSvc, and XboxNetApiSvc.",
            RiskLevel::Extreme,
            PROFILES_EXTREME,
            true,
            Some(
                "EXTREME: Completely breaks webcams / Windows Hello camera capture and Xbox Game Pass / Xbox Live authentication and saves.",
            ),
            None,
            vec![
                svc_disable("FrameServer", ServiceStartType::Demand),
                svc_disable("XblAuthManager", ServiceStartType::Demand),
                svc_disable("XblGameSave", ServiceStartType::Demand),
                svc_disable("XboxGipSvc", ServiceStartType::Demand),
                svc_disable("XboxNetApiSvc", ServiceStartType::Demand),
            ],
        ),
        // #95 Services: 3rd-Party Background Updaters
        declarative_tweak(
            "svc_third_party_updaters",
            95,
            "Services: 3rd-Party Background Updater Disabler",
            "Disables Google, Adobe, Logitech G HUB, and Microsoft Edge background updater services.",
            RiskLevel::Safe,
            PROFILES_ALL,
            false,
            None,
            None,
            vec![
                svc_disable("gupdate", ServiceStartType::Auto),
                svc_disable("gupdatem", ServiceStartType::Demand),
                svc_disable("AdobeARMservice", ServiceStartType::Auto),
                svc_disable("AGMService", ServiceStartType::Auto),
                svc_disable("AGSService", ServiceStartType::Auto),
                svc_disable("LGHUBUpdaterService", ServiceStartType::Auto),
                svc_disable("edgeupdate", ServiceStartType::Auto),
                svc_disable("edgeupdatem", ServiceStartType::Demand),
            ],
        ),
        // #96 DISM: Optional Features Strip
        declarative_tweak(
            "dism_optional_features_strip",
            96,
            "DISM: Legacy Optional Features Stripper",
            "Disables XPS Services, Work Folders, SMBv1, PowerShell v2, and Remote Differential Compression via DISM.",
            RiskLevel::Safe,
            PROFILES_ALL,
            false,
            None,
            None,
            vec![Rule::Command {
                program: "powershell.exe",
                apply_args: &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    DISM_OPTIONAL_FEATURES_APPLY_PS,
                ],
                revert_args: Some(&[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    DISM_OPTIONAL_FEATURES_REVERT_PS,
                ]),
                description: "Disable legacy Windows optional features via DISM",
            }],
        ),
        // #97 DISM: Legacy Capabilities Strip
        declarative_tweak(
            "dism_capabilities_strip",
            97,
            "DISM: Legacy Windows Capabilities Stripper",
            "Removes MathRecognizer, Steps Recorder, PowerShell ISE, WordPad, Internet Explorer, and Fax/Scan capabilities.",
            RiskLevel::Safe,
            PROFILES_ALL,
            false,
            None,
            None,
            vec![Rule::Command {
                program: "powershell.exe",
                apply_args: &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    DISM_CAPABILITIES_STRIP_PS,
                ],
                revert_args: None,
                description: "Remove legacy Windows FOD capabilities via DISM",
            }],
        ),
        // #98 Policy: Chrome & Edge Background / Startup Boost Off
        declarative_tweak(
            "policy_chrome_edge_bg_off",
            98,
            "Policy: Chrome & Edge Background Residency Off",
            "Disables Chrome/Edge background process persistence and Edge Startup Boost while keeping Chrome hardware acceleration enabled.",
            RiskLevel::Safe,
            PROFILES_ALL,
            false,
            None,
            None,
            vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Google\Chrome",
                    "BackgroundModeEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Google\Chrome",
                    "HardwareAccelerationModeEnabled",
                    1,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "BackgroundModeEnabled",
                    0,
                    None,
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "StartupBoostEnabled",
                    0,
                    None,
                ),
            ],
        ),
        // #99 Policy: Deny UWP Background Execution
        declarative_tweak(
            "policy_uwp_bg_deny",
            99,
            "Policy: Deny UWP Apps Background Execution",
            "Forces AppPrivacy LetAppsRunInBackground=2 (Force Deny) and sets HKCU BackgroundAccessApplications GlobalUserDisabled=1.",
            RiskLevel::Safe,
            PROFILES_ALL,
            false,
            None,
            None,
            vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy",
                    "LetAppsRunInBackground",
                    2,
                    None,
                ),
                reg_dword(
                    RegHive::Hkcu,
                    r"Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications",
                    "GlobalUserDisabled",
                    1,
                    Some(0),
                ),
            ],
        ),
        // #100 Policy: SmartScreen Toggle (Extreme Security Warning)
        declarative_tweak(
            "policy_smartscreen_toggle",
            100,
            "Policy: Windows & Edge SmartScreen Disabler",
            "Disables Windows Explorer/System SmartScreen and Edge SmartScreen reputation checks to remove cloud lookup overhead on launches.",
            RiskLevel::Extreme,
            PROFILES_EXTREME,
            false,
            Some(
                "SECURITY WARNING: Disabling SmartScreen removes Windows and Edge phishing/malware reputation protection for downloaded files and URLs. Only use if you verify all binaries independently.",
            ),
            None,
            vec![
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Windows\System",
                    "EnableSmartScreen",
                    0,
                    None,
                ),
                reg_sz(
                    RegHive::Hklm,
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
                    "SmartScreenEnabled",
                    "Off",
                    Some("Warn"),
                ),
                reg_dword(
                    RegHive::Hklm,
                    r"SOFTWARE\Policies\Microsoft\Edge",
                    "SmartScreenEnabled",
                    0,
                    None,
                ),
            ],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use gg_opt_sysinfo::GpuVendor;
    use std::collections::HashSet;

    fn mock_ctx(is_laptop: bool) -> SystemContext {
        SystemContext {
            os_build: 26100,
            display_version: "24H2".to_string(),
            is_win11: true,
            total_ram_gb: 32,
            cpu_logical_cores: 16,
            is_laptop,
            has_nvme: true,
            gpu_vendor: GpuVendor::Nvidia,
            gpu_subkey: None,
            is_admin: true,
            cpu_name: "Test CPU".to_string(),
        }
    }

    #[test]
    fn m10_linux_lean_catalog_integrity() {
        let items = tweaks();
        assert_eq!(items.len(), 22, "Module 10 must provide exactly 22 tweaks");

        let mut ids = HashSet::new();
        let mut numbers = Vec::with_capacity(items.len());

        for t in &items {
            let m = t.meta();
            assert_eq!(m.category, TweakCategory::LinuxLeanDeep);
            assert!(ids.insert(m.id), "Duplicate tweak id: {}", m.id);
            numbers.push(m.number);
        }

        numbers.sort_unstable();
        let expected: Vec<u16> = (79..=100).collect();
        assert_eq!(numbers, expected, "Tool numbers must cover 79..=100");
    }

    #[test]
    fn m10_powercfg_parser_and_laptop_guards() {
        let sample = "\
Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)\n\
  Subgroup GUID: 54533251-82be-4824-96c1-47b60b740d00\n\
    Power Setting GUID: 36687f9e-e3a5-4dbf-b1dc-15eb381c6863  (PERFEPP)\n\
      Current AC Power Setting Index: 0x00000032\n\
      Current DC Power Setting Index: 0x00000050\n";
        assert_eq!(parse_powercfg_ac_index(sample), Some(0x32));

        let desktop = mock_ctx(false);
        let laptop = mock_ctx(true);
        let items = tweaks();
        for id in [
            "etw_autologger_advanced",
            "pwr_hwp_epp_zero",
            "pwr_sleep_clean_desktop",
        ] {
            let t = items.iter().find(|x| x.meta().id == id).unwrap();
            assert!(t.check_hardware_guard(&desktop).is_none());
            assert!(t.check_hardware_guard(&laptop).is_some());
        }
    }
}
