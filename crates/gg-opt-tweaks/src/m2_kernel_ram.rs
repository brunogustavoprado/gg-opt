use gg_opt_core::{
    DeclarativeTweak, DiffItem, GuardFn, ProfileTier, RiskLevel, Rule, Tweak, TweakCategory,
    TweakMeta, TweakOp, TweakState,
};
use gg_opt_sysinfo::SystemContext;
use gg_opt_win32::memory_timer::{
    measure_sleep_jitter, purge_memory_list, query_timer_resolution, set_timer_resolution,
    MemoryCleanCommand, SleepBenchmarkResult,
};
use gg_opt_win32::registry::{read_value, RegHive, RegValue};
use gg_opt_win32::services::{query_service_start_type, ServiceStartType};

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

const SUB_PROCESSOR_GUID: &str = "54533251-82be-4824-96c1-47b60b740d00";
const HETERO_POLICY_GUID: &str = "93b8b6dc-0698-4d1c-9ee4-0644e900c85d";
const SHORT_THREAD_POLICY_GUID: &str = "7f2f5cfa-f10c-4823-b5e1-e93ae85f46b5";
const CPMINCORES_GUID: &str = "0cc5b647-c1df-4637-891a-dec35c318583";
const CPMAXCORES_GUID: &str = "0cc5b647-c1df-4637-891a-dec35c318584";
const ULTIMATE_PERF_SCHEME_GUID: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
const BALANCED_SCHEME_GUID: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

const KERNEL_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel";
const MEM_MGMT_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
const POWER_THROTTLING_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling";
const POWER_SCHEMES_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes";
const PRIORITY_CONTROL_KEY: &str = r"SYSTEM\CurrentControlSet\Control\PriorityControl";
const SYSTEM_PROFILE_KEY: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";

pub fn tweaks() -> Vec<Box<dyn Tweak>> {
    vec![
        Box::new(IslcDaemonTweak),
        Box::new(MemReductTweak),
        tweak_15_paging_executive(),
        tweak_16_mem_compression_sysmain(),
        Box::new(ProBalanceTweak),
        Box::new(HybridCpuHeteroTweak),
        tweak_19_ecoqos_io_priority(),
        Box::new(GameModeSuspenderTweak),
        tweak_21_win32_priority_sep(),
        tweak_22_services_minimal(),
        Box::new(TimerResolutionTweak),
        Box::new(CoreParkingPowerPlanTweak),
    ]
}

/// Executes a native `NtSetSystemInformation(SystemMemoryListInformation)` purge command.
pub fn execute_memory_clean(cmd: MemoryCleanCommand) -> Result<(), String> {
    purge_memory_list(cmd).map_err(|e| e.to_string())
}

/// Enables or disables the 0.5ms (5000 x 100ns) system timer request for this process.
pub fn set_half_ms_timer(enable: bool) -> Result<f32, String> {
    set_timer_resolution(5000, enable).map_err(|e| e.to_string())
}

/// Runs a 1ms sleep jitter benchmark to verify effective timer precision.
pub fn benchmark_timer_jitter(samples: usize) -> SleepBenchmarkResult {
    measure_sleep_jitter(samples)
}

fn guard_ram_under_16gb(ctx: &SystemContext) -> Option<String> {
    if ctx.total_ram_gb < 16 {
        Some(format!(
            "Requires >= 16 GB RAM (detected {} GB); locking kernel pages or disabling compression on low-RAM systems risks memory starvation.",
            ctx.total_ram_gb
        ))
    } else {
        None
    }
}

fn guard_laptop_battery(ctx: &SystemContext) -> Option<String> {
    if ctx.is_laptop {
        Some(
            "Laptop battery detected: disabling core parking and activating Ultimate Performance increases idle power draw and reduces battery runtime."
                .to_string(),
        )
    } else {
        None
    }
}

