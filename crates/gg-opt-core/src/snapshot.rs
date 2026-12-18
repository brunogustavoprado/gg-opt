use crate::tweak::{DiffItem, TweakOp};
use gg_opt_win32::commands::run_hidden;
use gg_opt_win32::registry::{self, format_reg_export_line, RegHive, RegValue};
use gg_opt_win32::services::{self, ServiceStartType};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SnapshotEntry {
    Registry {
        hive: RegHive,
        path: String,
        name: String,
        previous: Option<RegValue>,
    },
    Service {
        name: String,
        previous: Option<ServiceStartType>,
    },
    Task {
        path: String,
        revert_enabled: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
    pub id: String,
    pub name: String,
    pub created_unix_secs: u64,
    pub entries: Vec<SnapshotEntry>,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct SnapshotSummary {
    pub id: String,
    pub name: String,
    pub created_unix_secs: u64,
    pub entry_count: usize,
    pub dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ApplyResult {
    pub target: String,
    pub success: bool,
    pub message: String,
}

pub struct SnapshotEngine;

impl SnapshotEngine {
    pub fn snapshots_root() -> PathBuf {
        let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
        PathBuf::from(base).join("GG-OPT").join("snapshots")
    }

    pub fn build_emergency_reg(entries: &[SnapshotEntry]) -> String {
        let mut out = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
        let mut grouped: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();

        for entry in entries {
            if let SnapshotEntry::Registry {
                hive,
                path,
                name,
                previous,
            } = entry
            {
                let key = (hive.as_reg_header().to_string(), path.clone());
                let line = match previous {
                    Some(v) => format_reg_export_line(name, v),
                    None if name.is_empty() => "@=-".to_string(),
                    None => format!("\"{}\"=-", name.replace('\\', "\\\\").replace('"', "\\\"")),
                };
                grouped.entry(key).or_default().push(line);
            }
        }

        for ((hive, path), lines) in grouped {
            out.push_str(&format!("[{hive}\\{path}]\r\n"));
            for line in lines {
                out.push_str(&line);
                out.push_str("\r\n");
            }
            out.push_str("\r\n");
        }
        out
    }

    pub fn create_snapshot(name: &str, items: &[DiffItem]) -> std::io::Result<SnapshotManifest> {
        let root = Self::snapshots_root();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let ts = now.as_secs();
        let ts_ms = now.as_millis();
        let safe_name: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
            .collect();
        let id = format!("{ts_ms}_{safe_name}");
        let dir = root.join(&id);
        fs::create_dir_all(&dir)?;

        let mut entries = Vec::new();
        for item in items {
            match &item.op {
                TweakOp::RegSet {
                    hive, path, name, ..
                }
                | TweakOp::RegDeleteValue { hive, path, name } => {
                    let prev = registry::read_value(*hive, path, name).ok().flatten();
                    entries.push(SnapshotEntry::Registry {
                        hive: *hive,
                        path: path.clone(),
                        name: name.clone(),
                        previous: prev,
                    });
                }
                TweakOp::ServiceStart { name, .. } => {
                    let prev = services::query_service_start_type(name).ok().flatten();
                    entries.push(SnapshotEntry::Service {
                        name: name.clone(),
                        previous: prev,
                    });
                }
                TweakOp::ScheduledTask { path, enabled } => {
                    entries.push(SnapshotEntry::Task {
                        path: path.clone(),
                        revert_enabled: !*enabled,
                    });
                }
                _ => {}
            }
        }

        let entries_json = serde_json::to_string(&entries).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(entries_json.as_bytes());
        let sha256 = format!("{:x}", hasher.finalize());

        let manifest = SnapshotManifest {
            id: id.clone(),
            name: name.to_string(),
            created_unix_secs: ts,
            entries: entries.clone(),
            sha256,
        };

        let manifest_path = dir.join("manifest.json");
        let reg_path = dir.join("emergency_rollback.reg");
        let cmd_path = dir.join("emergency_rollback.cmd");

        fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap_or_default())?;
        let reg_text = Self::build_emergency_reg(&entries);
        let mut reg_utf16le = Vec::with_capacity(2 + reg_text.len() * 2);
        reg_utf16le.extend_from_slice(&[0xFF, 0xFE]);
        for unit in reg_text.encode_utf16() {
            reg_utf16le.extend_from_slice(&unit.to_le_bytes());
        }
        fs::write(&reg_path, reg_utf16le)?;
        fs::write(
            &cmd_path,
            "@echo off\r\nreg import \"%~dp0emergency_rollback.reg\"\r\npause\r\n",
        )?;

        Ok(manifest)
    }

    pub fn list_snapshots() -> Vec<SnapshotSummary> {
        let root = Self::snapshots_root();
        let Ok(read_dir) = fs::read_dir(&root) else {
            return vec![];
        };
        let mut list = Vec::new();
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let manifest_path = path.join("manifest.json");
                if let Ok(raw) = fs::read_to_string(&manifest_path) {
                    if let Ok(m) = serde_json::from_str::<SnapshotManifest>(&raw) {
                        list.push(SnapshotSummary {
                            id: m.id,
                            name: m.name,
                            created_unix_secs: m.created_unix_secs,
                            entry_count: m.entries.len(),
                            dir: path,
                        });
                    }
                }
            }
        }
        list.sort_by(|a, b| b.created_unix_secs.cmp(&a.created_unix_secs));
        list
    }

    pub fn apply_plan(items: &[DiffItem]) -> Vec<ApplyResult> {
        items.iter().map(Self::apply_single_item).collect()
    }

    pub fn apply_single_item(item: &DiffItem) -> ApplyResult {
        let res: std::result::Result<(), String> = match &item.op {
            TweakOp::RegSet {
                hive,
                path,
                name,
                value,
            } => registry::write_value(*hive, path, name, value).map_err(|e| e.to_string()),
            TweakOp::RegDeleteValue { hive, path, name } => {
                registry::delete_value(*hive, path, name).map_err(|e| e.to_string())
            }
            TweakOp::RegDeleteKey { hive, path } => {
                registry::delete_key_tree(*hive, path).map_err(|e| e.to_string())
            }
            TweakOp::ServiceStart { name, start_type } => {
                if *start_type == ServiceStartType::Disabled {
                    let _ = services::stop_service(name);
                }
                services::set_service_start_type(name, *start_type).map_err(|e| e.to_string())
            }
            TweakOp::ScheduledTask { path, enabled } => {
                let flag = if *enabled { "/Enable" } else { "/Disable" };
                run_hidden("schtasks.exe", &["/Change", "/TN", path, flag])
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            TweakOp::PowerCfg { args, .. } => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                run_hidden("powercfg.exe", &refs)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            TweakOp::BcdEdit { args, .. } => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                run_hidden("bcdedit.exe", &refs)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            TweakOp::FsUtil { args, .. } => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                run_hidden("fsutil.exe", &refs)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            TweakOp::Command { program, args, .. } => {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                run_hidden(program, &refs)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            TweakOp::Note { .. } => Ok(()),
        };

        match res {
            Ok(()) => ApplyResult {
                target: item.target.clone(),
                success: true,
                message: format!("Applied: {}", item.after),
            },
            Err(e) => ApplyResult {
                target: item.target.clone(),
                success: false,
                message: e,
            },
        }
    }

    pub fn rollback_snapshot(dir: &Path) -> Vec<ApplyResult> {
        let manifest_path = dir.join("manifest.json");
        let Ok(raw) = fs::read_to_string(&manifest_path) else {
            return vec![ApplyResult {
                target: manifest_path.display().to_string(),
                success: false,
                message: "Cannot read snapshot manifest.json".into(),
            }];
        };
        let Ok(manifest) = serde_json::from_str::<SnapshotManifest>(&raw) else {
            return vec![ApplyResult {
                target: manifest_path.display().to_string(),
                success: false,
                message: "Invalid manifest.json".into(),
            }];
        };

        if !manifest.sha256.is_empty() {
            let entries_json = serde_json::to_string(&manifest.entries).unwrap_or_default();
            let mut hasher = Sha256::new();
            hasher.update(entries_json.as_bytes());
            let expected = format!("{:x}", hasher.finalize());
            if expected != manifest.sha256 {
                return vec![ApplyResult {
                    target: manifest_path.display().to_string(),
                    success: false,
                    message: "Snapshot integrity check failed (SHA-256 mismatch)".into(),
                }];
            }
        }

        let mut results = Vec::new();
        for entry in manifest.entries.iter().rev() {
            match entry {
                SnapshotEntry::Registry {
                    hive,
                    path,
                    name,
                    previous,
                } => {
                    let r = match previous {
                        Some(v) => registry::write_value(*hive, path, name, v),
                        None => registry::delete_value(*hive, path, name),
                    };
                    results.push(ApplyResult {
                        target: format!(r"{hive}\{path}\{name}"),
                        success: r.is_ok(),
                        message: r
                            .map(|_| "Restored".into())
                            .unwrap_or_else(|e| e.to_string()),
                    });
                }
                SnapshotEntry::Service { name, previous } => {
                    if let Some(prev_start) = previous {
                        let r = services::set_service_start_type(name, *prev_start);
                        results.push(ApplyResult {
                            target: format!("Service: {name}"),
                            success: r.is_ok(),
                            message: r
                                .map(|_| format!("Restored to {prev_start}"))
                                .unwrap_or_else(|e| e.to_string()),
                        });
                    }
                }
                SnapshotEntry::Task {
                    path,
                    revert_enabled,
                } => {
                    let flag = if *revert_enabled {
                        "/Enable"
                    } else {
                        "/Disable"
                    };
                    let r = run_hidden("schtasks.exe", &["/Change", "/TN", path, flag]);
                    results.push(ApplyResult {
                        target: format!("Task: {path}"),
                        success: r.is_ok(),
                        message: r
                            .map(|_| "Restored".into())
                            .unwrap_or_else(|e| e.to_string()),
                    });
                }
            }
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emergency_reg_formats_set_and_delete() {
        let entries = vec![
            SnapshotEntry::Registry {
                hive: RegHive::Hklm,
                path: r"SOFTWARE\Policies\Microsoft\Windows\DataCollection".into(),
                name: "AllowTelemetry".into(),
                previous: Some(RegValue::Dword(1)),
            },
            SnapshotEntry::Registry {
                hive: RegHive::Hkcu,
                path: r"Software\Policies\Microsoft\Windows\WindowsAI".into(),
                name: "TurnOffWindowsCopilot".into(),
                previous: None,
            },
        ];
        let reg = SnapshotEngine::build_emergency_reg(&entries);
        assert!(reg.starts_with("Windows Registry Editor Version 5.00"));
        assert!(reg.contains("\"AllowTelemetry\"=dword:00000001"));
        assert!(reg.contains("\"TurnOffWindowsCopilot\"=-"));
    }
}
