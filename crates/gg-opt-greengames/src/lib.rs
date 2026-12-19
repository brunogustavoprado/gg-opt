pub mod achievements;

use achievements::{AchievementUnlockToast, AchievementsManager, GameAchievementsSnapshot};
use gg_opt_win32::game_scanner::{launch_game, open_install_folder, DetectedGame, GamePlatform};
use gg_opt_win32::speake::winhttp_download_bytes;
use librqbit::api::TorrentIdOrHash;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Session, SessionOptions,
    TorrentStatsState,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::sync::oneshot;

pub const DEFAULT_GREEN_CLOUD_ENDPOINT: &str =
    "https://gzpyombzlkmmzzxpfhgd.supabase.co/functions/v1/green-catalog";
const DEFAULT_GREEN_CLOUD_APIKEY: &str = "sb_publishable_ryJeFYLb4XmA50UjdV8QrA_lbKSXgOZ";
const DEFAULT_ACCEPT_LANGUAGE: &str = "pt-BR,pt;q=0.9,en-US;q=0.8,en;q=0.7";

pub const SAMPLE_CATALOG_JSON: &str = r#"{
  "name": "Green",
  "downloads": [
    {
      "title": "Lake Ville meu Jogo",
      "uris": [
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=LakeVille"
      ],
      "uploadDate": "2024-10-10T23:00:00.000Z",
      "fileSize": "130.1 GB"
    }
  ]
}"#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GreenGameEntry {
    pub id: String,
    #[serde(alias = "name")]
    pub title: String,
    #[serde(alias = "magnet_uri", alias = "url")]
    pub magnet: String,
    pub uris: Vec<String>,
    #[serde(alias = "uriGroups")]
    pub uri_groups: Vec<Vec<String>>,
    #[serde(alias = "cover", alias = "image")]
    pub cover_url: String,
    #[serde(alias = "desc")]
    pub description: String,
    #[serde(alias = "category")]
    pub genre: String,
    #[serde(alias = "size_text", alias = "fileSize", alias = "file_size")]
    pub size: String,
    pub version: String,
    #[serde(alias = "developer")]
    pub author: String,
    #[serde(alias = "uploadDate")]
    pub upload_date: String,
    #[serde(alias = "exe", alias = "exe_path")]
    pub exe_rel_path: String,
}

impl Default for GreenGameEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            magnet: String::new(),
            uris: Vec::new(),
            uri_groups: Vec::new(),
            cover_url: String::new(),
            description: String::new(),
            genre: "Indie".to_string(),
            size: String::new(),
            version: String::new(),
            author: String::new(),
            upload_date: String::new(),
            exe_rel_path: String::new(),
        }
    }
}

impl GreenGameEntry {
    pub fn has_magnet(&self) -> bool {
        let low = self.magnet.trim().to_ascii_lowercase();
        low.starts_with("magnet:?") || low.ends_with(".torrent")
    }

    pub fn direct_http_urls(&self) -> Vec<String> {
        for group in &self.uri_groups {
            let valid: Vec<String> = group
                .iter()
                .map(|u| u.trim().to_string())
                .filter(|u| {
                    let low = u.to_ascii_lowercase();
                    (low.starts_with("https://") || low.starts_with("http://"))
                        && !low.ends_with(".torrent")
                })
                .collect();
            if !valid.is_empty() {
                return valid;
            }
        }
        let mut from_uris: Vec<String> = self
            .uris
            .iter()
            .map(|u| u.trim().to_string())
            .filter(|u| {
                let low = u.to_ascii_lowercase();
                low.starts_with("https://") && !low.ends_with(".torrent")
            })
            .collect();
        if from_uris.is_empty() {
            let low = self.magnet.trim().to_ascii_lowercase();
            if low.starts_with("https://") && !low.ends_with(".torrent") {
                from_uris.push(self.magnet.trim().to_string());
            }
        }
        from_uris
    }

    pub fn has_direct_http(&self) -> bool {
        !self.direct_http_urls().is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledGreenGame {
    pub game_id: String,
    pub install_dir: String,
    pub exe_path: Option<String>,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GreenGamesPersist {
    pub catalog_url: String,
    pub local_json_path: String,
    pub download_dir: String,
    pub cached_games: Vec<GreenGameEntry>,
    pub installed: HashMap<String, InstalledGreenGame>,
}

impl Default for GreenGamesPersist {
    fn default() -> Self {
        Self {
            catalog_url: String::new(),
            local_json_path: String::new(),
            download_dir: default_download_dir().to_string_lossy().into_owned(),
            cached_games: Vec::new(),
            installed: HashMap::new(),
        }
    }
}

impl GreenGamesPersist {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("GG-OPT").join("green_games.json")
    }

    pub fn load() -> Self {
        let mut st: Self = match fs::read_to_string(Self::path()) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        if st.download_dir.trim().is_empty() {
            st.download_dir = default_download_dir().to_string_lossy().into_owned();
        }
        // Purge any legacy custom URL or local JSON catalog overrides so only official Cloud catalog is used
        if !st.catalog_url.is_empty() || !st.local_json_path.is_empty() {
            st.catalog_url.clear();
            st.local_json_path.clear();
            st.cached_games.clear();
            let _ = st.save();
        }
        st
    }

    pub fn save(&self) -> std::io::Result<()> {
        static SAVE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        let _guard = SAVE_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let path = Self::path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &json).is_ok() && fs::rename(&tmp, &path).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
        fs::write(&path, json)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadState {
    Idle,
    FetchingMetadata,
    Downloading,
    Paused,
    Completed,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub game_id: String,
    pub title: String,
    pub state: DownloadState,
    pub progress_bytes: u64,
    pub total_bytes: u64,
    pub progress_pct: f32,
    pub download_speed_bps: f64,
    pub upload_speed_bps: f64,
    pub peers_live: usize,
    pub peers_seen: usize,
    pub eta_secs: Option<u64>,
    pub output_dir: String,
}

#[derive(Debug, Clone)]
pub struct GreenGamesSnapshot {
    pub games: Vec<GreenGameEntry>,
    pub installed: HashMap<String, InstalledGreenGame>,
    pub downloads: HashMap<String, DownloadProgress>,
    pub catalog_url: String,
    pub local_json_path: String,
    pub download_dir: String,
    pub last_sync_status: Option<String>,
    pub syncing: bool,
}

pub fn default_download_dir() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return PathBuf::from(profile).join("GreenGames");
    }
    PathBuf::from(r"C:\Users\Public\GreenGames")
}

pub fn covers_cache_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("GG-OPT").join("green_games_covers")
}

pub fn slugify_id(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "game".to_string()
    } else {
        out
    }
}