fn active_power_scheme_guid() -> Option<String> {
    match read_value(RegHive::Hklm, POWER_SCHEMES_KEY, "ActivePowerScheme") {
        Ok(Some(RegValue::Sz(guid))) if !guid.trim().is_empty() => Some(guid.trim().to_string()),
        _ => None,
    }
}

fn read_processor_ac_index(scheme_guid: &str, setting_guid: &str) -> Option<u32> {
    let path = format!(r"{POWER_SCHEMES_KEY}\{scheme_guid}\{SUB_PROCESSOR_GUID}\{setting_guid}");
    match read_value(RegHive::Hklm, &path, "ACSettingIndex") {
        Ok(Some(RegValue::Dword(v))) => Some(v),
        _ => None,
    }
}

fn note_diff(target: &str, before: &str, after: &str, text: String) -> DiffItem {
    DiffItem {
        target: target.to_string(),
        before: before.to_string(),
        after: after.to_string(),
        op: TweakOp::Note { text },
    }
}

fn powercfg_diff(description: &str, before: &str, args: &[&str]) -> DiffItem {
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

fn service_diff(name: &str, target_start: ServiceStartType) -> DiffItem {
    let before = query_service_start_type(name)
        .ok()
        .flatten()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "<not installed>".to_string());
    DiffItem {
        target: format!("Service: {name}"),
        before,
        after: target_start.to_string(),
        op: TweakOp::ServiceStart {
            name: name.to_string(),
            start_type: target_start,
        },
    }
}

// ============================================================================
// #13 — Intelligent Standby List Auto-Cleaner (ISLC Engine)
// ============================================================================

struct IslcDaemonTweak;

impl Tweak for IslcDaemonTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "kernel_islc_daemon",
            number: 13,
            name: "Intelligent Standby List Auto-Cleaner (ISLC Engine)",
            summary: "Monitors physical RAM and automatically purges the Windows Standby List via NtSetSystemInformation(SystemMemoryListInformation) when free memory drops.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if ctx.total_ram_gb == 0 {
            TweakState::Unsupported("Unable to query physical system memory.".to_string())
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let timer_note = match query_timer_resolution() {
            Ok(info) => format!(
                "current timer {:.3}ms (range {:.3}..{:.3}ms)",
                info.current_ms, info.max_ms, info.min_ms
            ),
            Err(_) => "timer query unavailable".to_string(),
        };
        let cmd_id = MemoryCleanCommand::PurgeStandbyList as u32;
        vec![note_diff(
            "ISLC Standby List Daemon",
            &format!("{} GB physical RAM ({timer_note})", ctx.total_ram_gb),
            "Standby purge ready + Dashboard ISLC daemon",
            format!(
                "Exposes NtSetSystemInformation(SystemMemoryListInformation, cmd={cmd_id} / MemoryCleanCommand::PurgeStandbyList) and pairs with the Dashboard ISLC auto-cleaner toggle to prevent standby cache bloat stutters."
            ),
        )]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![note_diff(
            "ISLC Standby List Daemon",
            "Dashboard ISLC daemon",
            "Disabled",
            "Disable the ISLC background daemon toggle on the Dashboard; Windows naturally repopulates the Standby List from normal file I/O."
                .to_string(),
        )]
    }
}

// ============================================================================
// #14 — Deep Multi-List RAM Cleaner (Mem Reduct Engine)
// ============================================================================

struct MemReductTweak;

