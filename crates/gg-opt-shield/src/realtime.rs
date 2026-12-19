use crate::types::{RealtimeAlert, ShieldConfig, ThreatFinding};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, UNIX_EPOCH};

pub const CANARY_MAGIC: &[u8] = b"GG_SHIELD_CANARY_V1_DO_NOT_MODIFY";
const CANARY_PAYLOAD: &[u8] =
    b"GG_SHIELD_CANARY_V1_DO_NOT_MODIFY\r\nDo not edit, rename or delete this anti-ransomware canary file.\r\n";
const CANARY_FILE_NAME: &str = "~gg_shield_canary_do_not_edit.xlsx";
const MAX_ALERTS: usize = 200;
const POLL_INTERVAL_MS: u64 = 1800;
const POLL_CHUNK_MS: u64 = 300;

static CONFIG_IO_LOCK: Mutex<()> = Mutex::new(());
static ARMED_CANARIES: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
static ALERT_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct RealtimeStateSnapshot {
    pub alerts: Vec<RealtimeAlert>,
    pub watcher_active: bool,
    pub honeypot_armed: bool,
    pub honeypot_canary_path: String,
}

pub fn config_file_path() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("GG-OPT").join("shield_config.json")
}

pub fn load_config() -> ShieldConfig {
    let _guard = CONFIG_IO_LOCK.lock().ok();
    load_config_from(&config_file_path())
}

pub fn save_config(config: &ShieldConfig) -> Result<(), String> {
    let _guard = CONFIG_IO_LOCK.lock().ok();
    save_config_to(&config_file_path(), config)
}

impl ShieldConfig {
    pub fn load() -> Self {
        load_config()
    }

    pub fn save(&self) -> Result<(), String> {
        save_config(self)
    }
}

fn load_config_from(path: &Path) -> ShieldConfig {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return ShieldConfig::default();
    };
    serde_json::from_str::<ShieldConfig>(&raw).unwrap_or_default()
}

fn save_config_to(path: &Path, config: &ShieldConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório de configuração: {e}"))?;
    }
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Falha ao serializar ShieldConfig: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("Falha ao salvar ShieldConfig: {e}"))
}

fn armed_set() -> &'static Mutex<HashSet<PathBuf>> {
    ARMED_CANARIES.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn canary_file_path() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let docs = PathBuf::from(profile).join("Documents");
        if docs.is_dir() {
            return docs.join(CANARY_FILE_NAME);
        }
    }
    std::env::temp_dir().join(CANARY_FILE_NAME)
}

pub fn arm_honeypot() -> Result<PathBuf, String> {
    let path = canary_file_path();
    arm_honeypot_at(&path)?;
    Ok(path)
}

fn arm_honeypot_at(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Falha ao preparar pasta do canário: {e}"))?;
        }
    }

    let already_intact = match std::fs::read(path) {
        Ok(existing) => existing == CANARY_PAYLOAD,
        Err(_) => false,
    };

    if !already_intact {
        // Clear hidden attribute before overwriting so Windows does not return AccessDenied.
        if path.exists() {
            set_windows_file_attributes(path, 0x0000_0080); // FILE_ATTRIBUTE_NORMAL
        }
        std::fs::write(path, CANARY_PAYLOAD)
            .map_err(|e| format!("Falha ao criar arquivo canário: {e}"))?;
    }

    set_windows_file_attributes(path, 0x0000_0002); // FILE_ATTRIBUTE_HIDDEN

    if let Ok(mut set) = armed_set().lock() {
        set.insert(path.to_path_buf());
    }
    Ok(())
}

pub fn check_honeypot_tampered(canary: &Path) -> bool {
    let was_armed = armed_set()
        .lock()
        .map(|set| set.contains(canary))
        .unwrap_or(false);
    if !was_armed {
        return false;
    }

    for attempt in 0..3 {
        match std::fs::read(canary) {
            Ok(bytes) => return bytes != CANARY_PAYLOAD,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => {
                if attempt < 2 {
                    std::thread::sleep(Duration::from_millis(80));
                }
            }
        }
    }
    false
}