pub fn is_valid_magnet_or_torrent_url(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    low.starts_with("magnet:?") || low.starts_with("https://")
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCatalog {
    Hydra {
        #[serde(default)]
        name: String,
        downloads: Vec<GreenGameEntry>,
    },
    Wrapped {
        #[serde(default)]
        name: String,
        games: Vec<GreenGameEntry>,
    },
    Array(Vec<GreenGameEntry>),
}

pub fn parse_catalog_json(raw: &str) -> Result<Vec<GreenGameEntry>, String> {
    let cleaned = raw.trim().trim_start_matches('\u{FEFF}');
    if cleaned.is_empty() {
        return Err("JSON do catálogo está vazio.".to_string());
    }
    let parsed: RawCatalog = serde_json::from_str(cleaned)
        .map_err(|e| format!("JSON inválido no catálogo Green Games: {e}"))?;
    let (raw_source_name, raw_list) = match parsed {
        RawCatalog::Hydra { name, downloads } => (name, downloads),
        RawCatalog::Wrapped { name, games } => (name, games),
        RawCatalog::Array(games) => (String::new(), games),
    };
    let source_name = raw_source_name.trim().to_string();

    let mut used_ids: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(raw_list.len());
    for mut g in raw_list {
        g.title = g.title.trim().to_string();
        g.magnet = g.magnet.trim().to_string();
        g.uris = g
            .uris
            .into_iter()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .collect();
        g.uri_groups = g
            .uri_groups
            .into_iter()
            .map(|grp| {
                grp.into_iter()
                    .map(|u| u.trim().to_string())
                    .filter(|u| {
                        let low = u.to_ascii_lowercase();
                        low.starts_with("https://") || low.starts_with("http://")
                    })
                    .collect::<Vec<String>>()
            })
            .filter(|grp| !grp.is_empty())
            .collect();
        if g.magnet.is_empty() && !g.uris.is_empty() {
            if let Some(m) = g
                .uris
                .iter()
                .find(|u| u.to_ascii_lowercase().starts_with("magnet:?"))
            {
                g.magnet = m.clone();
            } else if let Some(h) = g
                .uris
                .iter()
                .find(|u| u.to_ascii_lowercase().starts_with("https://"))
            {
                g.magnet = h.clone();
            }
        }
        g.cover_url = g.cover_url.trim().to_string();
        g.description = g.description.trim().to_string();
        g.genre = g.genre.trim().to_string();
        g.size = g.size.trim().to_string();
        g.version = g.version.trim().to_string();
        g.author = g.author.trim().to_string();
        g.upload_date = g.upload_date.trim().to_string();
        g.exe_rel_path = g.exe_rel_path.trim().to_string();

        if g.title.is_empty()
            || (!is_valid_magnet_or_torrent_url(&g.magnet) && !g.has_direct_http())
        {
            continue;
        }

        let base_id = if g.id.trim().is_empty() {
            slugify_id(&g.title)
        } else {
            slugify_id(&g.id)
        };
        let mut unique_id = base_id.clone();
        let mut suffix = 2usize;
        while !used_ids.insert(unique_id.clone()) {
            unique_id = format!("{base_id}-{suffix}");
            suffix += 1;
        }
        g.id = unique_id;

        if g.author.is_empty() && !source_name.is_empty() {
            g.author = source_name.clone();
        }
        if g.genre.is_empty() {
            g.genre = "Indie".to_string();
        }
        out.push(g);
    }

    if out.is_empty() {
        return Err(
            "Nenhum jogo válido encontrado (cada entrada precisa de 'title' e 'magnet' iniciando com magnet:? ou https://)."
                .to_string(),
        );
    }
    Ok(out)
}

fn is_ignored_helper_exe(file_name_low: &str) -> bool {
    const SKIP: &[&str] = &[
        "unins",
        "uninstall",
        "setup",
        "vcredist",
        "dxsetup",
        "dotnet",
        "ndp4",
        "ueprereq",
        "redist",
        "crashreport",
        "crashhandler",
        "unitycrashhandler",
        "easyanticheat_setup",
    ];
    SKIP.iter().any(|pat| file_name_low.contains(pat))
}

pub fn find_game_exe(install_dir: &Path, exe_rel_path: &str) -> Option<String> {
    if !install_dir.is_dir() {
        return None;
    }
    let rel_trimmed = exe_rel_path.trim();
    if !rel_trimmed.is_empty() && !rel_trimmed.contains("..") {
        let candidate = install_dir.join(rel_trimmed);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }

    let mut stack: Vec<(PathBuf, usize)> = vec![(install_dir.to_path_buf(), 0)];
    let mut best: Option<(u64, PathBuf)> = None;

    while let Some((dir, depth)) = stack.pop() {
        if depth > 5 {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let p = entry.path();
            if ft.is_dir() {
                stack.push((p, depth + 1));
            } else if ft.is_file() {
                let is_exe = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|e| e.eq_ignore_ascii_case("exe"))
                    .unwrap_or(false);
                if !is_exe {
                    continue;
                }
                let name_low = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if is_ignored_helper_exe(&name_low) {
                    continue;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if best.as_ref().map(|(b, _)| size > *b).unwrap_or(true) {
                    best = Some((size, p));
                }
            }
        }
    }

    best.map(|(_, p)| p.to_string_lossy().into_owned())
}

pub fn format_speed_bps(bps: f64) -> String {
    if !bps.is_finite() || bps <= 0.0 {
        return "0 KB/s".to_string();
    }
    let kbs = bps / 1024.0;
    if kbs < 1024.0 {
        format!("{kbs:.0} KB/s")
    } else {
        format!("{:.2} MB/s", kbs / 1024.0)
    }
}

pub fn format_size_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_eta(eta_secs: Option<u64>) -> String {
    let Some(s) = eta_secs else {
        return "--".to_string();
    };
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}

/// Parses human-readable catalog size strings such as `"130.1 GB"`, `"4,5 GiB"`, `"850 MB"`, `"1.2 TB"`.
pub fn parse_size_text_to_bytes(raw: &str) -> Option<u64> {
    let cleaned = raw.trim().replace(',', ".");
    if cleaned.is_empty() {
        return None;
    }
    let mut num_buf = String::new();
    let mut unit_buf = String::new();
    let mut seen_digit = false;
    for ch in cleaned.chars() {
        if ch.is_ascii_digit() || (ch == '.' && seen_digit && !num_buf.contains('.')) {
            if !unit_buf.is_empty() {
                break;
            }
            num_buf.push(ch);
            seen_digit = true;
        } else if seen_digit && ch.is_ascii_alphabetic() {
            unit_buf.push(ch.to_ascii_uppercase());
        }
    }
    let val: f64 = num_buf.parse().ok()?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    let mult: f64 = match unit_buf.as_str() {
        "TB" | "TIB" | "T" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "GB" | "GIB" | "G" => 1024.0 * 1024.0 * 1024.0,
        "MB" | "MIB" | "M" => 1024.0 * 1024.0,
        "KB" | "KIB" | "K" => 1024.0,
        "B" | "" => 1.0,
        _ => return None,
    };
    Some((val * mult).round() as u64)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MagnetInspectResult {
    pub game_id: String,
    pub total_bytes: u64,
    pub total_label: String,
    pub file_count: usize,
    pub torrent_name: Option<String>,
    pub from_magnet: bool,
    pub error: Option<String>,
}

/// Returns `(free_bytes_for_user, total_bytes)` for the volume containing `path`.
#[cfg(windows)]
pub fn query_volume_space(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
    }

    // Walk up until an existing directory or drive root is found
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        let Some(parent) = probe.parent() else {
            break;
        };
        if parent == probe {
            break;
        }
        probe = parent.to_path_buf();
    }
    let wide: Vec<u16> = probe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    if ok != 0 {
        Some((avail, total))
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn query_volume_space(_path: &Path) -> Option<(u64, u64)> {
    None
}

/// Guard against accidentally deleting drive roots or core Windows/library directories.
pub fn is_safe_deletable_game_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let norm = dir
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    if norm.len() <= 3 || !norm.contains('\\') {
        return false;
    }
    let forbidden_exact = [
        "c:\\windows",
        "c:\\program files",
        "c:\\program files (x86)",
        "c:\\users",
        "c:\\programdata",
        "c:\\program files (x86)\\steam",
        "c:\\program files (x86)\\steam\\steamapps",
        "c:\\program files (x86)\\steam\\steamapps\\common",
    ];
    if forbidden_exact.contains(&norm.as_str()) {
        return false;
    }
    let depth = norm.split('\\').filter(|s| !s.is_empty()).count();
    depth >= 3
}

/// Appends reliable public trackers if the magnet URI has no `tr=` parameters.
fn ensure_magnet_trackers(uri: &str) -> String {
    let trimmed = uri.trim();
    let low = trimmed.to_ascii_lowercase();
    if !low.starts_with("magnet:?") || low.contains("&tr=") || low.contains("?tr=") {
        return trimmed.to_string();
    }
    const FALLBACK_TRACKERS: &[&str] = &[
        "udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce",
        "udp%3A%2F%2Fopen.stealth.si%3A80%2Fannounce",
        "udp%3A%2F%2Ftracker.torrent.eu.org%3A451%2Fannounce",
        "udp%3A%2F%2Fexodus.desync.com%3A6969%2Fannounce",
        "https%3A%2F%2Ftracker.tamersunion.org%3A443%2Fannounce",
    ];
    let mut out = trimmed.to_string();
    for tr in FALLBACK_TRACKERS {
        out.push_str("&tr=");
        out.push_str(tr);
    }
    out
}

enum EngineCmd {
    StartDownload {
        game: GreenGameEntry,
        base_download_dir: PathBuf,
        prefer_direct: bool,
    },
    InspectMagnet {
        magnet: String,
        reply_tx: oneshot::Sender<Result<(u64, usize, Option<String>), String>>,
    },
    PauseDownload {
        game_id: String,
    },
    ResumeDownload {
        game_id: String,
    },
    CancelDownload {
        game_id: String,
        delete_files: bool,
    },
    Shutdown,
}

struct ActiveHttpDownload {
    paused: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

struct ActiveTorrent {
    handle: Arc<ManagedTorrent>,
    game: GreenGameEntry,
    output_dir: PathBuf,
    marked_completed: bool,
}

struct GreenGamesShared {
    persist: GreenGamesPersist,
    downloads: HashMap<String, DownloadProgress>,
    last_sync_status: Option<String>,
    syncing: bool,
    catalog_version: u64,
    covers_in_flight: HashSet<String>,
    covers_failed: HashSet<String>,
}

/// Lightweight status snapshot without cloning the full games catalog.
#[derive(Debug, Clone)]
pub struct GreenGamesStatusSnapshot {
    pub catalog_version: u64,
    pub games_count: usize,
    pub installed: HashMap<String, InstalledGreenGame>,
    pub downloads: HashMap<String, DownloadProgress>,
    pub download_dir: String,
    pub last_sync_status: Option<String>,
    pub syncing: bool,
}

pub struct GreenGamesService {
    shared: Arc<Mutex<GreenGamesShared>>,
    cmd_tx: UnboundedSender<EngineCmd>,
    wake_cb: Arc<dyn Fn() + Send + Sync>,
    achievements: Arc<AchievementsManager>,
}

impl GreenGamesService {
    pub fn start(wake_cb: Box<dyn Fn() + Send + Sync>) -> Self {
        let persist = GreenGamesPersist::load();
        let mut downloads = HashMap::new();
        for inst in persist.installed.values() {
            let title = persist
                .cached_games
                .iter()
                .find(|g| g.id == inst.game_id)
                .map(|g| g.title.clone())
                .unwrap_or_else(|| inst.game_id.clone());
            downloads.insert(
                inst.game_id.clone(),
                DownloadProgress {
                    game_id: inst.game_id.clone(),
                    title,
                    state: DownloadState::Completed,
                    progress_bytes: inst.total_bytes,
                    total_bytes: inst.total_bytes,
                    progress_pct: 100.0,
                    download_speed_bps: 0.0,
                    upload_speed_bps: 0.0,
                    peers_live: 0,
                    peers_seen: 0,
                    eta_secs: None,
                    output_dir: inst.install_dir.clone(),
                },
            );
        }

        let shared = Arc::new(Mutex::new(GreenGamesShared {
            persist,
            downloads,
            last_sync_status: None,
            syncing: false,
            catalog_version: 1,
            covers_in_flight: HashSet::new(),
            covers_failed: HashSet::new(),
        }));
        let wake_arc: Arc<dyn Fn() + Send + Sync> = Arc::from(wake_cb);
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        let bg_shared = Arc::clone(&shared);
        let bg_wake = Arc::clone(&wake_arc);
        let _ = std::thread::Builder::new()
            .name("gg-opt-greengames-rt".to_string())
            .spawn(move || {
                run_torrent_runtime(bg_shared, bg_wake, cmd_rx);
            });

        let achievements = Arc::new(AchievementsManager::new());

        // Background achievement watcher: monitors installed games' save/achievement files every 12s
        let watch_shared = Arc::clone(&shared);
        let watch_ach = Arc::clone(&achievements);
        let _ = std::thread::Builder::new()
            .name("gg-opt-green-ach-watch".to_string())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(12));
                let targets: Vec<(String, String, Option<String>)> =
                    if let Ok(g) = watch_shared.lock() {
                        g.persist
                            .installed
                            .values()
                            .map(|inst| {
                                let title = g
                                    .persist
                                    .cached_games
                                    .iter()
                                    .find(|x| x.id == inst.game_id)
                                    .map(|x| x.title.clone())
                                    .unwrap_or_else(|| inst.game_id.clone());
                                (inst.game_id.clone(), title, Some(inst.install_dir.clone()))
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                for (gid, title, dir) in targets {
                    watch_ach.ensure_schema_async(&gid, &title, dir.clone());
                    watch_ach.sync_game_saves(&gid, &title, dir.as_deref(), true);
                }
            });

        let svc = Self {
            shared,
            cmd_tx,
            wake_cb: wake_arc,
            achievements,
        };

        // Always sync official Green Cloud catalog on startup
        svc.sync_from_cloud();

        svc
    }

    /// Count active downloads without cloning the games catalog.
    pub fn active_downloads_count(&self) -> usize {
        self.shared
            .lock()
            .map(|g| {
                g.downloads
                    .values()
                    .filter(|d| {
                        matches!(
                            d.state,
                            DownloadState::FetchingMetadata
                                | DownloadState::Downloading
                                | DownloadState::Paused
                        )
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    /// Count installed games without cloning the games catalog.
    pub fn installed_count(&self) -> usize {
        self.shared
            .lock()
            .map(|g| g.persist.installed.len())
            .unwrap_or(0)
    }

    /// Current catalog version counter (increments whenever the games list changes).
    pub fn catalog_version(&self) -> u64 {
        self.shared
            .lock()
            .map(|g| g.catalog_version)
            .unwrap_or(0)
    }

    /// Lightweight status snapshot (excludes the full `games` Vec to keep IPC polling cheap).
    pub fn status_snapshot(&self) -> GreenGamesStatusSnapshot {
        if let Ok(g) = self.shared.lock() {
            GreenGamesStatusSnapshot {
                catalog_version: g.catalog_version,
                games_count: g.persist.cached_games.len(),
                installed: g.persist.installed.clone(),
                downloads: g.downloads.clone(),
                download_dir: g.persist.download_dir.clone(),
                last_sync_status: g.last_sync_status.clone(),
                syncing: g.syncing,
            }
        } else {
            GreenGamesStatusSnapshot {
                catalog_version: 0,
                games_count: 0,
                installed: HashMap::new(),
                downloads: HashMap::new(),
                download_dir: default_download_dir().to_string_lossy().into_owned(),
                last_sync_status: None,
                syncing: false,
            }
        }
    }

    pub fn snapshot(&self) -> GreenGamesSnapshot {
        if let Ok(g) = self.shared.lock() {
            GreenGamesSnapshot {
                games: g.persist.cached_games.clone(),
                installed: g.persist.installed.clone(),
                downloads: g.downloads.clone(),
                catalog_url: g.persist.catalog_url.clone(),
                local_json_path: g.persist.local_json_path.clone(),
                download_dir: g.persist.download_dir.clone(),
                last_sync_status: g.last_sync_status.clone(),
                syncing: g.syncing,
            }
        } else {
            GreenGamesSnapshot {
                games: Vec::new(),
                installed: HashMap::new(),
                downloads: HashMap::new(),
                catalog_url: String::new(),
                local_json_path: String::new(),
                download_dir: default_download_dir().to_string_lossy().into_owned(),
                last_sync_status: None,
                syncing: false,
            }
        }
    }

    pub fn set_download_dir(&self, dir: &str) {
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            return;
        }
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            g.persist.download_dir = trimmed.to_string();
            g.last_sync_status = Some(format!("Pasta de downloads salva: {trimmed}"));
            Some(g.persist.clone())
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
        (self.wake_cb)();
    }

    pub fn sync_from_cloud(&self) {
        if let Ok(mut g) = self.shared.lock() {
            g.syncing = true;
            g.last_sync_status = Some("Sincronizando catálogo oficial...".to_string());
        }
        (self.wake_cb)();

        let headers = format!(
            "apikey: {DEFAULT_GREEN_CLOUD_APIKEY}\r\nAccept: application/json, text/plain, */*\r\nAccept-Language: {DEFAULT_ACCEPT_LANGUAGE}\r\n"
        );
        self.fetch_and_apply_catalog(DEFAULT_GREEN_CLOUD_ENDPOINT.to_string(), headers);
    }

    pub fn use_cloud_default(&self) {
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            g.persist.catalog_url.clear();
            Some(g.persist.clone())
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
        self.sync_from_cloud();
    }

    pub fn sync_from_url(&self, raw_url: &str) {
        let url = raw_url.trim().to_string();
        if !url.starts_with("https://") {
            if let Ok(mut g) = self.shared.lock() {
                g.last_sync_status =
                    Some("Erro: informe uma URL HTTPS válida para o catálogo JSON.".to_string());
            }
            (self.wake_cb)();
            return;
        }

        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            g.persist.catalog_url = url.clone();
            g.syncing = true;
            g.last_sync_status = Some("Sincronizando catálogo JSON...".to_string());
            Some(g.persist.clone())
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
        (self.wake_cb)();

        let headers = format!(
            "Accept: application/json, text/plain, */*\r\nAccept-Language: {DEFAULT_ACCEPT_LANGUAGE}\r\n"
        );
        self.fetch_and_apply_catalog(url, headers);
    }

    fn fetch_and_apply_catalog(&self, url: String, headers: String) {
        let shared = Arc::clone(&self.shared);
        let wake = Arc::clone(&self.wake_cb);
        std::thread::spawn(move || {
            let res = winhttp_download_bytes(&url, &headers).and_then(|(status, bytes)| {
                if !(200..=299).contains(&status) {
                    let snippet = String::from_utf8_lossy(&bytes);
                    let trimmed = snippet.trim();
                    if !trimmed.is_empty() {
                        let short: String = trimmed.chars().take(180).collect();
                        return Err(format!("HTTP {status} ao baixar catálogo JSON: {short}"));
                    }
                    return Err(format!("HTTP {status} ao baixar catálogo JSON."));
                }
                let text = String::from_utf8(bytes)
                    .map_err(|_| "Catálogo baixado não está em UTF-8 válido.".to_string())?;
                parse_catalog_json(&text)
            });

            let persist_after = if let Ok(mut g) = shared.lock() {
                g.syncing = false;
                match res {
                    Ok(games) => {
                        let count = games.len();
                        g.persist.cached_games = games;
                        g.catalog_version = g.catalog_version.wrapping_add(1);
                        g.covers_failed.clear();
                        g.last_sync_status =
                            Some(format!("Catálogo sincronizado: {count} jogo(s) carregado(s)."));
                        Some(g.persist.clone())
                    }
                    Err(e) => {
                        g.last_sync_status = Some(format!("Falha ao sincronizar: {e}"));
                        None
                    }
                }
            } else {
                None
            };
            if let Some(p) = persist_after {
                let _ = p.save();
            }
            wake();
        });
    }

    pub fn load_from_file(&self, raw_path: &str) {
        let path_str = raw_path.trim().trim_matches('"').to_string();
        if path_str.is_empty() {
            if let Ok(mut g) = self.shared.lock() {
                g.last_sync_status = Some("Informe o caminho do arquivo .json local.".to_string());
            }
            (self.wake_cb)();
            return;
        }
        let parsed = fs::read_to_string(&path_str)
            .map_err(|e| format!("Falha ao ler arquivo '{path_str}': {e}"))
            .and_then(|raw| parse_catalog_json(&raw));

        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            match parsed {
                Ok(games) => {
                    let count = games.len();
                    g.persist.local_json_path = path_str;
                    g.persist.cached_games = games;
                    g.covers_failed.clear();
                    g.last_sync_status =
                        Some(format!("JSON local carregado: {count} jogo(s) encontrado(s)."));
                    Some(g.persist.clone())
                }
                Err(e) => {
                    g.last_sync_status = Some(format!("Erro no JSON local: {e}"));
                    None
                }
            }
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
        (self.wake_cb)();
    }

    pub fn start_download(&self, game_id: &str) {
        self.start_download_with_mode(game_id, None, None);
    }

    pub fn start_download_to(&self, game_id: &str, custom_base_dir: Option<&str>) {
        self.start_download_with_mode(game_id, custom_base_dir, None);
    }

    /// Starts a download using `"direct"` (HTTP `uriGroups`), `"torrent"` (magnet), or `"auto"`.
    pub fn start_download_with_mode(
        &self,
        game_id: &str,
        custom_base_dir: Option<&str>,
        mode: Option<&str>,
    ) {
        let (game_opt, base_dir) = if let Ok(mut g) = self.shared.lock() {
            let game = g.persist.cached_games.iter().find(|x| x.id == game_id).cloned();
            let base = custom_base_dir
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(g.persist.download_dir.trim()));
            if let Some(ref gm) = game {
                let out_dir = base.join(slugify_id(&gm.id));
                let est_bytes = parse_size_text_to_bytes(&gm.size).unwrap_or(0);
                g.downloads.insert(
                    gm.id.clone(),
                    DownloadProgress {
                        game_id: gm.id.clone(),
                        title: gm.title.clone(),
                        state: DownloadState::FetchingMetadata,
                        progress_bytes: 0,
                        total_bytes: est_bytes,
                        progress_pct: 0.0,
                        download_speed_bps: 0.0,
                        upload_speed_bps: 0.0,
                        peers_live: 0,
                        peers_seen: 0,
                        eta_secs: None,
                        output_dir: out_dir.to_string_lossy().into_owned(),
                    },
                );
            }
            (game, base)
        } else {
            (None, default_download_dir())
        };
        if let Some(game) = game_opt {
            let prefer_direct = match mode.unwrap_or("auto") {
                "direct" => game.has_direct_http(),
                "torrent" => !game.has_magnet() && game.has_direct_http(),
                _ => !game.has_magnet() && game.has_direct_http(),
            };
            let _ = self.cmd_tx.send(EngineCmd::StartDownload {
                game,
                base_download_dir: base_dir,
                prefer_direct,
            });
            (self.wake_cb)();
        }
    }

    /// Probes the magnet URI via `librqbit` (`list_only`) asynchronously with a short timeout to
    /// discover the real torrent size & file count; gracefully falls back to the catalog `size`.
    pub async fn inspect_magnet_size_async(&self, game_id: &str) -> MagnetInspectResult {
        let game_opt = self
            .shared
            .lock()
            .ok()
            .and_then(|g| g.persist.cached_games.iter().find(|x| x.id == game_id).cloned());
        let Some(game) = game_opt else {
            return MagnetInspectResult {
                game_id: game_id.to_string(),
                total_bytes: 0,
                total_label: "Desconhecido".to_string(),
                file_count: 0,
                torrent_name: None,
                from_magnet: false,
                error: Some("Jogo não encontrado no catálogo.".to_string()),
            };
        };

        let fallback_bytes = parse_size_text_to_bytes(&game.size).unwrap_or(0);
        let (tx, rx) = oneshot::channel();
        if self
            .cmd_tx
            .send(EngineCmd::InspectMagnet {
                magnet: game.magnet.clone(),
                reply_tx: tx,
            })
            .is_ok()
        {
            if let Ok(Ok((bytes, file_count, name))) = rx.await {
                if bytes > 0 {
                    return MagnetInspectResult {
                        game_id: game.id,
                        total_bytes: bytes,
                        total_label: format_size_bytes(bytes),
                        file_count,
                        torrent_name: name,
                        from_magnet: true,
                        error: None,
                    };
                }
            }
        }

        MagnetInspectResult {
            game_id: game.id,
            total_bytes: fallback_bytes,
            total_label: if fallback_bytes > 0 {
                format_size_bytes(fallback_bytes)
            } else if !game.size.is_empty() {
                game.size
            } else {
                "Tamanho definido ao conectar peers".to_string()
            },
            file_count: 0,
            torrent_name: None,
            from_magnet: false,
            error: None,
        }
    }

    pub fn set_installed_exe(&self, game_id: &str, exe_path: &str) -> Result<(), String> {
        let p = Path::new(exe_path.trim());
        if !p.is_file() {
            return Err("Arquivo .exe selecionado não existe.".to_string());
        }
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            let Some(inst) = g.persist.installed.get_mut(game_id) else {
                return Err("Jogo não está instalado no Green Games.".to_string());
            };
            inst.exe_path = Some(p.to_string_lossy().into_owned());
            Some(g.persist.clone())
        } else {
            None
        };
        if let Some(persist) = persist_clone {
            let _ = persist.save();
        }
        (self.wake_cb)();
        Ok(())
    }

    pub fn installed_as_detected_games(&self) -> Vec<DetectedGame> {
        let Ok(g) = self.shared.lock() else {
            return Vec::new();
        };
        g.persist
            .installed
            .values()
            .filter(|inst| Path::new(&inst.install_dir).is_dir())
            .map(|inst| {
                let entry = g.persist.cached_games.iter().find(|x| x.id == inst.game_id);
                let title = entry
                    .map(|x| x.title.clone())
                    .unwrap_or_else(|| inst.game_id.clone());
                let exe_rel = entry.map(|x| x.exe_rel_path.as_str()).unwrap_or("");
                let exe_full = inst
                    .exe_path
                    .clone()
                    .filter(|p| Path::new(p).is_file())
                    .or_else(|| find_game_exe(Path::new(&inst.install_dir), exe_rel));
                let exe_name = exe_full
                    .as_deref()
                    .and_then(|p| Path::new(p).file_name())
                    .map(|n| n.to_string_lossy().into_owned());
                let cover_path = covers_cache_dir().join(format!("{}.img", slugify_id(&inst.game_id)));
                DetectedGame {
                    id: format!("green:{}", inst.game_id),
                    title,
                    platform: GamePlatform::Custom,
                    install_dir: inst.install_dir.clone(),
                    exe_name,
                    launch_uri: exe_full.unwrap_or_default(),
                    cover_path: cover_path
                        .is_file()
                        .then(|| cover_path.to_string_lossy().into_owned()),
                    size_bytes: inst.total_bytes,
                }
            })
            .collect()
    }

    pub fn pause_download(&self, game_id: &str) {
        let _ = self.cmd_tx.send(EngineCmd::PauseDownload {
            game_id: game_id.to_string(),
        });
    }

    pub fn resume_download(&self, game_id: &str) {
        let _ = self.cmd_tx.send(EngineCmd::ResumeDownload {
            game_id: game_id.to_string(),
        });
    }

    pub fn cancel_download(&self, game_id: &str, delete_files: bool) {
        let _ = self.cmd_tx.send(EngineCmd::CancelDownload {
            game_id: game_id.to_string(),
            delete_files,
        });
        if delete_files {
            self.uninstall_game(game_id);
        } else if let Ok(mut g) = self.shared.lock() {
            g.downloads.remove(game_id);
        }
        (self.wake_cb)();
    }

    pub fn launch_installed(&self, game_id: &str) -> Result<(), String> {
        let (exe_opt, dir_opt, title) = if let Ok(g) = self.shared.lock() {
            let inst = g.persist.installed.get(game_id).cloned();
            let catalog_entry = g.persist.cached_games.iter().find(|x| x.id == game_id);
            let exe_rel = catalog_entry
                .map(|x| x.exe_rel_path.clone())
                .unwrap_or_default();
            let title = catalog_entry
                .map(|x| x.title.clone())
                .unwrap_or_else(|| game_id.to_string());
            (
                inst.as_ref().and_then(|i| {
                    i.exe_path.clone().or_else(|| {
                        find_game_exe(Path::new(&i.install_dir), &exe_rel)
                    })
                }),
                inst.map(|i| i.install_dir),
                title,
            )
        } else {
            (None, None, game_id.to_string())
        };

        if let Some(exe) = exe_opt {
            if Path::new(&exe).is_file() {
                let exe_path = Path::new(&exe);
                let work_dir = exe_path
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .or_else(|| dir_opt.clone())
                    .unwrap_or_default();
                let exe_name = exe_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string());
                let detected = DetectedGame {
                    id: game_id.to_string(),
                    title,
                    platform: GamePlatform::Custom,
                    install_dir: work_dir,
                    exe_name,
                    launch_uri: exe.clone(),
                    cover_path: None,
                    size_bytes: 0,
                };
                return launch_game(&detected).map_err(|e| e.to_string());
            }
        }
        if let Some(dir) = dir_opt {
            if Path::new(&dir).is_dir() {
                open_install_folder(&dir);
                return Err(
                    "Executável .exe não detectado automaticamente — pasta do jogo aberta."
                        .to_string(),
                );
            }
        }
        Err("Jogo não encontrado no disco.".to_string())
    }

    pub fn open_game_folder(&self, game_id: &str) {
        if let Ok(g) = self.shared.lock() {
            if let Some(inst) = g.persist.installed.get(game_id) {
                open_install_folder(&inst.install_dir);
                return;
            }
            if let Some(dl) = g.downloads.get(game_id) {
                open_install_folder(&dl.output_dir);
            }
        }
    }

    pub fn uninstall_game(&self, game_id: &str) {
        let _ = self.cmd_tx.send(EngineCmd::CancelDownload {
            game_id: game_id.to_string(),
            delete_files: true,
        });
        let (install_dir_opt, base_dir, persist_clone) = if let Ok(mut g) = self.shared.lock() {
            let removed = g.persist.installed.remove(game_id);
            g.downloads.remove(game_id);
            let base = PathBuf::from(g.persist.download_dir.trim());
            (
                removed.map(|r| PathBuf::from(r.install_dir)),
                base,
                Some(g.persist.clone()),
            )
        } else {
            (None, default_download_dir(), None)
        };

        if let Some(dir) = install_dir_opt {
            if is_safe_deletable_game_dir(&dir) && dir != base_dir {
                let _ = fs::remove_dir_all(&dir);
            }
        }
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
        (self.wake_cb)();
    }

    pub fn achievements_for_game(&self, game_id: &str, title: &str) -> GameAchievementsSnapshot {
        let install_dir = self
            .shared
            .lock()
            .ok()
            .and_then(|g| g.persist.installed.get(game_id).map(|i| i.install_dir.clone()));
        self.achievements
            .ensure_schema_async(game_id, title, install_dir.clone());
        self.achievements
            .sync_game_saves(game_id, title, install_dir.as_deref(), false);
        self.achievements.snapshot_for_game(game_id)
    }

    pub fn sync_achievements_now(&self, game_id: &str, title: &str) -> usize {
        let install_dir = self
            .shared
            .lock()
            .ok()
            .and_then(|g| g.persist.installed.get(game_id).map(|i| i.install_dir.clone()));
        self.achievements
            .ensure_schema_async(game_id, title, install_dir.clone());
        self.achievements
            .sync_game_saves(game_id, title, install_dir.as_deref(), true)
    }

    pub fn achievements_summary(&self) -> HashMap<String, (usize, usize)> {
        self.achievements.summary_counts()
    }

    pub fn drain_achievement_toasts(&self) -> Vec<AchievementUnlockToast> {
        self.achievements.drain_unlock_toasts()
    }

    pub fn export_unlocked_achievements(&self) -> Vec<(String, String, u64, String)> {
        self.achievements.export_unlocked_records()
    }

    pub fn merge_cloud_achievements(&self, records: Vec<(String, String, u64, String)>) -> usize {
        self.achievements.merge_cloud_unlocked(records)
    }

    /// Returns cached cover image file path if available on disk; otherwise starts an async download
    /// (using explicit `cover_url` first, or automatic Steam Store 600x900 cover lookup by `title`).
    pub fn ensure_cover_path(
        &self,
        game_id: &str,
        title: &str,
        cover_url: &str,
    ) -> Option<PathBuf> {
        let safe = slugify_id(game_id);
        let cache_file = covers_cache_dir().join(format!("{safe}.img"));
        if fs::metadata(&cache_file)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
        {
            return Some(cache_file);
        }

        let trimmed_url = cover_url.trim();
        let trimmed_title = title.trim();
        if trimmed_url.is_empty() && trimmed_title.len() < 2 {
            return None;
        }

        let should_spawn = if let Ok(mut g) = self.shared.lock() {
            if g.covers_failed.contains(game_id)
                || g.covers_in_flight.contains(game_id)
                || g.covers_in_flight.len() >= 3
            {
                false
            } else {
                g.covers_in_flight.insert(game_id.to_string());
                true
            }
        } else {
            false
        };

        if should_spawn {
            let shared = Arc::clone(&self.shared);
            let wake = Arc::clone(&self.wake_cb);
            let gid = game_id.to_string();
            let url = trimmed_url.to_string();
            let title_owned = trimmed_title.to_string();
            std::thread::spawn(move || {
                let mut downloaded: Option<Vec<u8>> = None;

                if url.starts_with("https://") || url.starts_with("http://") {
                    if let Ok((code, bytes)) =
                        winhttp_download_bytes(&url, "Accept: image/*,*/*\r\n")
                    {
                        if (200..=299).contains(&code)
                            && bytes.len() <= 8 * 1024 * 1024
                            && is_image_bytes(&bytes)
                        {
                            downloaded = Some(bytes);
                        }
                    }
                }

                if downloaded.is_none() && title_owned.len() >= 2 {
                    downloaded = fetch_steam_cover_by_title(&title_owned);
                }

                let ok = if let Some(bytes) = downloaded {
                    let dir = covers_cache_dir();
                    let _ = fs::create_dir_all(&dir);
                    let target = dir.join(format!("{}.img", slugify_id(&gid)));
                    let tmp = dir.join(format!("{}.img.tmp", slugify_id(&gid)));
                    if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &target).is_ok() {
                        true
                    } else {
                        let _ = fs::remove_file(&tmp);
                        fs::write(&target, &bytes).is_ok()
                    }
                } else {
                    false
                };

                if let Ok(mut g) = shared.lock() {
                    g.covers_in_flight.remove(&gid);
                    if !ok {
                        g.covers_failed.insert(gid);
                    }
                }
                if ok {
                    wake();
                }
            });
        }

        None
    }
}

pub fn is_image_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    // JPEG
    if bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return true;
    }
    // PNG
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return true;
    }
    // WEBP
    if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return true;
    }
    // GIF / BMP
    bytes.starts_with(b"GIF8") || bytes.starts_with(b"BM")
}

