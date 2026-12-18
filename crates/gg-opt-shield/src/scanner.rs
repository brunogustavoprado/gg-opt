use crate::types::{ScanMode, ScanProgress, ShieldConfig, ThreatFinding, ThreatSeverity};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const MAX_SCAN_FILE_BYTES: u64 = 48 * 1024 * 1024;
const QUICK_FULL_MAX_DEPTH: usize = 8;
const CUSTOM_MAX_DEPTH: usize = 32;
const WORKER_THREADS: usize = 4;

const EICAR_PART_A: &str = r"X5O!P%@AP[4\PZX54(P^)7CC)7}$";
const EICAR_PART_B: &str = "EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*";

fn build_eicar_payload() -> String {
    format!("{EICAR_PART_A}{EICAR_PART_B}")
}

const GAME_FOLDER_PATTERNS: &[&str] = &[
    "\\steamapps\\common\\",
    "\\epic games\\",
    "\\riot games\\",
    "\\xboxgames\\",
    "\\gog galaxy\\games\\",
];

const SYSTEM_SKIP_DIR_PATTERNS: &[&str] = &[
    ":\\windows\\winsxs",
    ":\\windows\\installer",
    ":\\$recycle.bin",
    ":\\system volume information",
];

pub(crate) fn normalize_lower_win(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\");
    let stripped = raw.strip_prefix("\\\\?\\").unwrap_or(&raw);
    stripped.to_ascii_lowercase()
}

fn push_unique_path(out: &mut Vec<PathBuf>, seen: &mut HashSet<String>, candidate: PathBuf) {
    let key = normalize_lower_win(&candidate);
    if seen.insert(key) {
        out.push(candidate);
    }
}

#[cfg(windows)]
fn is_fixed_drive(root: &str) -> bool {
    use gg_opt_win32::to_wide_null;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    const DRIVE_FIXED: u32 = 3;
    type GetDriveTypeWFn = unsafe extern "system" fn(*const u16) -> u32;

    unsafe {
        let k32 = GetModuleHandleW(to_wide_null("kernel32.dll").as_ptr());
        if k32.is_null() {
            return Path::new(root).exists();
        }
        let Some(proc) = GetProcAddress(k32, b"GetDriveTypeW\0".as_ptr()) else {
            return Path::new(root).exists();
        };
        let get_drive_type: GetDriveTypeWFn = std::mem::transmute(proc);
        let wide = to_wide_null(root);
        get_drive_type(wide.as_ptr()) == DRIVE_FIXED && Path::new(root).exists()
    }
}

#[cfg(not(windows))]
fn is_fixed_drive(root: &str) -> bool {
    Path::new(root).exists()
}

