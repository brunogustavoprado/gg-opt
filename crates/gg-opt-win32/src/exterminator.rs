use crate::commands::run_hidden;
use crate::process::{list_processes, terminate_process};
use crate::registry::{delete_value, read_value, write_value, RegHive, RegValue};
use crate::services::{set_service_start_type, stop_service, ServiceStartType};
use crate::{Result, Win32Error};
use serde::{Deserialize, Serialize};

const IFEO_ROOT: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";
fn ifeo_systray_stub_path() -> String {
    let root = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("WINDIR"))
        .unwrap_or_else(|_| r"C:\Windows".to_string());
    let clean = root.trim().trim_end_matches(['\\', '/']);
    format!(r"{clean}\System32\systray.exe")
}

/// Hardcoded NEVER-BLOCK list of critical Windows, shell, WebView, and GPU driver processes.
const PROTECTED_PROCESSES: &[&str] = &[
    "System",
    "smss.exe",
    "wininit.exe",
    "services.exe",
    "winlogon.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "taskhostw.exe",
    "ctfmon.exe",
    "conhost.exe",
    "audiodg.exe",
    "gg-opt.exe",
    "WmiPrvSE.exe",
    "TextInputHost.exe",
    "msedgewebview2.exe",
    "backgroundTaskHost.exe",
    "NVDisplay.Container.exe",
    "svchost.exe",
    "RuntimeBroker.exe",
    "dwm.exe",
    "csrss.exe",
    "lsass.exe",
    "explorer.exe",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExterminateSafety {
    Safe,
    Advanced,
    Extreme,
}

#[derive(Debug, Clone, Serialize)]
pub struct BadProcessTarget {
    pub id: &'static str,
    pub exe_name: &'static str,
    pub display_name: &'static str,
    pub category: &'static str,
    pub est_ram_mb: u32,
    pub safety: ExterminateSafety,
    pub allow_ifeo: bool,
    pub service_names: &'static [&'static str],
    pub task_paths: &'static [&'static str],
    pub description: &'static str,
    pub warning: Option<&'static str>,
}

fn normalize_exe_name(exe_name: &str) -> &str {
    let trimmed = exe_name.trim();
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .trim()
}

fn ifeo_key_path(exe_name: &str) -> String {
    format!(r"{IFEO_ROOT}\{}", normalize_exe_name(exe_name))
}

/// Returns true if `exe_name` matches the hardcoded protected system process list (case-insensitive).
pub fn is_protected_process(exe_name: &str) -> bool {
    let name = normalize_exe_name(exe_name);
    if name.is_empty() {
        return false;
    }
    if let Ok(cur) = std::env::current_exe() {
        if let Some(cur_name) = cur.file_name().and_then(|s| s.to_str()) {
            if cur_name.eq_ignore_ascii_case(name) {
                return true;
            }
        }
    }
    PROTECTED_PROCESSES
        .iter()
        .any(|protected| protected.eq_ignore_ascii_case(name))
}