pub fn clean_title_for_cover_search(raw: &str) -> String {
    // Remove [...] and (...) groups first
    let mut no_brackets = String::with_capacity(raw.len());
    let mut depth_sq = 0usize;
    let mut depth_pa = 0usize;
    for ch in raw.chars() {
        match ch {
            '[' => depth_sq += 1,
            ']' => depth_sq = depth_sq.saturating_sub(1),
            '(' => depth_pa += 1,
            ')' => depth_pa = depth_pa.saturating_sub(1),
            _ if depth_sq == 0 && depth_pa == 0 => no_brackets.push(ch),
            _ => {}
        }
    }

    // Cut at '+' (e.g. "+ All DLCs")
    let base = no_brackets.split('+').next().unwrap_or(&no_brackets);
    let normalized = base.replace('_', " ").replace('.', " ");

    const STOP_TOKENS: &[&str] = &[
        "repack",
        "fitgirl",
        "dodi",
        "elamigos",
        "empress",
        "codex",
        "skidrow",
        "plaza",
        "rune",
        "tenoke",
        "gog",
        "portable",
        "build",
        "multi",
        "multi2",
        "multi5",
        "multi10",
        "multi12",
        "multi14",
        "dlc",
        "dlcs",
        "crack",
        "online-fix",
    ];

    let mut kept = Vec::new();
    for tok in normalized.split_whitespace() {
        let low = tok.to_ascii_lowercase();
        let is_version = (low.starts_with('v') && low.len() >= 2 && low.as_bytes()[1].is_ascii_digit())
            || (low.starts_with("b1") && low.len() >= 6 && low[1..].chars().all(|c| c.is_ascii_digit()));
        if is_version || STOP_TOKENS.contains(&low.as_str()) {
            break;
        }
        kept.push(tok);
    }

    let cleaned = kept
        .join(" ")
        .trim_matches(|c: char| c == '-' || c == ':' || c == '|' || c.is_whitespace())
        .to_string();

    if cleaned.len() >= 2 {
        cleaned
    } else {
        raw.trim().to_string()
    }
}

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 12);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                out.push('%');
                out.push(
                    char::from_digit((b >> 4) as u32, 16)
                        .unwrap_or('0')
                        .to_ascii_uppercase(),
                );
                out.push(
                    char::from_digit((b & 0x0F) as u32, 16)
                        .unwrap_or('0')
                        .to_ascii_uppercase(),
                );
            }
        }
    }
    out
}