#[cfg(windows)]
pub(crate) fn enumerate_running_process_paths() -> Vec<(u32, PathBuf)> {
    use gg_opt_win32::from_wide_slice;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Vec::new();
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        let mut out = Vec::new();
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 4 {
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if !h.is_null() {
                        let mut buf = [0u16; 1024];
                        let mut len = buf.len() as u32;
                        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
                        CloseHandle(h);
                        if ok != 0 && len > 0 {
                            let path_str = from_wide_slice(&buf[..len as usize]);
                            if !path_str.is_empty() {
                                out.push((pid, PathBuf::from(path_str)));
                            }
                        }
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        out
    }
}

#[cfg(not(windows))]
pub(crate) fn enumerate_running_process_paths() -> Vec<(u32, PathBuf)> {
    Vec::new()
}

pub fn collect_scan_roots(mode: ScanMode, custom_path: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();

    match mode {
        ScanMode::Quick => {
            if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
                let candidates = [
                    profile.join("Downloads"),
                    profile.join("Desktop"),
                    profile.join("Documents"),
                    profile.join("AppData").join("Local").join("Temp"),
                    profile
                        .join("AppData")
                        .join("Roaming")
                        .join("Microsoft")
                        .join("Windows")
                        .join("Start Menu")
                        .join("Programs")
                        .join("Startup"),
                ];
                for p in candidates {
                    if p.exists() {
                        push_unique_path(&mut roots, &mut seen, p);
                    }
                }
            }
            if let Some(temp) = std::env::var_os("TEMP").map(PathBuf::from) {
                if temp.exists() {
                    push_unique_path(&mut roots, &mut seen, temp);
                }
            }
            let public_dir = PathBuf::from(r"C:\Users\Public");
            if public_dir.exists() {
                push_unique_path(&mut roots, &mut seen, public_dir);
            }
        }
        ScanMode::Full => {
            let mut prioritized = Vec::new();
            if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
                prioritized.push(profile);
            }
            if let Some(pd) = std::env::var_os("ProgramData").map(PathBuf::from) {
                prioritized.push(pd);
            }
            if let Some(pf) = std::env::var_os("ProgramFiles").map(PathBuf::from) {
                prioritized.push(pf);
            }
            if let Some(pf86) = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from) {
                prioritized.push(pf86);
            }
            for p in prioritized {
                if p.exists() {
                    push_unique_path(&mut roots, &mut seen, p);
                }
            }

            let c_root = r"C:\";
            if Path::new(c_root).exists() && is_fixed_drive(c_root) {
                push_unique_path(&mut roots, &mut seen, PathBuf::from(c_root));
            }
            for letter in b'A'..=b'Z' {
                if letter == b'C' {
                    continue;
                }
                let drive = format!("{}:\\", letter as char);
                if Path::new(&drive).exists() && is_fixed_drive(&drive) {
                    push_unique_path(&mut roots, &mut seen, PathBuf::from(drive));
                }
            }
        }
        ScanMode::CustomPath => {
            if let Some(path) = custom_path {
                push_unique_path(&mut roots, &mut seen, path.to_path_buf());
            }
        }
        ScanMode::MemoryAndNet => {
            let self_pid = std::process::id();
            for (pid, exe_path) in enumerate_running_process_paths() {
                if pid == self_pid || !exe_path.exists() {
                    continue;
                }
                push_unique_path(&mut roots, &mut seen, exe_path);
            }
        }
    }

    roots
}

pub fn is_excluded(path: &Path, config: &ShieldConfig) -> bool {
    let lower = normalize_lower_win(path);
    let lower_trimmed = lower.trim_end_matches('\\');

    for excl in &config.exclusions {
        let trimmed = excl.trim();
        if trimmed.is_empty() {
            continue;
        }
        let excl_raw = trimmed.replace('/', "\\");
        let excl_stripped = excl_raw.strip_prefix("\\\\?\\").unwrap_or(&excl_raw);
        let excl_lower = excl_stripped.trim_end_matches('\\').to_ascii_lowercase();
        if excl_lower.is_empty() {
            continue;
        }
        if lower_trimmed == excl_lower
            || lower_trimmed.starts_with(&format!("{excl_lower}\\"))
        {
            return true;
        }
    }

    if config.exclude_game_folders {
        for pattern in GAME_FOLDER_PATTERNS {
            if lower.contains(pattern) {
                return true;
            }
        }
    }

    false
}

fn should_skip_system_dir(path: &Path) -> bool {
    let lower = normalize_lower_win(path);
    SYSTEM_SKIP_DIR_PATTERNS.iter().any(|p| lower.contains(p))
}

fn collect_files_recursive(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    config: &ShieldConfig,
    cancel: &AtomicBool,
    out: &mut Vec<PathBuf>,
    seen: &mut HashSet<String>,
    visited_dirs: &mut HashSet<String>,
) {
    if cancel.load(Ordering::Relaxed) || depth > max_depth {
        return;
    }
    let dir_key = normalize_lower_win(dir).trim_end_matches('\\').to_string();
    if !visited_dirs.insert(dir_key) {
        return;
    }
    if should_skip_system_dir(dir) || is_excluded(dir, config) {
        return;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }

        if meta.is_dir() {
            collect_files_recursive(
                &path,
                depth + 1,
                max_depth,
                config,
                cancel,
                out,
                seen,
                visited_dirs,
            );
        } else if meta.is_file() {
            if meta.len() > MAX_SCAN_FILE_BYTES {
                continue;
            }
            if is_excluded(&path, config) {
                continue;
            }
            if crate::analyzer::is_scannable_extension(&path) {
                push_unique_path(out, seen, path);
            }
        }
    }
}