impl Tweak for MemReductTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "kernel_memreduct_clean",
            number: 14,
            name: "Deep Multi-List RAM Cleaner (Mem Reduct Engine)",
            summary: "Exposes native NtSetSystemInformation memory list cleanup passes: Working Sets, Modified List, Standby List, and Low-Priority Standby List.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: Some(
                "Emptying working sets briefly causes soft page faults for active apps; run before launching a game rather than mid-match.",
            ),
        }
    }

    fn detect(&self, ctx: &SystemContext) -> TweakState {
        if ctx.total_ram_gb == 0 {
            TweakState::Unsupported("Unable to query physical system memory.".to_string())
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        let commands = [
            (
                "MemoryEmptyWorkingSets",
                MemoryCleanCommand::EmptyWorkingSets,
                "Trims unused working-set pages from running processes",
            ),
            (
                "MemoryFlushModifiedList",
                MemoryCleanCommand::FlushModifiedList,
                "Flushes dirty modified pages to disk/pagefile",
            ),
            (
                "MemoryPurgeStandbyList",
                MemoryCleanCommand::PurgeStandbyList,
                "Purges cached standby memory pages",
            ),
            (
                "MemoryPurgeLowPriorityStandbyList",
                MemoryCleanCommand::PurgeLowPriorityStandbyList,
                "Purges low-priority standby cache pages",
            ),
        ];

        commands
            .into_iter()
            .map(|(label, cmd, desc)| {
                let code = cmd as u32;
                note_diff(
                    &format!("MemReduct::{label}"),
                    &format!("{} GB RAM active", ctx.total_ram_gb),
                    &format!("SystemMemoryListInformation({code})"),
                    format!("{label} (cmd={code}): {desc} via NtSetSystemInformation(0x50)."),
                )
            })
            .collect()
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![note_diff(
            "Deep Multi-List RAM Cleaner",
            "On-demand cleanup",
            "Automatic Windows cache",
            "Memory list purges are transient runtime operations; Windows automatically rebuilds working sets and standby caches as applications run."
                .to_string(),
        )]
    }
}

// ============================================================================
// #15 — Kernel Paging Lock (DisablePagingExecutive) & Fixed Pagefile
// ============================================================================

fn tweak_15_paging_executive() -> Box<dyn Tweak> {
    let guard: GuardFn = guard_ram_under_16gb;
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "kernel_paging_executive",
            number: 15,
            name: "Kernel Paging Lock (DisablePagingExecutive) & Fixed Pagefile",
            summary: "Locks kernel-mode drivers and executive code in physical RAM and disables oversized file system cache allocation (pair with a fixed-size pagefile).",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_GAMING,
            requires_reboot: true,
            warning: Some(
                "Keeps kernel executive and drivers pinned in physical RAM. Guarded on systems with less than 16 GB RAM.",
            ),
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: MEM_MGMT_KEY,
                name: "DisablePagingExecutive",
                apply_value: RegValue::Dword(1),
                revert_value: Some(RegValue::Dword(0)),
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: MEM_MGMT_KEY,
                name: "LargeSystemCache",
                apply_value: RegValue::Dword(0),
                revert_value: Some(RegValue::Dword(0)),
            },
        ],
        guard: Some(guard),
    })
}

// ============================================================================
// #16 — Memory Compression & SysMain (Superfetch) Controller
// ============================================================================

fn tweak_16_mem_compression_sysmain() -> Box<dyn Tweak> {
    let guard: GuardFn = guard_ram_under_16gb;
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "kernel_mem_compression_sysmain",
            number: 16,
            name: "Memory Compression & SysMain (Superfetch) Controller",
            summary: "Disables SysMain background prefetcher and Windows Memory Compression / Page Combining to eliminate CPU compression stalls.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_GAMING,
            requires_reboot: true,
            warning: Some(
                "Eliminates CPU compression overhead on >=16 GB systems, but reduces available headroom if memory fills.",
            ),
        },
        rules: vec![
            Rule::Service {
                name: "SysMain",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Auto,
            },
            Rule::Command {
                program: "powershell.exe",
                apply_args: &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    "Disable-MMAgent -MemoryCompression -PageCombining",
                ],
                revert_args: Some(&[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    "Enable-MMAgent -MemoryCompression -PageCombining",
                ]),
                description: "Toggle MMAgent MemoryCompression & PageCombining",
            },
        ],
        guard: Some(guard),
    })
}

// ============================================================================
// #17 — ProBalance Dynamic Background CPU Restraint
// ============================================================================

struct ProBalanceTweak;