#[derive(Deserialize)]
struct SteamSearchResp {
    #[serde(default)]
    items: Vec<SteamSearchItem>,
}

#[derive(Deserialize)]
struct SteamSearchItem {
    id: u64,
    #[serde(default)]
    tiny_image: String,
}

fn query_steam_store(term: &str) -> Option<SteamSearchItem> {
    let encoded = url_encode_query(term);
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={encoded}&l=english&cc=US"
    );
    let (status, bytes) =
        winhttp_download_bytes(&url, "Accept: application/json,*/*\r\n").ok()?;
    if !(200..=299).contains(&status) {
        return None;
    }
    let parsed: SteamSearchResp = serde_json::from_slice(&bytes).ok()?;
    parsed.items.into_iter().next()
}

pub(crate) fn lookup_steam_app_id(title: &str) -> Option<u64> {
    let cleaned = clean_title_for_cover_search(title);
    let mut item = query_steam_store(&cleaned);
    if item.is_none() {
        if let Some(short) = cleaned
            .split(':')
            .next()
            .or_else(|| cleaned.split(" - ").next())
            .map(|s| s.trim())
            .filter(|s| s.len() >= 3 && *s != cleaned.as_str())
        {
            item = query_steam_store(short);
        }
    }
    item.map(|i| i.id)
}