fn gather_scan_targets(
    mode: ScanMode,
    custom_path: Option<&Path>,
    config: &ShieldConfig,
    cancel: &AtomicBool,
) -> Vec<PathBuf> {
    let roots = collect_scan_roots(mode, custom_path);
    let max_depth = match mode {
        ScanMode::Quick | ScanMode::Full => QUICK_FULL_MAX_DEPTH,
        ScanMode::CustomPath => CUSTOM_MAX_DEPTH,
        ScanMode::MemoryAndNet => 0,
    };

    let mut files = Vec::new();
    let mut seen = HashSet::new();
    let mut visited_dirs = HashSet::new();

    for root in roots {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !root.exists() || is_excluded(&root, config) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&root) else {
            continue;
        };
        if meta.is_file() {
            if meta.len() <= MAX_SCAN_FILE_BYTES {
                push_unique_path(&mut files, &mut seen, root);
            }
        } else if meta.is_dir() {
            collect_files_recursive(
                &root,
                0,
                max_depth,
                config,
                cancel,
                &mut files,
                &mut seen,
                &mut visited_dirs,
            );
        }
    }

    files
}

pub fn run_scan(
    mode: ScanMode,
    custom_path: Option<&Path>,
    config: &ShieldConfig,
    cancel: &AtomicBool,
    progress: &Arc<Mutex<ScanProgress>>,
) -> Vec<ThreatFinding> {
    if let Ok(mut p) = progress.lock() {
        p.running = true;
        p.mode = Some(mode);
        p.files_scanned = 0;
        p.files_total_est = 0;
        p.threats_found = 0;
        p.suspicious_found = 0;
        p.current_path.clear();
        p.last_completed_summary = None;
    }

    let files = gather_scan_targets(mode, custom_path, config, cancel);

    if let Ok(mut p) = progress.lock() {
        p.files_total_est = files.len() as u64;
    }

    if cancel.load(Ordering::Relaxed) || files.is_empty() {
        if let Ok(mut p) = progress.lock() {
            p.running = false;
            p.current_path.clear();
            p.last_completed_summary = Some(if cancel.load(Ordering::Relaxed) {
                "Varredura cancelada.".to_string()
            } else {
                "Varredura concluída: 0 arquivos elegíveis.".to_string()
            });
        }
        return Vec::new();
    }

    let next_idx = AtomicUsize::new(0);
    let findings_mutex = Mutex::new(Vec::<ThreatFinding>::new());
    let worker_count = WORKER_THREADS.min(files.len()).max(1);

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= files.len() {
                    break;
                }
                let path = &files[idx];

                if let Ok(mut p) = progress.lock() {
                    p.current_path = path.to_string_lossy().into_owned();
                }

                let finding = crate::analyzer::analyze_file(path).filter(|f| {
                    f.score >= 30
                        || matches!(
                            f.severity,
                            ThreatSeverity::Suspicious | ThreatSeverity::Critical
                        )
                });

                let mut is_critical = false;
                let mut is_suspicious = false;
                if let Some(ref f) = finding {
                    match f.severity {
                        ThreatSeverity::Critical => is_critical = true,
                        ThreatSeverity::Suspicious => is_suspicious = true,
                        ThreatSeverity::Clean => {
                            if f.score >= 30 {
                                is_suspicious = true;
                            }
                        }
                    }
                }

                if let Some(f) = finding {
                    if let Ok(mut guard) = findings_mutex.lock() {
                        guard.push(f);
                    }
                }

                if let Ok(mut p) = progress.lock() {
                    p.files_scanned += 1;
                    if is_critical {
                        p.threats_found += 1;
                    } else if is_suspicious {
                        p.suspicious_found += 1;
                    }
                }
            });
        }
    });

    let mut findings = findings_mutex.into_inner().unwrap_or_default();
    findings.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.file_name.cmp(&b.file_name))
    });

    if let Ok(mut p) = progress.lock() {
        p.current_path.clear();
        p.last_completed_summary = Some(if cancel.load(Ordering::Relaxed) {
            format!(
                "Varredura cancelada ({} arquivos verificados, {} achados).",
                p.files_scanned,
                findings.len()
            )
        } else {
            format!(
                "Varredura concluída: {} arquivos verificados, {} ameaças críticas, {} suspeitos.",
                p.files_scanned, p.threats_found, p.suspicious_found
            )
        });
    }

    findings
}