impl Tweak for ProBalanceTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "kernel_probalance_restraint",
            number: 17,
            name: "ProBalance Dynamic Background CPU Restraint",
            summary: "Links to the Dashboard ProBalance daemon, which temporarily restrains noisy background processes using BELOW_NORMAL_PRIORITY_CLASS.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        TweakState::NotApplied
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        vec![note_diff(
            "ProBalance Background Restraint Daemon",
            &format!("{} logical cores unmanaged", ctx.cpu_logical_cores),
            "SetPriorityClass(BELOW_NORMAL_PRIORITY_CLASS)",
            format!(
                "Activates Dashboard ProBalance guidance across {} logical cores: background processes spiking CPU outside the foreground window are temporarily lowered via SetPriorityClass(BELOW_NORMAL_PRIORITY_CLASS) and restored when idle or focused.",
                ctx.cpu_logical_cores
            ),
        )]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![note_diff(
            "ProBalance Background Restraint Daemon",
            "Active restraint",
            "Normal priority",
            "Toggle off the ProBalance daemon on the Dashboard; restrained background processes return to NORMAL_PRIORITY_CLASS."
                .to_string(),
        )]
    }
}

// ============================================================================
// #18 — Hybrid CPU (P/E-Cores) & AMD X3D HeteroPolicy Manager
// ============================================================================

struct HybridCpuHeteroTweak;

impl Tweak for HybridCpuHeteroTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "kernel_cpu_sets_hybrid",
            number: 18,
            name: "Hybrid CPU (P/E-Cores) & AMD X3D HeteroPolicy Manager",
            summary: "Unhides and sets Windows HeteroPolicy and ShortRunningThreadPolicy to prefer performant cores (P-Cores / X3D V-Cache CCD).",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let Some(scheme) = active_power_scheme_guid() else {
            return TweakState::NotApplied;
        };
        let h_ok = read_processor_ac_index(&scheme, HETERO_POLICY_GUID) == Some(2);
        let s_ok = read_processor_ac_index(&scheme, SHORT_THREAD_POLICY_GUID) == Some(2);
        match (h_ok, s_ok) {
            (true, true) => TweakState::Applied,
            (false, false) => TweakState::NotApplied,
            _ => TweakState::Partial,
        }
    }

    fn plan_apply(&self, ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            powercfg_diff(
                "Unhide HeteroPolicy",
                "Hidden/Default",
                &[
                    "-attributes",
                    "SUB_PROCESSOR",
                    HETERO_POLICY_GUID,
                    "-ATTRIB_HIDE",
                ],
            ),
            powercfg_diff(
                "Unhide ShortRunningThreadPolicy",
                "Hidden/Default",
                &[
                    "-attributes",
                    "SUB_PROCESSOR",
                    SHORT_THREAD_POLICY_GUID,
                    "-ATTRIB_HIDE",
                ],
            ),
            powercfg_diff(
                &format!("Set HeteroPolicy=2 Prefer Performant ({})", ctx.cpu_name),
                "Windows Default",
                &[
                    "-setacvalueindex",
                    "SCHEME_CURRENT",
                    "SUB_PROCESSOR",
                    HETERO_POLICY_GUID,
                    "2",
                ],
            ),
            powercfg_diff(
                "Set ShortRunningThreadPolicy=2 Prefer Performant",
                "Windows Default",
                &[
                    "-setacvalueindex",
                    "SCHEME_CURRENT",
                    "SUB_PROCESSOR",
                    SHORT_THREAD_POLICY_GUID,
                    "2",
                ],
            ),
            powercfg_diff(
                "Activate updated power scheme",
                "Pending",
                &["-setactive", "SCHEME_CURRENT"],
            ),
        ]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            powercfg_diff(
                "Restore HeteroPolicy default (4 = Automatic)",
                "2 (Prefer Performant)",
                &[
                    "-setacvalueindex",
                    "SCHEME_CURRENT",
                    "SUB_PROCESSOR",
                    HETERO_POLICY_GUID,
                    "4",
                ],
            ),
            powercfg_diff(
                "Restore ShortRunningThreadPolicy default (5 = Automatic)",
                "2 (Prefer Performant)",
                &[
                    "-setacvalueindex",
                    "SCHEME_CURRENT",
                    "SUB_PROCESSOR",
                    SHORT_THREAD_POLICY_GUID,
                    "5",
                ],
            ),
            powercfg_diff(
                "Activate restored power scheme",
                "Pending",
                &["-setactive", "SCHEME_CURRENT"],
            ),
        ]
    }
}