/// Returns the built-in catalog of 18 background bloat, updater, telemetry, and overlay processes.
pub fn bad_process_catalog() -> Vec<BadProcessTarget> {
    vec![
        BadProcessTarget {
            id: "widgets",
            exe_name: "Widgets.exe",
            display_name: "Windows 11 Widgets",
            category: "Windows Bloat",
            est_ram_mb: 160,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Windows 11 news, weather, and widget board host process.",
            warning: None,
        },
        BadProcessTarget {
            id: "widget_service",
            exe_name: "WidgetService.exe",
            display_name: "Windows Widget Service",
            category: "Windows Bloat",
            est_ram_mb: 85,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Background widget feed broker for Windows 11 Widgets.",
            warning: None,
        },
        BadProcessTarget {
            id: "compat_tel_runner",
            exe_name: "CompatTelRunner.exe",
            display_name: "Microsoft Compatibility Telemetry",
            category: "Telemetry",
            est_ram_mb: 120,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &["DiagTrack"],
            task_paths: &[
                r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser",
                r"\Microsoft\Windows\Application Experience\ProgramDataUpdater",
            ],
            description: "Periodic disk- and CPU-heavy Windows compatibility telemetry scanner.",
            warning: None,
        },
        BadProcessTarget {
            id: "device_census",
            exe_name: "DeviceCensus.exe",
            display_name: "Windows Device Census",
            category: "Telemetry",
            est_ram_mb: 40,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[r"\Microsoft\Windows\Device Information\Device"],
            description: "Collects hardware and software inventory telemetry for Microsoft.",
            warning: None,
        },
        BadProcessTarget {
            id: "wer_fault",
            exe_name: "WerFault.exe",
            display_name: "Windows Error Reporting Fault",
            category: "Telemetry & Diagnostics",
            est_ram_mb: 35,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &["WerSvc"],
            task_paths: &[r"\Microsoft\Windows\Windows Error Reporting\QueueReporting"],
            description: "Generates crash dumps and uploads application error reports.",
            warning: None,
        },
        BadProcessTarget {
            id: "wer_mgr",
            exe_name: "wermgr.exe",
            display_name: "Windows Error Reporting Manager",
            category: "Telemetry & Diagnostics",
            est_ram_mb: 30,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &["WerSvc"],
            task_paths: &[r"\Microsoft\Windows\Windows Error Reporting\QueueReporting"],
            description: "Queues and transmits deferred Windows Error Reporting telemetry.",
            warning: None,
        },
        BadProcessTarget {
            id: "phone_experience_host",
            exe_name: "PhoneExperienceHost.exe",
            display_name: "Phone Link",
            category: "Windows Bloat",
            est_ram_mb: 140,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Microsoft Phone Link background sync host for mobile notifications and calls.",
            warning: None,
        },
        BadProcessTarget {
            id: "cross_device_resume",
            exe_name: "CrossDeviceResume.exe",
            display_name: "Cross-Device Resume Host",
            category: "Windows Bloat",
            est_ram_mb: 60,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Background host for Windows cross-device handoff and resume experiences.",
            warning: None,
        },
        BadProcessTarget {
            id: "onedrive",
            exe_name: "OneDrive.exe",
            display_name: "Microsoft OneDrive",
            category: "Cloud Sync",
            est_ram_mb: 150,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Background cloud file synchronization client that consumes RAM and disk I/O.",
            warning: Some("Pauses automatic OneDrive file synchronization while blocked."),
        },
        BadProcessTarget {
            id: "edge_update",
            exe_name: "MicrosoftEdgeUpdate.exe",
            display_name: "Microsoft Edge Update",
            category: "Updaters",
            est_ram_mb: 45,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &["edgeupdate", "edgeupdatem"],
            task_paths: &[
                r"\MicrosoftEdgeUpdateTaskMachineCore",
                r"\MicrosoftEdgeUpdateTaskMachineUA",
            ],
            description: "Background auto-updater for Microsoft Edge and WebView2.",
            warning: None,
        },
        BadProcessTarget {
            id: "google_update",
            exe_name: "GoogleUpdate.exe",
            display_name: "Google Update",
            category: "Updaters",
            est_ram_mb: 40,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &["gupdate", "gupdatem"],
            task_paths: &[
                r"\GoogleUpdateTaskMachineCore",
                r"\GoogleUpdateTaskMachineUA",
            ],
            description: "Periodic background update agent for Google Chrome and Google apps.",
            warning: None,
        },
        BadProcessTarget {
            id: "google_crash_handler",
            exe_name: "GoogleCrashHandler.exe",
            display_name: "Google Crash Handler",
            category: "Telemetry & Diagnostics",
            est_ram_mb: 25,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Background crash telemetry uploader installed with Google Update.",
            warning: None,
        },
        BadProcessTarget {
            id: "adobe_arm",
            exe_name: "AdobeARM.exe",
            display_name: "Adobe Acrobat Update Manager",
            category: "Updaters",
            est_ram_mb: 35,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &["AdobeARMservice"],
            task_paths: &[r"\Adobe Acrobat Update Task"],
            description: "Background update helper for Adobe Reader and Acrobat.",
            warning: None,
        },
        BadProcessTarget {
            id: "ccx_process",
            exe_name: "CCXProcess.exe",
            display_name: "Adobe Creative Cloud Experience",
            category: "Bloat & Updaters",
            est_ram_mb: 110,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Node-based Adobe Creative Cloud home/library helper running in the background.",
            warning: None,
        },
        BadProcessTarget {
            id: "overwolf",
            exe_name: "Overwolf.exe",
            display_name: "Overwolf Overlay",
            category: "Overlays",
            est_ram_mb: 220,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "In-game overlay framework that hooks DirectX/Vulkan and increases frame-time variance.",
            warning: Some("Disables Overwolf in-game overlays and companion trackers while blocked."),
        },
        BadProcessTarget {
            id: "epic_web_helper",
            exe_name: "EpicWebHelper.exe",
            display_name: "Epic Games Web Helper",
            category: "Launchers",
            est_ram_mb: 180,
            safety: ExterminateSafety::Safe,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Embedded CEF web renderer spawned by the Epic Games Launcher.",
            warning: Some("Epic Games Store web pages inside the launcher may not render while IFEO-blocked."),
        },
        BadProcessTarget {
            id: "game_bar_presence_writer",
            exe_name: "GameBarPresenceWriter.exe",
            display_name: "Xbox Game Bar Presence Writer",
            category: "Overlays & Gaming",
            est_ram_mb: 50,
            safety: ExterminateSafety::Advanced,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Spawns automatically on fullscreen game launch to feed Xbox Game Bar presence.",
            warning: Some(
                "AMD X3D dual-CCD CPUs (7900X3D/7950X3D/9900X3D/9950X3D) rely on Xbox Game Bar + 3D V-Cache Provisioning for CCD core parking, and Win+G overlay features require Game Bar.",
            ),
        },
        BadProcessTarget {
            id: "smartscreen",
            exe_name: "SmartScreen.exe",
            display_name: "Windows Defender SmartScreen",
            category: "Security",
            est_ram_mb: 45,
            safety: ExterminateSafety::Extreme,
            allow_ifeo: true,
            service_names: &[],
            task_paths: &[],
            description: "Windows cloud reputation filter checked on downloaded binaries and unrecognized apps.",
            warning: Some(
                "SECURITY WARNING: Blocking SmartScreen.exe disables Windows SmartScreen reputation checks when launching downloaded executables or files.",
            ),
        },
    ]
}