fn set_windows_file_attributes(path: &Path, attrs: u32) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        type SetFileAttrsFn = unsafe extern "system" fn(*const u16, u32) -> i32;

        static SET_ATTRS: OnceLock<Option<SetFileAttrsFn>> = OnceLock::new();
        let func = *SET_ATTRS.get_or_init(|| {
            let k32 = to_wide_null("kernel32.dll");
            let h = GetModuleHandleW(k32.as_ptr());
            if h.is_null() {
                None
            } else {
                GetProcAddress(h, b"SetFileAttributesW\0".as_ptr())
                    .map(|p| std::mem::transmute_copy(&p))
            }
        });

        if let Some(set_fn) = func {
            let wide = to_wide_null(&path.to_string_lossy());
            let _ = set_fn(wide.as_ptr(), attrs);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (path, attrs);
    }
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn monitored_directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let profile_path = PathBuf::from(profile);
        dirs.push(profile_path.join("Downloads"));
        dirs.push(profile_path.join("Desktop"));
    }

    dirs.push(std::env::temp_dir());

    if let Some(appdata) = std::env::var_os("APPDATA") {
        let roaming = PathBuf::from(appdata);
        let startup = roaming
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup");
        dirs.push(roaming);
        dirs.push(startup);
    }

    let mut seen = HashSet::new();
    dirs.into_iter()
        .filter(|p| p.is_dir())
        .filter(|p| seen.insert(p.to_string_lossy().to_ascii_lowercase()))
        .collect()
}

fn is_path_excluded(path: &Path, config: &ShieldConfig) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();

    if lower.ends_with(CANARY_FILE_NAME) || lower.contains("\\gg-opt\\") {
        return true;
    }

    for ex in &config.exclusions {
        let ex_trimmed = ex.trim();
        if ex_trimmed.is_empty() {
            continue;
        }
        let ex_lower = ex_trimmed.to_ascii_lowercase();
        if lower.starts_with(&ex_lower) || lower.contains(&ex_lower) {
            return true;
        }
    }

    if config.exclude_game_folders {
        const GAME_MARKERS: &[&str] = &[
            "\\steamapps\\",
            "\\steam\\",
            "\\epic games\\",
            "\\riot games\\",
            "\\ubisoft\\",
            "\\battle.net\\",
            "\\ea games\\",
            "\\gog galaxy\\",
            "\\xboxgames\\",
        ];
        if GAME_MARKERS.iter().any(|marker| lower.contains(marker)) {
            return true;
        }
    }

    false
}

fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0);
    Some((mtime_nanos, meta.len()))
}

fn collect_shallow_snapshot(
    roots: &[PathBuf],
    config: &ShieldConfig,
) -> HashMap<PathBuf, (u64, u64)> {
    let mut map = HashMap::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if is_path_excluded(&path, config) {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_file() {
                if crate::analyzer::is_scannable_extension(&path) {
                    if let Some(stamp) = file_stamp(&path) {
                        map.insert(path, stamp);
                    }
                }
            } else if ft.is_dir() {
                // Depth-1 scan to catch newly dropped payloads in immediate subfolders.
                let Ok(sub_entries) = std::fs::read_dir(&path) else {
                    continue;
                };
                for sub in sub_entries.flatten() {
                    let sub_path = sub.path();
                    if is_path_excluded(&sub_path, config) {
                        continue;
                    }
                    if sub.file_type().map(|t| t.is_file()).unwrap_or(false)
                        && crate::analyzer::is_scannable_extension(&sub_path)
                    {
                        if let Some(stamp) = file_stamp(&sub_path) {
                            map.insert(sub_path, stamp);
                        }
                    }
                }
            }
        }
    }
    map
}

trait IntoOptionalFinding {
    fn into_finding(self) -> Option<ThreatFinding>;
}

impl IntoOptionalFinding for ThreatFinding {
    fn into_finding(self) -> Option<ThreatFinding> {
        Some(self)
    }
}

impl IntoOptionalFinding for Option<ThreatFinding> {
    fn into_finding(self) -> Option<ThreatFinding> {
        self
    }
}

impl<E> IntoOptionalFinding for Result<ThreatFinding, E> {
    fn into_finding(self) -> Option<ThreatFinding> {
        self.ok()
    }
}

fn push_alert(alerts: &Arc<Mutex<Vec<RealtimeAlert>>>, alert: RealtimeAlert) {
    if let Ok(mut guard) = alerts.lock() {
        guard.insert(0, alert);
        if guard.len() > MAX_ALERTS {
            guard.truncate(MAX_ALERTS);
        }
    }
}

fn next_alert_id(prefix: &str) -> String {
    let seq = ALERT_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{seq}")
}