// ============================================================================
// #19 — Background I/O, Page Priority & EcoQoS Throttling Policies
// ============================================================================

fn tweak_19_ecoqos_io_priority() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "kernel_ecoqos_io_priority",
            number: 19,
            name: "Background I/O, Page Priority & EcoQoS Throttling Policies",
            summary: "Enables EcoQoS PowerThrottling for background tasks (PowerThrottlingOff=0) and lowers SystemResponsiveness reservation to 10%.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        },
        rules: vec![
            Rule::Reg {
                hive: RegHive::Hklm,
                path: POWER_THROTTLING_KEY,
                name: "PowerThrottlingOff",
                apply_value: RegValue::Dword(0),
                revert_value: None,
            },
            Rule::Reg {
                hive: RegHive::Hklm,
                path: SYSTEM_PROFILE_KEY,
                name: "SystemResponsiveness",
                apply_value: RegValue::Dword(10),
                revert_value: Some(RegValue::Dword(20)),
            },
        ],
        guard: None,
    })
}

// ============================================================================
// #20 — Game Mode Background Process & Service Trimmer
// ============================================================================

struct GameModeSuspenderTweak;

const GAME_TRIM_SERVICES: &[(&str, ServiceStartType)] = &[
    ("WSearch", ServiceStartType::Auto),
    ("DiagTrack", ServiceStartType::Auto),
    ("RetailDemo", ServiceStartType::Demand),
    ("MapsBroker", ServiceStartType::Auto),
];

impl Tweak for GameModeSuspenderTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "kernel_game_mode_suspender",
            number: 20,
            name: "Game Mode Background Process & Service Trimmer",
            summary: "Stops and sets heavy non-gaming services (WSearch, DiagTrack, RetailDemo, MapsBroker) to Manual and documents NtSuspendProcess safety rules.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_GAMING,
            requires_reboot: false,
            warning: Some(
                "Never suspend background applications holding active audio streams, anti-cheat handles, or shared mutexes (e.g., Discord, OBS, voice browsers), as NtSuspendProcess can cause audio/IPC deadlocks.",
            ),
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let mut total = 0usize;
        let mut matched = 0usize;
        for (name, _) in GAME_TRIM_SERVICES {
            if let Ok(Some(cur)) = query_service_start_type(name) {
                total += 1;
                if cur == ServiceStartType::Demand || cur == ServiceStartType::Disabled {
                    matched += 1;
                }
            }
        }
        if total == 0 {
            TweakState::NotApplied
        } else if matched == total {
            TweakState::Applied
        } else if matched == 0 {
            TweakState::NotApplied
        } else {
            TweakState::Partial
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items: Vec<DiffItem> = GAME_TRIM_SERVICES
            .iter()
            .map(|(name, _)| service_diff(name, ServiceStartType::Demand))
            .collect();

        items.push(DiffItem {
            target: "powershell.exe (Stop trimmed services)".to_string(),
            before: "Running".to_string(),
            after: "Stopped".to_string(),
            op: TweakOp::Command {
                program: "powershell.exe".to_string(),
                args: vec![
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    "Stop-Service -Name WSearch,DiagTrack,RetailDemo,MapsBroker -Force -ErrorAction SilentlyContinue".into(),
                ],
                description: "Stop heavy non-gaming services for active session".to_string(),
            },
        });

        items.push(note_diff(
            "Spooler & NtSuspendProcess Watchdog",
            "Session policy",
            "Documented",
            "Optional: Print Spooler (Spooler) can also be stopped manually on non-printing gaming rigs. When using the NtSuspendProcess Game Mode watchdog, exclude processes holding audio endpoints or cross-process mutexes."
                .to_string(),
        ));

        items
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let mut items: Vec<DiffItem> = GAME_TRIM_SERVICES
            .iter()
            .map(|(name, default_start)| service_diff(name, *default_start))
            .collect();

        items.push(note_diff(
            "NtSuspendProcess Watchdog",
            "Suspended non-critical processes",
            "Resumed",
            "Ensure any processes paused via NtSuspendProcess are resumed when exiting a gaming session."
                .to_string(),
        ));

        items
    }
}