/// Checks whether `exe_name` currently has an IFEO `Debugger` value configured in HKLM.
pub fn is_ifeo_blocked(exe_name: &str) -> bool {
    let name = normalize_exe_name(exe_name);
    if name.is_empty() {
        return false;
    }
    match read_value(RegHive::Hklm, &ifeo_key_path(name), "Debugger") {
        Ok(Some(RegValue::Sz(val) | RegValue::ExpandSz(val))) => !val.trim().is_empty(),
        Ok(Some(_)) => true,
        _ => false,
    }
}

/// Blocks `exe_name` from launching via Image File Execution Options (`Debugger = %windir%\System32\systray.exe`).
/// Refuses any process in the hardcoded protected list with `Win32Error::InvalidInput`.
pub fn block_process_ifeo(exe_name: &str) -> Result<()> {
    let name = normalize_exe_name(exe_name);
    if name.is_empty() {
        return Err(Win32Error::InvalidInput(
            "Executable name must not be empty".into(),
        ));
    }
    if is_protected_process(name) {
        return Err(Win32Error::InvalidInput(format!(
            "Refusing to IFEO-block protected system process: {name}"
        )));
    }
    write_value(
        RegHive::Hklm,
        &ifeo_key_path(name),
        "Debugger",
        &RegValue::Sz(ifeo_systray_stub_path()),
    )
}

/// Removes the IFEO `Debugger` value for `exe_name`.
pub fn unblock_process_ifeo(exe_name: &str) -> Result<()> {
    let name = normalize_exe_name(exe_name);
    if name.is_empty() {
        return Err(Win32Error::InvalidInput(
            "Executable name must not be empty".into(),
        ));
    }
    delete_value(RegHive::Hklm, &ifeo_key_path(name), "Debugger")
}

fn scheduled_task_exists(task_path: &str) -> bool {
    run_hidden("schtasks.exe", &["/Query", "/TN", task_path]).is_ok()
}