fn fetch_steam_cover_by_title(title: &str) -> Option<Vec<u8>> {
    let cleaned = clean_title_for_cover_search(title);
    let mut item = query_steam_store(&cleaned);
    if item.is_none() {
        if let Some(short) = cleaned
            .split(':')
            .next()
            .or_else(|| cleaned.split(" - ").next())
            .map(|s| s.trim())
            .filter(|s| s.len() >= 3 && *s != cleaned.as_str())
        {
            item = query_steam_store(short);
        }
    }
    let item = item?;

    let mut candidates = vec![
        format!(
            "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900.jpg",
            item.id
        ),
        format!(
            "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{}/header.jpg",
            item.id
        ),
    ];
    if item.tiny_image.starts_with("https://") {
        candidates.push(item.tiny_image);
    }

    for url in candidates {
        if let Ok((code, bytes)) = winhttp_download_bytes(&url, "Accept: image/*,*/*\r\n") {
            if (200..=299).contains(&code)
                && bytes.len() <= 8 * 1024 * 1024
                && is_image_bytes(&bytes)
            {
                return Some(bytes);
            }
        }
    }
    None
}

impl Drop for GreenGamesService {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(EngineCmd::Shutdown);
    }
}

fn run_torrent_runtime(
    shared: Arc<Mutex<GreenGamesShared>>,
    wake: Arc<dyn Fn() + Send + Sync>,
    mut cmd_rx: mpsc::UnboundedReceiver<EngineCmd>,
) {
    let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    else {
        return;
    };

    rt.block_on(async move {
        let mut session_opt: Option<Arc<Session>> = None;
        let mut active: HashMap<String, ActiveTorrent> = HashMap::new();
        let mut active_http: HashMap<String, ActiveHttpDownload> = HashMap::new();
        let mut pending_adds: HashMap<String, tokio::task::JoinHandle<()>> = HashMap::new();
        let (added_tx, mut added_rx) = mpsc::unbounded_channel::<(
            String,
            GreenGameEntry,
            PathBuf,
            Result<Arc<ManagedTorrent>, String>,
        )>();
        let mut idle_since: Option<Instant> = None;
        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        async fn get_or_init_session(
            slot: &mut Option<Arc<Session>>,
            fallback_dir: &Path,
        ) -> Result<Arc<Session>, String> {
            if let Some(ref s) = slot {
                return Ok(Arc::clone(s));
            }
            let _ = fs::create_dir_all(fallback_dir);
            let opts = SessionOptions {
                fastresume: false,
                ..Default::default()
            };
            let sess = Session::new_with_opts(fallback_dir.to_path_buf(), opts)
                .await
                .map_err(|e| format!("Erro ao iniciar sessão BitTorrent: {e}"))?;
            *slot = Some(Arc::clone(&sess));
            Ok(sess)
        }

        loop {
            tokio::select! {
                Some((game_id, game, out_dir, res)) = added_rx.recv() => {
                    pending_adds.remove(&game_id);
                    match res {
                        Ok(handle) => {
                            active.insert(
                                game_id,
                                ActiveTorrent {
                                    handle,
                                    game,
                                    output_dir: out_dir,
                                    marked_completed: false,
                                },
                            );
                        }
                        Err(e) => {
                            set_dl_error(&shared, &game_id, &e);
                        }
                    }
                    wake();
                }
                cmd_opt = cmd_rx.recv() => {
                    let Some(cmd) = cmd_opt else {
                        break;
                    };
                    match cmd {
                        EngineCmd::Shutdown => break,
                        EngineCmd::InspectMagnet { magnet, reply_tx } => {
                            let default_dir = default_download_dir();
                            let sess = match get_or_init_session(&mut session_opt, &default_dir).await {
                                Ok(s) => s,
                                Err(e) => {
                                    let _ = reply_tx.send(Err(e));
                                    continue;
                                }
                            };
                            let uri = ensure_magnet_trackers(&magnet);
                            tokio::spawn(async move {
                                let opts = AddTorrentOptions {
                                    list_only: true,
                                    ..Default::default()
                                };
                                let fut = sess.add_torrent(AddTorrent::from_url(&uri), Some(opts));
                                match tokio::time::timeout(Duration::from_secs(9), fut).await {
                                    Ok(Ok(AddTorrentResponse::ListOnly(lo))) => {
                                        let mut total = 0u64;
                                        let mut count = 0usize;
                                        if let Ok(iter) = lo.info.iter_file_details() {
                                            for fd in iter {
                                                total = total.saturating_add(fd.len);
                                                count += 1;
                                            }
                                        }
                                        let name = lo.info.name.as_ref().map(|n| n.to_string());
                                        let _ = reply_tx.send(Ok((total, count, name)));
                                    }
                                    Ok(Ok(_)) => {
                                        let _ = reply_tx.send(Err("Resposta inesperada ao inspecionar magnet.".to_string()));
                                    }
                                    Ok(Err(e)) => {
                                        let _ = reply_tx.send(Err(format!("Falha ao ler magnet: {e}")));
                                    }
                                    Err(_) => {
                                        let _ = reply_tx.send(Err("Tempo esgotado ao buscar metadata do magnet.".to_string()));
                                    }
                                }
                            });
                        }
                        EngineCmd::StartDownload { game, base_download_dir, prefer_direct } => {
                            if fs::create_dir_all(&base_download_dir).is_err() {
                                set_dl_error(&shared, &game.id, "Não foi possível criar a pasta de downloads.");
                                wake();
                                continue;
                            }
                            if let (Some(est), Some((free, _))) = (
                                parse_size_text_to_bytes(&game.size),
                                query_volume_space(&base_download_dir),
                            ) {
                                if est > free {
                                    set_dl_error(
                                        &shared,
                                        &game.id,
                                        &format!(
                                            "Espaço insuficiente no disco (precisa de {}, disponível {}).",
                                            format_size_bytes(est),
                                            format_size_bytes(free)
                                        ),
                                    );
                                    wake();
                                    continue;
                                }
                            }

                            if let Some(prev_http) = active_http.remove(&game.id) {
                                prev_http.task.abort();
                            }
                            if let Some(prev_task) = pending_adds.remove(&game.id) {
                                prev_task.abort();
                            }

                            // Direct HTTP Multi-Part Download Mode (uriGroups / https://)
                            if prefer_direct {
                                let urls = game.direct_http_urls();
                                if urls.is_empty() {
                                    set_dl_error(&shared, &game.id, "Nenhum link direto disponível para este jogo.");
                                    wake();
                                    continue;
                                }
                                let out_dir = base_download_dir.join(slugify_id(&game.id));
                                let _ = fs::create_dir_all(&out_dir);
                                let paused = Arc::new(AtomicBool::new(false));
                                let paused_cl = Arc::clone(&paused);
                                let sh_cl = Arc::clone(&shared);
                                let wake_cl = Arc::clone(&wake);
                                let gid = game.id.clone();
                                let task = tokio::spawn(async move {
                                    run_http_direct_download(game, urls, out_dir, paused_cl, sh_cl, wake_cl).await;
                                });
                                active_http.insert(gid, ActiveHttpDownload { paused, task });
                                wake();
                                continue;
                            }

                            let sess = match get_or_init_session(&mut session_opt, &base_download_dir).await {
                                Ok(s) => s,
                                Err(e) => {
                                    set_dl_error(&shared, &game.id, &e);
                                    wake();
                                    continue;
                                }
                            };

                            if let Some(prev) = active.remove(&game.id) {
                                let _ = sess.delete(TorrentIdOrHash::Id(prev.handle.id()), false).await;
                            }

                            let out_dir = base_download_dir.join(slugify_id(&game.id));
                            let _ = fs::create_dir_all(&out_dir);
                            let magnet_uri = ensure_magnet_trackers(&game.magnet);
                            let tx_clone = added_tx.clone();
                            let gid = game.id.clone();
                            let key_id = gid.clone();
                            let task = tokio::spawn(async move {
                                let opts = AddTorrentOptions {
                                    overwrite: true,
                                    output_folder: Some(out_dir.to_string_lossy().into_owned()),
                                    ..Default::default()
                                };
                                let res = match sess.add_torrent(AddTorrent::from_url(&magnet_uri), Some(opts)).await {
                                    Ok(resp) => match resp.into_handle() {
                                        Some(h) => Ok(h),
                                        None => Err("Torrent não retornou handle válido.".to_string()),
                                    },
                                    Err(e) => Err(format!("Falha ao adicionar download: {e}")),
                                };
                                let _ = tx_clone.send((gid, game, out_dir, res));
                            });
                            pending_adds.insert(key_id, task);
                            wake();
                        }
                        EngineCmd::PauseDownload { game_id } => {
                            if let Some(http_dl) = active_http.get(&game_id) {
                                http_dl.paused.store(true, Ordering::Relaxed);
                                if let Ok(mut g) = shared.lock() {
                                    if let Some(d) = g.downloads.get_mut(&game_id) {
                                        d.state = DownloadState::Paused;
                                        d.download_speed_bps = 0.0;
                                    }
                                }
                            } else if let (Some(ref sess), Some(entry)) = (&session_opt, active.get(&game_id)) {
                                let _ = sess.pause(&entry.handle).await;
                            }
                            wake();
                        }
                        EngineCmd::ResumeDownload { game_id } => {
                            if let Some(http_dl) = active_http.get(&game_id) {
                                http_dl.paused.store(false, Ordering::Relaxed);
                                if let Ok(mut g) = shared.lock() {
                                    if let Some(d) = g.downloads.get_mut(&game_id) {
                                        d.state = DownloadState::Downloading;
                                    }
                                }
                            } else if let (Some(ref sess), Some(entry)) = (&session_opt, active.get(&game_id)) {
                                let _ = sess.unpause(&entry.handle).await;
                            }
                            wake();
                        }
                        EngineCmd::CancelDownload { game_id, delete_files } => {
                            if let Some(http_dl) = active_http.remove(&game_id) {
                                http_dl.task.abort();
                            }
                            if let Some(prev_task) = pending_adds.remove(&game_id) {
                                prev_task.abort();
                            }
                            if let (Some(ref sess), Some(entry)) = (&session_opt, active.remove(&game_id)) {
                                let _ = sess.delete(TorrentIdOrHash::Id(entry.handle.id()), delete_files).await;
                            }
                            wake();
                        }
                    }
                }
                _ = ticker.tick(), if !active.is_empty() || session_opt.is_some() => {
                    if active.is_empty() {
                        if pending_adds.is_empty() && active_http.is_empty() {
                            let started = *idle_since.get_or_insert_with(Instant::now);
                            if started.elapsed() >= Duration::from_secs(60) {
                                // Tear down idle session to release DHT/TCP sockets and RAM
                                session_opt = None;
                                idle_since = None;
                            }
                        } else {
                            idle_since = None;
                        }
                        continue;
                    }
                    idle_since = None;
                    let mut dirty = false;
                    let mut completed_records: Vec<InstalledGreenGame> = Vec::new();
                    let mut snapshots: Vec<DownloadProgress> = Vec::new();

                    for entry in active.values_mut() {
                        let st = entry.handle.stats();
                        let dl_bps = st.live.as_ref().map(|l| l.download_speed.mbps * 1024.0 * 1024.0).unwrap_or(0.0);
                        let ul_bps = st.live.as_ref().map(|l| l.upload_speed.mbps * 1024.0 * 1024.0).unwrap_or(0.0);
                        let (peers_live, peers_seen) = st
                            .live
                            .as_ref()
                            .map(|l| (l.snapshot.peer_stats.live, l.snapshot.peer_stats.seen))
                            .unwrap_or((0, 0));

                        let state = if st.finished {
                            DownloadState::Completed
                        } else if let Some(ref err) = st.error {
                            DownloadState::Error(err.clone())
                        } else {
                            match st.state {
                                TorrentStatsState::Initializing => DownloadState::FetchingMetadata,
                                TorrentStatsState::Live => DownloadState::Downloading,
                                TorrentStatsState::Paused => DownloadState::Paused,
                                TorrentStatsState::Error => DownloadState::Error(
                                    st.error.clone().unwrap_or_else(|| "Erro no torrent".to_string()),
                                ),
                            }
                        };

                        let pct = if st.finished {
                            100.0
                        } else if st.total_bytes > 0 {
                            ((st.progress_bytes as f64 / st.total_bytes as f64) * 100.0)
                                .clamp(0.0, 99.9) as f32
                        } else {
                            0.0
                        };

                        let eta_secs = if !st.finished && st.total_bytes > st.progress_bytes && dl_bps > 1024.0 {
                            Some(((st.total_bytes - st.progress_bytes) as f64 / dl_bps).ceil() as u64)
                        } else {
                            None
                        };

                        snapshots.push(DownloadProgress {
                            game_id: entry.game.id.clone(),
                            title: entry.game.title.clone(),
                            state,
                            progress_bytes: st.progress_bytes,
                            total_bytes: st.total_bytes,
                            progress_pct: pct,
                            download_speed_bps: dl_bps,
                            upload_speed_bps: ul_bps,
                            peers_live,
                            peers_seen,
                            eta_secs,
                            output_dir: entry.output_dir.to_string_lossy().into_owned(),
                        });
                        dirty = true;

                        if st.finished && !entry.marked_completed {
                            entry.marked_completed = true;
                            let exe_path = find_game_exe(&entry.output_dir, &entry.game.exe_rel_path);
                            completed_records.push(InstalledGreenGame {
                                game_id: entry.game.id.clone(),
                                install_dir: entry.output_dir.to_string_lossy().into_owned(),
                                exe_path,
                                total_bytes: st.total_bytes,
                            });
                        }
                    }

                    if dirty {
                        let persist_to_save = if let Ok(mut g) = shared.lock() {
                            for snap in snapshots {
                                g.downloads.insert(snap.game_id.clone(), snap);
                            }
                            let had_completed = !completed_records.is_empty();
                            for rec in completed_records {
                                g.persist.installed.insert(rec.game_id.clone(), rec);
                            }
                            if had_completed {
                                Some(g.persist.clone())
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        if let Some(p) = persist_to_save {
                            let _ = p.save();
                        }
                        wake();
                    }
                }
            }
        }
    });
}

fn set_dl_error(shared: &Arc<Mutex<GreenGamesShared>>, game_id: &str, msg: &str) {
    if let Ok(mut g) = shared.lock() {
        if let Some(d) = g.downloads.get_mut(game_id) {
            d.state = DownloadState::Error(msg.to_string());
            d.download_speed_bps = 0.0;
            d.upload_speed_bps = 0.0;
        }
    }
}

fn sanitize_filename(raw: &str, fallback_idx: usize) -> String {
    let cleaned: String = raw
        .trim()
        .trim_matches('"')
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        format!("part_{:02}.bin", fallback_idx + 1)
    } else {
        cleaned
    }
}

fn filename_from_response(url: &str, content_disp: Option<&str>, idx: usize) -> String {
    if let Some(cd) = content_disp {
        for part in cd.split(';') {
            let t = part.trim();
            if let Some(rest) = t
                .strip_prefix("filename=")
                .or_else(|| t.strip_prefix("FILENAME="))
            {
                let name = sanitize_filename(rest, idx);
                if !name.is_empty() {
                    return name;
                }
            }
        }
    }
    if let Some(seg) = url
        .split('?')
        .next()
        .and_then(|u| u.rsplit('/').next())
        .filter(|s| !s.is_empty() && s.contains('.'))
    {
        return sanitize_filename(seg, idx);
    }
    format!("part_{:02}.bin", idx + 1)
}

async fn run_http_direct_download(
    game: GreenGameEntry,
    urls: Vec<String>,
    out_dir: PathBuf,
    paused: Arc<AtomicBool>,
    shared: Arc<Mutex<GreenGamesShared>>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let Ok(client) = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
    else {
        set_dl_error(&shared, &game.id, "Falha ao inicializar cliente de download direto.");
        wake();
        return;
    };

    let mut total_est = parse_size_text_to_bytes(&game.size).unwrap_or(0);
    let mut completed_bytes = 0u64;
    let total_parts = urls.len();

    for (idx, url) in urls.iter().enumerate() {
        let resp = match client.get(url).send().await {
            Ok(r) => r,
            Err(e) => {
                set_dl_error(
                    &shared,
                    &game.id,
                    &format!("Erro ao conectar na parte {}/{}: {e}", idx + 1, total_parts),
                );
                wake();
                return;
            }
        };

        if !resp.status().is_success() {
            set_dl_error(
                &shared,
                &game.id,
                &format!(
                    "Servidor retornou HTTP {} na parte {}/{}.",
                    resp.status().as_u16(),
                    idx + 1,
                    total_parts
                ),
            );
            wake();
            return;
        }

        let ct = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ct.contains("text/html") {
            set_dl_error(
                &shared,
                &game.id,
                "Este link direto exige confirmação no navegador (página HTML). Use o modo Download Integrado (Padrão).",
            );
            wake();
            return;
        }

        let cd = resp
            .headers()
            .get(reqwest::header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let part_len = resp.content_length().unwrap_or(0);
        if total_parts == 1 && part_len > 0 {
            total_est = part_len;
        } else if part_len > 0 && completed_bytes + part_len > total_est {
            total_est = completed_bytes + part_len;
        }

        let fname = filename_from_response(url, cd.as_deref(), idx);
        let dest_path = out_dir.join(&fname);
        let mut file = match fs::File::create(&dest_path) {
            Ok(f) => f,
            Err(e) => {
                set_dl_error(&shared, &game.id, &format!("Falha ao criar arquivo {fname}: {e}"));
                wake();
                return;
            }
        };

        let mut resp = resp;
        let mut window_bytes = 0u64;
        let mut last_tick = Instant::now();

        loop {
            while paused.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(250)).await;
                last_tick = Instant::now();
                window_bytes = 0;
            }
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    if let Err(e) = file.write_all(&chunk) {
                        set_dl_error(&shared, &game.id, &format!("Erro ao gravar disco: {e}"));
                        wake();
                        return;
                    }
                    let n = chunk.len() as u64;
                    completed_bytes = completed_bytes.saturating_add(n);
                    window_bytes = window_bytes.saturating_add(n);

                    let elapsed = last_tick.elapsed().as_secs_f64();
                    if elapsed >= 0.35 {
                        let bps = window_bytes as f64 / elapsed;
                        let effective_total = total_est.max(completed_bytes);
                        let pct = if effective_total > 0 {
                            ((completed_bytes as f64 / effective_total as f64) * 100.0)
                                .clamp(0.0, 99.9) as f32
                        } else {
                            ((idx as f32 / total_parts.max(1) as f32) * 100.0).clamp(0.0, 99.0)
                        };
                        let eta_secs = if effective_total > completed_bytes && bps > 1024.0 {
                            Some(((effective_total - completed_bytes) as f64 / bps).ceil() as u64)
                        } else {
                            None
                        };
                        if let Ok(mut g) = shared.lock() {
                            if let Some(d) = g.downloads.get_mut(&game.id) {
                                d.state = DownloadState::Downloading;
                                d.progress_bytes = completed_bytes;
                                d.total_bytes = effective_total;
                                d.progress_pct = pct;
                                d.download_speed_bps = bps;
                                d.peers_live = idx + 1;
                                d.peers_seen = total_parts;
                                d.eta_secs = eta_secs;
                            }
                        }
                        wake();
                        window_bytes = 0;
                        last_tick = Instant::now();
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    set_dl_error(&shared, &game.id, &format!("Conexão interrompida: {e}"));
                    wake();
                    return;
                }
            }
        }
    }

    let exe_path = find_game_exe(&out_dir, &game.exe_rel_path);
    let rec = InstalledGreenGame {
        game_id: game.id.clone(),
        install_dir: out_dir.to_string_lossy().into_owned(),
        exe_path,
        total_bytes: completed_bytes,
    };
    let persist_clone = if let Ok(mut g) = shared.lock() {
        g.downloads.insert(
            game.id.clone(),
            DownloadProgress {
                game_id: game.id.clone(),
                title: game.title.clone(),
                state: DownloadState::Completed,
                progress_bytes: completed_bytes,
                total_bytes: completed_bytes,
                progress_pct: 100.0,
                download_speed_bps: 0.0,
                upload_speed_bps: 0.0,
                peers_live: total_parts,
                peers_seen: total_parts,
                eta_secs: None,
                output_dir: out_dir.to_string_lossy().into_owned(),
            },
        );
        g.persist.installed.insert(rec.game_id.clone(), rec);
        Some(g.persist.clone())
    } else {
        None
    };
    if let Some(p) = persist_clone {
        let _ = p.save();
    }
    wake();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_catalog_supports_array_and_wrapped_object_and_aliases() {
        let wrapped = r#"\u{feff}{
            "games": [
                {
                    "name": "Cyber Drift",
                    "magnet_uri": "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
                    "cover": "https://cdn.example.com/cyber.png",
                    "desc": "Arcade racer",
                    "category": "Racing",
                    "size_text": "850 MB",
                    "developer": "Bruno",
                    "exe": "CyberDrift.exe"
                }
            ]
        }"#
        .replace(r"\u{feff}", "\u{FEFF}");
        let games = parse_catalog_json(&wrapped).expect("valid wrapped json");
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "cyber-drift");
        assert_eq!(games[0].title, "Cyber Drift");
        assert_eq!(games[0].genre, "Racing");
        assert_eq!(games[0].exe_rel_path, "CyberDrift.exe");

        let bare_array = r#"[
            {
                "id": "custom-id",
                "title": "Arena X",
                "magnet": "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01"
            }
        ]"#;
        let games2 = parse_catalog_json(bare_array).expect("valid array json");
        assert_eq!(games2.len(), 1);
        assert_eq!(games2[0].id, "custom-id");
        assert_eq!(games2[0].genre, "Indie");
    }

    #[test]
    fn parse_catalog_supports_green_downloads_schema() {
        let json = r#"{
            "name": "Green",
            "downloads": [
                {
                    "title": "Lake Ville meu Jogo",
                    "uris": [
                        "https://mirror.example.com/game.torrent",
                        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=LakeVille"
                    ],
                    "uploadDate": "2024-10-10T23:00:00.000Z",
                    "fileSize": "130.1 GB"
                }
            ]
        }"#;
        let games = parse_catalog_json(json).expect("valid green downloads schema");
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "lake-ville-meu-jogo");
        assert_eq!(games[0].title, "Lake Ville meu Jogo");
        assert_eq!(games[0].author, "Green");
        assert_eq!(games[0].size, "130.1 GB");
        assert_eq!(games[0].upload_date, "2024-10-10T23:00:00.000Z");
        assert!(games[0].magnet.starts_with("magnet:?"));
        assert!(games[0].version.is_empty());
    }

    #[test]
    fn parse_catalog_supports_green2_uri_groups_and_direct_only() {
        let json = r#"{
            "name": "Green2",
            "downloads": [
                {
                    "title": "4:AM",
                    "uris": ["magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"],
                    "uriGroups": [[
                        "https://filekeeper.net/4aox",
                        "https://filekeeper.net/1nvc761",
                        "https://filekeeper.net/r0h2hzo"
                    ]],
                    "uploadDate": "2026-12-15T01:00:23.000Z",
                    "fileSize": "5.4 GB"
                },
                {
                    "title": "Direct Only Game",
                    "uris": [],
                    "uriGroups": [["https://cdn.example.com/game.zip"]],
                    "fileSize": "1.2 GB"
                }
            ]
        }"#;
        let games = parse_catalog_json(json).expect("valid green2 schema");
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].author, "Green2");
        assert!(games[0].has_magnet());
        assert!(games[0].has_direct_http());
        assert_eq!(games[0].direct_http_urls().len(), 3);
        assert!(!games[1].has_magnet());
        assert!(games[1].has_direct_http());
        assert_eq!(games[1].direct_http_urls(), vec!["https://cdn.example.com/game.zip"]);
    }

    #[test]
    fn slugify_and_magnet_validation() {
        assert_eq!(slugify_id("  My Cool Game 2! "), "my-cool-game-2");
        assert!(is_valid_magnet_or_torrent_url("magnet:?xt=urn:btih:abc"));
        assert!(is_valid_magnet_or_torrent_url("https://example.com/game.torrent"));
        assert!(!is_valid_magnet_or_torrent_url("http://insecure.local/a.torrent"));
        assert!(!is_valid_magnet_or_torrent_url("ftp://bad/url"));
    }

    #[test]
    fn clean_title_strips_versions_brackets_and_repack_tags() {
        assert_eq!(
            clean_title_for_cover_search("Cyberpunk 2077 v2.12 + Phantom Liberty [FitGirl Repack]"),
            "Cyberpunk 2077"
        );
        assert_eq!(
            clean_title_for_cover_search("ELDEN RING (2024) Build 12345"),
            "ELDEN RING"
        );
        assert_eq!(
            clean_title_for_cover_search("Hollow_Knight_GOG"),
            "Hollow Knight"
        );
    }

    #[test]
    fn is_image_bytes_recognizes_jpeg_png_and_rejects_html() {
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1];
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        assert!(is_image_bytes(&jpg));
        assert!(is_image_bytes(&png));
        assert!(!is_image_bytes(b"<!DOCTYPE html><html>404</html>"));
    }

    #[test]
    fn detect_game_exe_prefers_rel_path_and_skips_uninstaller() {
        let tmp = std::env::temp_dir().join("gg_opt_greengames_exe_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("bin")).unwrap();
        fs::write(tmp.join("unins000.exe"), vec![0u8; 9000]).unwrap();
        fs::write(tmp.join("bin").join("MainGame.exe"), vec![0u8; 4096]).unwrap();

        let auto = find_game_exe(&tmp, "").expect("found main exe");
        assert!(auto.ends_with("MainGame.exe"));

        fs::write(tmp.join("Launcher.exe"), vec![0u8; 100]).unwrap();
        let explicit = find_game_exe(&tmp, "Launcher.exe").expect("found explicit exe");
        assert!(explicit.ends_with("Launcher.exe"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_size_text_and_safe_delete_guard_work() {
        assert_eq!(
            parse_size_text_to_bytes("130.1 GB"),
            Some((130.1 * 1024.0 * 1024.0 * 1024.0_f64).round() as u64)
        );
        assert_eq!(parse_size_text_to_bytes("850 MB"), Some(850 * 1024 * 1024));
        assert_eq!(parse_size_text_to_bytes("4,5 GiB"), Some((4.5 * 1024.0 * 1024.0 * 1024.0_f64).round() as u64));
        assert_eq!(parse_size_text_to_bytes(""), None);

        assert!(!is_safe_deletable_game_dir(Path::new(r"C:\")));
        assert!(!is_safe_deletable_game_dir(Path::new(r"C:\Windows")));
        assert!(!is_safe_deletable_game_dir(Path::new(r"C:\Users")));
    }

    #[test]
    fn librqbit_session_initializes_and_accepts_torrent() {
        let tmp = std::env::temp_dir().join("gg_opt_librqbit_unit_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("tokio rt");

        rt.block_on(async {
            let opts = SessionOptions {
                disable_dht: true,
                fastresume: false,
                ..Default::default()
            };
            let sess = Session::new_with_opts(tmp.clone(), opts)
                .await
                .expect("librqbit session starts cleanly");

            let magnet = ensure_magnet_trackers(
                "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=UnitTest",
            );
            assert!(magnet.contains("&tr="));

            // Minimal valid bencoded single-file .torrent (returns immediately offline!)
            let mut torrent_bytes: Vec<u8> = Vec::new();
            torrent_bytes.extend_from_slice(b"d4:infod6:lengthi1024e4:name8:test.bin12:piece lengthi16384e6:pieces20:");
            torrent_bytes.extend_from_slice(&[0xAAu8; 20]);
            torrent_bytes.extend_from_slice(b"ee");

            let add_opts = AddTorrentOptions {
                paused: true,
                overwrite: true,
                output_folder: Some(tmp.join("unit-game").to_string_lossy().into_owned()),
                ..Default::default()
            };
            let resp = sess
                .add_torrent(AddTorrent::from_bytes(torrent_bytes), Some(add_opts))
                .await
                .expect("torrent accepted by librqbit");
            let handle = resp.into_handle().expect("valid managed torrent handle");
            let stats = handle.stats();
            assert_eq!(stats.total_bytes, 1024);
            assert!(matches!(
                stats.state,
                TorrentStatsState::Paused | TorrentStatsState::Initializing
            ));
            sess.delete(TorrentIdOrHash::Id(handle.id()), true)
                .await
                .expect("delete torrent cleanly");
        });

        let _ = fs::remove_dir_all(&tmp);
    }

    /// Live online smoke test (run explicitly via `cargo test -p gg-opt-greengames live_bittorrent_magnet_metadata_fetch -- --ignored --nocapture`)
    /// using the legal public-domain Big Buck Bunny torrent magnet to verify DHT/trackers & metadata fetch.
    #[test]
    #[ignore]
    fn live_bittorrent_magnet_metadata_fetch() {
        let tmp = std::env::temp_dir().join("gg_opt_librqbit_live_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio rt");

        rt.block_on(async {
            let opts = SessionOptions {
                fastresume: false,
                ..Default::default()
            };
            let sess = Session::new_with_opts(tmp.clone(), opts)
                .await
                .expect("live librqbit session starts");
            // Legal public-domain Big Buck Bunny 1080p magnet (standard WebTorrent/BitTorrent test vector)
            let magnet = ensure_magnet_trackers(
                "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&dn=Big+Buck+Bunny",
            );
            let add_opts = AddTorrentOptions {
                list_only: true,
                ..Default::default()
            };
            let res = tokio::time::timeout(
                Duration::from_secs(20),
                sess.add_torrent(AddTorrent::from_url(&magnet), Some(add_opts)),
            )
            .await
            .expect("metadata fetch did not time out")
            .expect("librqbit resolved live magnet metadata");

            if let AddTorrentResponse::ListOnly(lo) = res {
                let mut total = 0u64;
                let mut files = 0usize;
                for fd in lo.info.iter_file_details().expect("file details") {
                    total += fd.len;
                    files += 1;
                }
                println!(
                    "LIVE TORRENT OK: name={:?}, files={}, total={} ({})",
                    lo.info.name,
                    files,
                    total,
                    format_size_bytes(total)
                );
                assert!(total > 100_000_000, "expected real Big Buck Bunny size > 100MB");
                assert!(files >= 1);
            } else {
                panic!("expected ListOnly response");
            }
        });

        let _ = fs::remove_dir_all(&tmp);
    }
}