// ============================================================================
// #21 — Win32PrioritySeparation Scheduler Quantum Tuner (0x28)
// ============================================================================

fn tweak_21_win32_priority_sep() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "kernel_win32_priority_sep",
            number: 21,
            name: "Win32PrioritySeparation Scheduler Quantum Tuner (0x28)",
            summary: "Sets Win32PrioritySeparation to 0x28 (Short, Fixed, No Foreground Boost) to prevent input and network thread starvation.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: false,
            warning: None,
        },
        rules: vec![Rule::Reg {
            hive: RegHive::Hklm,
            path: PRIORITY_CONTROL_KEY,
            name: "Win32PrioritySeparation",
            apply_value: RegValue::Dword(0x28),
            revert_value: Some(RegValue::Dword(0x2)),
        }],
        guard: None,
    })
}

// ============================================================================
// #22 — Windows Services Linux-Lean Stripper (Manual/Disabled Profile)
// ============================================================================

fn tweak_22_services_minimal() -> Box<dyn Tweak> {
    Box::new(DeclarativeTweak {
        meta: TweakMeta {
            id: "kernel_services_minimal",
            number: 22,
            name: "Windows Services Linux-Lean Stripper (Manual/Disabled Profile)",
            summary: "Sets 11 non-essential Windows background services to Manual/Disabled for a lean, low-jitter OS footprint.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Advanced,
            profiles: PROFILES_LEAN,
            requires_reboot: true,
            warning: Some(
                "Disables optional features including Fax, RetailDemo, RemoteRegistry, Maps, Error Reporting, Geolocation, WMP Sharing, Biometrics, and Diagnostics.",
            ),
        },
        rules: vec![
            Rule::Service {
                name: "Fax",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Demand,
            },
            Rule::Service {
                name: "RetailDemo",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Demand,
            },
            Rule::Service {
                name: "RemoteRegistry",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Demand,
            },
            Rule::Service {
                name: "MapsBroker",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Auto,
            },
            Rule::Service {
                name: "WerSvc",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Demand,
            },
            Rule::Service {
                name: "lfsvc",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Demand,
            },
            Rule::Service {
                name: "WMPNetworkSvc",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Demand,
            },
            Rule::Service {
                name: "PcaSvc",
                apply_start: ServiceStartType::Demand,
                revert_start: ServiceStartType::Auto,
            },
            Rule::Service {
                name: "DPS",
                apply_start: ServiceStartType::Demand,
                revert_start: ServiceStartType::Auto,
            },
            Rule::Service {
                name: "TrkWks",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Auto,
            },
            Rule::Service {
                name: "WbioSrvc",
                apply_start: ServiceStartType::Disabled,
                revert_start: ServiceStartType::Demand,
            },
        ],
        guard: None,
    })
}

// ============================================================================
// #23 — High-Precision 0.5ms Timer Resolution & Win11 Global Override
// ============================================================================

struct TimerResolutionTweak;