pub fn create_eicar_test_file() -> Result<PathBuf, String> {
    let base_dir = std::env::var_os("TEMP")
        .or_else(|| std::env::var_os("TMP"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    create_eicar_test_file_in(&base_dir)
}

pub fn create_eicar_test_file_in(dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Falha ao preparar diretório de teste EICAR: {e}"))?;
    let target = dir.join("gg_shield_eicar_test.com");
    let payload = build_eicar_payload();
    std::fs::write(&target, payload.as_bytes())
        .map_err(|e| format!("Falha ao gravar arquivo de teste EICAR: {e}"))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("gg_shield_scanner_{label}_{}_{nanos}", std::process::id()))
    }

    #[test]
    fn test_is_excluded_with_game_folders_and_custom_rules() {
        let mut config = ShieldConfig::default();
        config.exclude_game_folders = true;
        config.exclusions = vec!["C:\\MyTrustedLab\\".to_string()];

        assert!(is_excluded(
            Path::new(r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\cs2.exe"),
            &config
        ));
        assert!(is_excluded(
            Path::new(r"C:\Program Files\Epic Games\Fortnite\Fortnite.exe"),
            &config
        ));
        assert!(is_excluded(
            Path::new(r"C:\Riot Games\VALORANT\live\VALORANT.exe"),
            &config
        ));
        assert!(is_excluded(
            Path::new(r"D:\XboxGames\Halo Infinite\Content\HaloInfinite.exe"),
            &config
        ));
        assert!(is_excluded(
            Path::new(r"C:\GOG Galaxy\Games\Cyberpunk 2077\bin\x64\Cyberpunk2077.exe"),
            &config
        ));
        assert!(is_excluded(
            Path::new(r"c:\mytrustedlab\tools\helper.exe"),
            &config
        ));
        assert!(!is_excluded(
            Path::new(r"C:\Users\Player\Downloads\unknown_payload.exe"),
            &config
        ));

        config.exclude_game_folders = false;
        assert!(!is_excluded(
            Path::new(r"D:\SteamLibrary\steamapps\common\cs2\cs2.exe"),
            &config
        ));
    }

    #[test]
    fn test_collect_scan_roots_custom_path() {
        let custom = Path::new(r"C:\Temp\CustomTarget");
        let roots = collect_scan_roots(ScanMode::CustomPath, Some(custom));
        assert_eq!(roots, vec![custom.to_path_buf()]);

        let empty = collect_scan_roots(ScanMode::CustomPath, None);
        assert!(empty.is_empty());
    }

    #[test]
    fn test_eicar_test_helper_and_analysis() {
        let dir = unique_temp_dir("eicar");
        let eicar_path = create_eicar_test_file_in(&dir).expect("create eicar test file");
        let content = std::fs::read_to_string(&eicar_path).expect("read eicar file");
        assert_eq!(content, build_eicar_payload());
        assert_eq!(content.len(), 68);

        let finding = crate::analyzer::analyze_file(&eicar_path);
        assert!(finding.is_some(), "EICAR file should be flagged by analyzer");
        if let Some(f) = finding {
            assert!(f.score >= 30);
        }

        let _ = std::fs::remove_file(&eicar_path);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