/// Terminates matching running processes, stops and disables associated services,
/// disables associated scheduled tasks, and optionally applies an IFEO anti-respawn block.
pub fn exterminate_target(target: &BadProcessTarget, enable_ifeo: bool) -> Result<String> {
    let exe = normalize_exe_name(target.exe_name);
    if is_protected_process(exe) {
        return Err(Win32Error::InvalidInput(format!(
            "Refusing to exterminate protected system process: {exe}"
        )));
    }

    let mut killed_count = 0usize;
    let mut first_kill_err: Option<Win32Error> = None;
    for proc_entry in list_processes() {
        if normalize_exe_name(&proc_entry.name).eq_ignore_ascii_case(exe) {
            match terminate_process(proc_entry.pid) {
                Ok(()) => killed_count += 1,
                Err(Win32Error::Api { code: 87, .. }) => {
                    // Process already exited between enumeration and termination.
                }
                Err(e) => {
                    if first_kill_err.is_none() {
                        first_kill_err = Some(e);
                    }
                }
            }
        }
    }

    let mut services_disabled = 0usize;
    for &svc in target.service_names {
        stop_service(svc)?;
        set_service_start_type(svc, ServiceStartType::Disabled)?;
        services_disabled += 1;
    }

    let mut tasks_disabled = 0usize;
    for &task_path in target.task_paths {
        if scheduled_task_exists(task_path) {
            run_hidden("schtasks.exe", &["/Change", "/TN", task_path, "/Disable"])?;
            tasks_disabled += 1;
        }
    }

    let ifeo_note = if enable_ifeo {
        if target.allow_ifeo {
            block_process_ifeo(exe)?;
            "blocked"
        } else {
            "skipped (not allowed)"
        }
    } else {
        "not requested"
    };

    if killed_count == 0 && services_disabled == 0 && tasks_disabled == 0 && !enable_ifeo {
        if let Some(err) = first_kill_err {
            return Err(err);
        }
    }

    Ok(format!(
        "Exterminated {} ({killed_count} process(es) killed, {services_disabled} service(s) disabled, {tasks_disabled} task(s) disabled, IFEO: {ifeo_note})",
        target.display_name
    ))
}

/// Restores a target by removing its IFEO block, setting associated services to Manual (`Demand`),
/// and re-enabling associated scheduled tasks.
pub fn restore_target(target: &BadProcessTarget) -> Result<String> {
    let exe = normalize_exe_name(target.exe_name);
    unblock_process_ifeo(exe)?;

    let mut services_restored = 0usize;
    for &svc in target.service_names {
        set_service_start_type(svc, ServiceStartType::Demand)?;
        services_restored += 1;
    }

    let mut tasks_enabled = 0usize;
    for &task_path in target.task_paths {
        if scheduled_task_exists(task_path) {
            run_hidden("schtasks.exe", &["/Change", "/TN", task_path, "/Enable"])?;
            tasks_enabled += 1;
        }
    }

    Ok(format!(
        "Restored {} (IFEO unblocked, {services_restored} service(s) set to Manual, {tasks_enabled} task(s) enabled)",
        target.display_name
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn protected_process_list_blocks_critical_binaries() {
        for exe in PROTECTED_PROCESSES {
            assert!(
                is_protected_process(exe),
                "Expected {exe} to be protected"
            );
        }
        assert!(is_protected_process("wmiprvse.exe"));
        assert!(is_protected_process("EXPLORER.EXE"));
        assert!(is_protected_process(r"C:\Windows\System32\lsass.exe"));
        assert!(!is_protected_process("Widgets.exe"));
        assert!(!is_protected_process(""));
    }

    #[test]
    fn block_ifeo_rejects_protected_process() {
        let err = block_process_ifeo("WmiPrvSE.exe").unwrap_err();
        assert!(matches!(err, Win32Error::InvalidInput(_)));
    }

    #[test]
    fn catalog_has_at_least_18_unique_non_protected_targets() {
        let catalog = bad_process_catalog();
        assert!(catalog.len() >= 18);

        let mut ids = HashSet::new();
        let mut exes = HashSet::new();
        for target in &catalog {
            assert!(
                ids.insert(target.id),
                "Duplicate catalog id: {}",
                target.id
            );
            assert!(
                exes.insert(target.exe_name.to_ascii_lowercase()),
                "Duplicate catalog exe_name: {}",
                target.exe_name
            );
            assert!(
                !is_protected_process(target.exe_name),
                "Catalog target {} must not be on protected list",
                target.exe_name
            );
        }
    }
}