impl Tweak for TimerResolutionTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "kernel_timer_resolution",
            number: 23,
            name: "High-Precision 0.5ms Timer Resolution & Win11 Global Override",
            summary: "Sets GlobalTimerResolutionRequests=1 for Windows 11 22H2+ global timer scoping and pairs with Dashboard NtSetTimerResolution(5000) & MeasureSleep.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Safe,
            profiles: PROFILES_ALL,
            requires_reboot: true,
            warning: None,
        }
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        match read_value(RegHive::Hklm, KERNEL_KEY, "GlobalTimerResolutionRequests") {
            Ok(Some(RegValue::Dword(1))) => TweakState::Applied,
            _ => TweakState::NotApplied,
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let before_reg = read_value(RegHive::Hklm, KERNEL_KEY, "GlobalTimerResolutionRequests")
            .ok()
            .flatten()
            .map(|v| v.to_string())
            .unwrap_or_else(|| "<unset>".to_string());

        let timer_status = match query_timer_resolution() {
            Ok(t) => format!(
                "Current {:.3}ms (min {:.3}ms / max {:.3}ms)",
                t.current_ms, t.min_ms, t.max_ms
            ),
            Err(_) => "Default ~15.625ms".to_string(),
        };

        vec![
            DiffItem {
                target: format!(r"HKLM\{KERNEL_KEY}\GlobalTimerResolutionRequests"),
                before: before_reg,
                after: RegValue::Dword(1).to_string(),
                op: TweakOp::RegSet {
                    hive: RegHive::Hklm,
                    path: KERNEL_KEY.to_string(),
                    name: "GlobalTimerResolutionRequests".to_string(),
                    value: RegValue::Dword(1),
                },
            },
            note_diff(
                "NtSetTimerResolution(5000) & MeasureSleep",
                &timer_status,
                "0.500ms lock via Dashboard",
                "Pair with the Dashboard 0.5ms Timer Lock (NtSetTimerResolution(5000, true)) and MeasureSleep jitter benchmark for consistent sub-millisecond sleep precision."
                    .to_string(),
            ),
        ]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        let before_reg = read_value(RegHive::Hklm, KERNEL_KEY, "GlobalTimerResolutionRequests")
            .ok()
            .flatten()
            .map(|v| v.to_string())
            .unwrap_or_else(|| "<unset>".to_string());

        vec![
            DiffItem {
                target: format!(r"HKLM\{KERNEL_KEY}\GlobalTimerResolutionRequests"),
                before: before_reg,
                after: "<deleted>".to_string(),
                op: TweakOp::RegDeleteValue {
                    hive: RegHive::Hklm,
                    path: KERNEL_KEY.to_string(),
                    name: "GlobalTimerResolutionRequests".to_string(),
                },
            },
            note_diff(
                "NtSetTimerResolution(5000)",
                "0.500ms lock",
                "Windows default scoping",
                "Release the 0.5ms Timer Lock toggle on the Dashboard if active.".to_string(),
            ),
        ]
    }
}

// ============================================================================
// #24 — CPU Core Parking Disable (CPMINCORES) & Ultimate Performance Plan
// ============================================================================

struct CoreParkingPowerPlanTweak;

impl Tweak for CoreParkingPowerPlanTweak {
    fn meta(&self) -> TweakMeta {
        TweakMeta {
            id: "kernel_core_parking_powerplan",
            number: 24,
            name: "CPU Core Parking Disable (CPMINCORES) & Ultimate Performance Plan",
            summary: "Duplicates the Ultimate Performance scheme and locks CPMINCORES/CPMAXCORES to 100% on AC power to eliminate core wakeup latency.",
            category: TweakCategory::KernelRam,
            risk: RiskLevel::Safe,
            profiles: PROFILES_GAMING,
            requires_reboot: false,
            warning: Some(
                "Keeps all CPU cores unparked at idle, increasing power consumption and thermals (especially on laptops).",
            ),
        }
    }

    fn check_hardware_guard(&self, ctx: &SystemContext) -> Option<String> {
        guard_laptop_battery(ctx)
    }

    fn detect(&self, _ctx: &SystemContext) -> TweakState {
        let Some(scheme) = active_power_scheme_guid() else {
            return TweakState::NotApplied;
        };
        let min_unparked = read_processor_ac_index(&scheme, CPMINCORES_GUID) == Some(100);
        let max_unparked = match read_processor_ac_index(&scheme, CPMAXCORES_GUID) {
            Some(100) | None => true,
            Some(_) => false,
        };
        if min_unparked && max_unparked {
            TweakState::Applied
        } else if min_unparked {
            TweakState::Partial
        } else {
            TweakState::NotApplied
        }
    }

