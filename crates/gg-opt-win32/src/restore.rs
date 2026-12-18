use crate::commands::run_powershell;
use crate::registry::{self, RegHive, RegValue};
use crate::{Result, Win32Error};

/// Attempts to create a Windows System Restore Point.
/// Temporarily bypasses the 24-hour throttle key if needed, then invokes Checkpoint-Computer.
pub fn create_restore_point(description: &str) -> Result<()> {
    let sr_path = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore";
    let prev = registry::read_value(RegHive::Hklm, sr_path, "SystemRestorePointCreationFrequency")
        .ok()
        .flatten();
    let _ = registry::write_value(
        RegHive::Hklm,
        sr_path,
        "SystemRestorePointCreationFrequency",
        &RegValue::Dword(0),
    );

    let safe_desc: String = description
        .chars()
        .filter(|c| !matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' | '\r' | '\n'))
        .collect();
    let safe_desc = if safe_desc.trim().is_empty() {
        "GG-OPT Snapshot".to_string()
    } else {
        safe_desc
    };
    let script = format!(
        "$ErrorActionPreference = 'Stop'; \
         Enable-ComputerRestore -Drive \"$env:SystemDrive\\\" -ErrorAction SilentlyContinue; \
         Checkpoint-Computer -Description '{safe_desc}' -RestorePointType 'MODIFY_SETTINGS' -ErrorAction Stop"
    );
    let res = run_powershell(&script);

    // Restore previous throttle frequency
    match prev {
        Some(v) => {
            let _ = registry::write_value(
                RegHive::Hklm,
                sr_path,
                "SystemRestorePointCreationFrequency",
                &v,
            );
        }
        None => {
            let _ = registry::delete_value(
                RegHive::Hklm,
                sr_path,
                "SystemRestorePointCreationFrequency",
            );
        }
    }

    res.map(|_| ()).map_err(|e| Win32Error::Command {
        program: "Checkpoint-Computer".into(),
        message: e.to_string(),
    })
}
