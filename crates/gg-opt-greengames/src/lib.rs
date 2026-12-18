pub mod achievements;

use achievements::{AchievementUnlockToast, AchievementsManager, GameAchievementsSnapshot};
use gg_opt_win32::game_scanner::{launch_game, open_install_folder, DetectedGame, GamePlatform};
use gg_opt_win32::speake::winhttp_download_bytes;
use librqbit::api::TorrentIdOrHash;
use librqbit::{AddTorrent, AddTorrentOptions, ManagedTorrent, Session, TorrentStatsState};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::mpsc::{self, UnboundedSender};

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

        if g.title.is_empty() || !is_valid_magnet_or_torrent_url(&g.magnet) {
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

enum EngineCmd {
    StartDownload {
        game: GreenGameEntry,
        base_download_dir: PathBuf,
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
    covers_in_flight: HashSet<String>,
    covers_failed: HashSet<String>,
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

        // Background achievement watcher: monitors installed games' save/achievement files every 3s
        let watch_shared = Arc::clone(&shared);
        let watch_ach = Arc::clone(&achievements);
        let _ = std::thread::Builder::new()
            .name("gg-opt-green-ach-watch".to_string())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(3));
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
            g.last_sync_status = Some("Sincronizando catálogo Green Cloud...".to_string());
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
        let (game_opt, base_dir) = if let Ok(mut g) = self.shared.lock() {
            let game = g.persist.cached_games.iter().find(|x| x.id == game_id).cloned();
            let base = PathBuf::from(g.persist.download_dir.trim());
            if let Some(ref gm) = game {
                let out_dir = base.join(slugify_id(&gm.id));
                g.downloads.insert(
                    gm.id.clone(),
                    DownloadProgress {
                        game_id: gm.id.clone(),
                        title: gm.title.clone(),
                        state: DownloadState::FetchingMetadata,
                        progress_bytes: 0,
                        total_bytes: 0,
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
            let _ = self.cmd_tx.send(EngineCmd::StartDownload {
                game,
                base_download_dir: base_dir,
            });
            (self.wake_cb)();
        }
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
            if dir.is_dir() && dir != base_dir && dir.starts_with(&base_dir) {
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
        let mut session_opt: Option<(PathBuf, Arc<Session>)> = None;
        let mut active: HashMap<String, ActiveTorrent> = HashMap::new();
        let mut ticker = tokio::time::interval(Duration::from_millis(400));

        loop {
            tokio::select! {
                cmd_opt = cmd_rx.recv() => {
                    let Some(cmd) = cmd_opt else {
                        break;
                    };
                    match cmd {
                        EngineCmd::Shutdown => break,
                        EngineCmd::StartDownload { game, base_download_dir } => {
                            if fs::create_dir_all(&base_download_dir).is_err() {
                                set_dl_error(&shared, &game.id, "Não foi possível criar a pasta de downloads.");
                                wake();
                                continue;
                            }
                            let need_new_session = session_opt
                                .as_ref()
                                .map(|(p, _)| p != &base_download_dir)
                                .unwrap_or(true);
                            if need_new_session {
                                match Session::new(base_download_dir.clone()).await {
                                    Ok(sess) => {
                                        session_opt = Some((base_download_dir.clone(), sess));
                                    }
                                    Err(e) => {
                                        set_dl_error(&shared, &game.id, &format!("Erro ao iniciar sessão BitTorrent: {e}"));
                                        wake();
                                        continue;
                                    }
                                }
                            }
                            let Some((_, ref sess)) = session_opt else {
                                continue;
                            };

                            if let Some(prev) = active.remove(&game.id) {
                                let _ = sess.delete(TorrentIdOrHash::Id(prev.handle.id()), false).await;
                            }

                            let out_dir = base_download_dir.join(slugify_id(&game.id));
                            let _ = fs::create_dir_all(&out_dir);
                            let opts = AddTorrentOptions {
                                overwrite: true,
                                output_folder: Some(out_dir.to_string_lossy().into_owned()),
                                ..Default::default()
                            };
                            match sess.add_torrent(AddTorrent::from_url(&game.magnet), Some(opts)).await {
                                Ok(resp) => {
                                    if let Some(handle) = resp.into_handle() {
                                        active.insert(
                                            game.id.clone(),
                                            ActiveTorrent {
                                                handle,
                                                game,
                                                output_dir: out_dir,
                                                marked_completed: false,
                                            },
                                        );
                                    } else {
                                        set_dl_error(&shared, &game.id, "Torrent não retornou handle válido.");
                                    }
                                }
                                Err(e) => {
                                    set_dl_error(&shared, &game.id, &format!("Falha ao adicionar magnet: {e}"));
                                }
                            }
                            wake();
                        }
                        EngineCmd::PauseDownload { game_id } => {
                            if let (Some((_, ref sess)), Some(entry)) = (&session_opt, active.get(&game_id)) {
                                let _ = sess.pause(&entry.handle).await;
                            }
                            wake();
                        }
                        EngineCmd::ResumeDownload { game_id } => {
                            if let (Some((_, ref sess)), Some(entry)) = (&session_opt, active.get(&game_id)) {
                                let _ = sess.unpause(&entry.handle).await;
                            }
                            wake();
                        }
                        EngineCmd::CancelDownload { game_id, delete_files } => {
                            if let (Some((_, ref sess)), Some(entry)) = (&session_opt, active.remove(&game_id)) {
                                let _ = sess.delete(TorrentIdOrHash::Id(entry.handle.id()), delete_files).await;
                            }
                            wake();
                        }
                    }
                }
                _ = ticker.tick() => {
                    if active.is_empty() {
                        continue;
                    }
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
}