    fn plan_apply(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            powercfg_diff(
                "Duplicate Ultimate Performance scheme",
                "Standard schemes",
                &["-duplicatescheme", ULTIMATE_PERF_SCHEME_GUID],
            ),
            powercfg_diff(
                "Disable Core Parking min cores (CPMINCORES=100)",
                "Default (parked)",
                &[
                    "-setacvalueindex",
                    "SCHEME_CURRENT",
                    "SUB_PROCESSOR",
                    CPMINCORES_GUID,
                    "100",
                ],
            ),
            powercfg_diff(
                "Set Core Parking max cores (CPMAXCORES=100)",
                "Default",
                &[
                    "-setacvalueindex",
                    "SCHEME_CURRENT",
                    "SUB_PROCESSOR",
                    CPMAXCORES_GUID,
                    "100",
                ],
            ),
            powercfg_diff(
                "Apply active power scheme",
                "Pending",
                &["-setactive", "SCHEME_CURRENT"],
            ),
        ]
    }

    fn plan_revert(&self, _ctx: &SystemContext) -> Vec<DiffItem> {
        vec![
            powercfg_diff(
                "Restore CPMINCORES=10",
                "100",
                &[
                    "-setacvalueindex",
                    "SCHEME_CURRENT",
                    "SUB_PROCESSOR",
                    CPMINCORES_GUID,
                    "10",
                ],
            ),
            powercfg_diff(
                "Restore CPMAXCORES=100",
                "100",
                &[
                    "-setacvalueindex",
                    "SCHEME_CURRENT",
                    "SUB_PROCESSOR",
                    CPMAXCORES_GUID,
                    "100",
                ],
            ),
            powercfg_diff(
                "Activate Balanced power scheme",
                "Ultimate Performance / Custom",
                &["-setactive", BALANCED_SCHEME_GUID],
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gg_opt_sysinfo::GpuVendor;
    use std::collections::HashSet;

    fn mock_ctx(total_ram_gb: u64, is_laptop: bool) -> SystemContext {
        SystemContext {
            os_build: 22631,
            display_version: "23H2".to_string(),
            is_win11: true,
            total_ram_gb,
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
    fn module_2_catalog_integrity() {
        let list = tweaks();
        assert_eq!(list.len(), 12, "Module 2 must contain exactly 12 tweaks");

        let mut ids = HashSet::new();
        let mut numbers = Vec::new();
        for t in &list {
            let m = t.meta();
            assert_eq!(m.category, TweakCategory::KernelRam);
            assert!(ids.insert(m.id), "Duplicate ID: {}", m.id);
            numbers.push(m.number);
        }
        numbers.sort_unstable();
        assert_eq!(numbers, (13..=24).collect::<Vec<u16>>());
    }

    #[test]
    fn module_2_hardware_guards_and_plans() {
        let low_ram_laptop = mock_ctx(8, true);
        let high_ram_desktop = mock_ctx(32, false);

        for t in tweaks() {
            let m = t.meta();
            assert!(
                !t.plan_apply(&high_ram_desktop).is_empty(),
                "plan_apply empty for {}",
                m.id
            );
            assert!(
                !t.plan_revert(&high_ram_desktop).is_empty(),
                "plan_revert empty for {}",
                m.id
            );

            match m.number {
                15 | 16 => {
                    assert!(t.check_hardware_guard(&low_ram_laptop).is_some());
                    assert!(t.check_hardware_guard(&high_ram_desktop).is_none());
                }
                24 => {
                    assert!(t.check_hardware_guard(&low_ram_laptop).is_some());
                    assert!(t.check_hardware_guard(&high_ram_desktop).is_none());
                }
                _ => {
                    assert!(t.check_hardware_guard(&low_ram_laptop).is_none());
                }
            }
        }
    }
}