pub fn start_realtime_loop(
    config: Arc<Mutex<ShieldConfig>>,
    alerts: Arc<Mutex<Vec<RealtimeAlert>>>,
    watcher_active: Arc<AtomicBool>,
    honeypot_armed: Arc<AtomicBool>,
    honeypot_path_out: Arc<Mutex<String>>,
    stop_flag: Arc<AtomicBool>,
    wake: Arc<dyn Fn() + Send + Sync>,
    on_finding: Arc<dyn Fn(ThreatFinding, bool) -> Option<String> + Send + Sync>,
) {
    let _ = std::thread::Builder::new()
        .name("gg-shield-realtime".to_string())
        .spawn(move || {
            let mut snapshot: HashMap<PathBuf, (u64, u64)> = HashMap::new();
            let mut baseline_built = false;

            while !stop_flag.load(Ordering::Relaxed) {
                let (rt_on, hp_on) = config
                    .lock()
                    .map(|g| (g.realtime_enabled, g.ransomware_honeypot_enabled))
                    .unwrap_or((false, false));

                if !rt_on && !hp_on {
                    watcher_active.store(false, Ordering::Relaxed);
                    if !snapshot.is_empty() {
                        snapshot.clear();
                        baseline_built = false;
                    }
                    // Idle sleep: minimal wakeups when Shield realtime is disabled.
                    for _ in 0..4 {
                        if stop_flag.load(Ordering::Relaxed) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(500));
                    }
                    continue;
                }

                let cfg = config
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();

                // 1. Anti-ransomware honeypot check/arming.
                if cfg.ransomware_honeypot_enabled {
                    let current_canary = {
                        let stored = honeypot_path_out
                            .lock()
                            .map(|s| s.clone())
                            .unwrap_or_default();
                        if stored.is_empty() {
                            canary_file_path()
                        } else {
                            PathBuf::from(stored)
                        }
                    };

                    if !honeypot_armed.load(Ordering::Relaxed) {
                        if let Ok(armed_path) = arm_honeypot() {
                            if let Ok(mut out) = honeypot_path_out.lock() {
                                *out = armed_path.to_string_lossy().into_owned();
                            }
                            honeypot_armed.store(true, Ordering::Relaxed);
                        }
                    } else if check_honeypot_tampered(&current_canary) {
                        let fg = gg_opt_win32::fps_tracker::foreground_any_app_pid();
                        let fg_desc = match &fg {
                            Some((exe, pid)) => format!("Processo em primeiro plano: {exe} (PID {pid})"),
                            None => "Nenhum processo em primeiro plano identificado".to_string(),
                        };

                        let alert = RealtimeAlert {
                            id: next_alert_id("canary"),
                            title: "ALERTA CRÍTICO: Possível Ransomware Detectado!".to_string(),
                            details: format!(
                                "O arquivo canário anti-ransomware foi modificado ou removido: {}. {}",
                                current_canary.display(),
                                fg_desc
                            ),
                            path: Some(current_canary.clone()),
                            pid: fg.as_ref().map(|(_, pid)| *pid),
                            score: 100,
                            timestamp: crate::analyzer::current_timestamp_str(),
                            is_ransomware_canary: true,
                            handled: false,
                        };
                        push_alert(&alerts, alert);
                        (wake)();

                        if let Ok(rearmed) = arm_honeypot() {
                            if let Ok(mut out) = honeypot_path_out.lock() {
                                *out = rearmed.to_string_lossy().into_owned();
                            }
                            honeypot_armed.store(true, Ordering::Relaxed);
                        } else {
                            honeypot_armed.store(false, Ordering::Relaxed);
                        }
                    }
                } else {
                    honeypot_armed.store(false, Ordering::Relaxed);
                }

                // 2. Shallow folder watcher for newly dropped/modified executable or script payloads.
                if cfg.realtime_enabled {
                    watcher_active.store(true, Ordering::Relaxed);
                    let dirs = monitored_directories();
                    let current = collect_shallow_snapshot(&dirs, &cfg);

                    if !baseline_built {
                        snapshot = current;
                        baseline_built = true;
                    } else {
                        for (path, stamp) in &current {
                            let changed = match snapshot.get(path) {
                                Some(prev) => prev != stamp,
                                None => true,
                            };
                            if !changed {
                                continue;
                            }

                            if let Some(finding) =
                                IntoOptionalFinding::into_finding(crate::analyzer::analyze_file(path))
                            {
                                if finding.score >= 60 {
                                    let reason_summary = if finding.reasons.is_empty() {
                                        finding.threat_name.clone()
                                    } else {
                                        finding.reasons.join("; ")
                                    };
                                    let f_path = finding.path.clone();
                                    let f_name = finding.file_name.clone();
                                    let f_score = finding.score;
                                    let auto_q_note = (on_finding)(
                                        finding,
                                        cfg.auto_quarantine_critical,
                                    );
                                    let details = if let Some(note) = auto_q_note {
                                        format!("{reason_summary} · {note}")
                                    } else {
                                        reason_summary
                                    };
                                    let alert = RealtimeAlert {
                                        id: next_alert_id("rt"),
                                        title: format!(
                                            "Arquivo suspeito em tempo real: {} (Score {})",
                                            f_name, f_score
                                        ),
                                        details,
                                        path: Some(f_path),
                                        pid: None,
                                        score: f_score,
                                        timestamp: crate::analyzer::current_timestamp_str(),
                                        is_ransomware_canary: false,
                                        handled: false,
                                    };
                                    push_alert(&alerts, alert);
                                    (wake)();
                                }
                            }
                        }
                        snapshot = current;
                    }
                } else {
                    watcher_active.store(false, Ordering::Relaxed);
                    snapshot.clear();
                    baseline_built = false;
                }

                // Responsive 1800ms wait split into 300ms chunks for fast shutdown.
                let chunks = POLL_INTERVAL_MS / POLL_CHUNK_MS;
                for _ in 0..chunks {
                    if stop_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(POLL_CHUNK_MS));
                }
            }

            watcher_active.store(false, Ordering::Relaxed);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_test_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("gg_opt_shield_test_{tag}_{}_{}", std::process::id(), nanos))
    }

    #[test]
    fn honeypot_arm_and_tamper_detection() {
        let dir = unique_test_dir("honeypot");
        std::fs::create_dir_all(&dir).expect("create test dir");
        let canary = dir.join(CANARY_FILE_NAME);

        // Unarmed path must not report tampering even when missing.
        assert!(!check_honeypot_tampered(&canary));

        arm_honeypot_at(&canary).expect("arm honeypot");
        assert!(canary.exists());
        assert!(!check_honeypot_tampered(&canary));

        // Simulate ransomware encryption/modification.
        set_windows_file_attributes(&canary, 0x0000_0080);
        std::fs::write(&canary, b"ENCRYPTED_BY_RANSOMWARE").expect("tamper canary");
        assert!(check_honeypot_tampered(&canary));

        // Rearm should restore clean state.
        arm_honeypot_at(&canary).expect("rearm honeypot");
        assert!(!check_honeypot_tampered(&canary));

        // Deletion/rename must also trigger tampering.
        std::fs::remove_file(&canary).expect("delete canary");
        assert!(check_honeypot_tampered(&canary));

        if let Ok(mut set) = armed_set().lock() {
            set.remove(&canary);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shield_config_round_trip() {
        let dir = unique_test_dir("config");
        let cfg_path = dir.join("shield_config.json");

        let original = ShieldConfig {
            realtime_enabled: false,
            ransomware_honeypot_enabled: true,
            auto_quarantine_critical: true,
            cloud_lookup_enabled: false,
            virustotal_api_key: "vt-test-key-123".to_string(),
            exclude_game_folders: false,
            exclusions: vec![r"D:\Games".to_string(), r"C:\Dev".to_string()],
            c2_hosts_shield_enabled: true,
            total_scans_run: 7,
            total_threats_neutralized: 3,
        };

        save_config_to(&cfg_path, &original).expect("save config");
        let loaded = load_config_from(&cfg_path);

        assert_eq!(loaded.realtime_enabled, original.realtime_enabled);
        assert_eq!(
            loaded.ransomware_honeypot_enabled,
            original.ransomware_honeypot_enabled
        );
        assert_eq!(
            loaded.auto_quarantine_critical,
            original.auto_quarantine_critical
        );
        assert_eq!(loaded.cloud_lookup_enabled, original.cloud_lookup_enabled);
        assert_eq!(loaded.virustotal_api_key, original.virustotal_api_key);
        assert_eq!(loaded.exclude_game_folders, original.exclude_game_folders);
        assert_eq!(loaded.exclusions, original.exclusions);
        assert_eq!(
            loaded.c2_hosts_shield_enabled,
            original.c2_hosts_shield_enabled
        );
        assert_eq!(loaded.total_scans_run, original.total_scans_run);
        assert_eq!(
            loaded.total_threats_neutralized,
            original.total_threats_neutralized
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
