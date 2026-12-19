use crate::cloud_db::{merge_playtime_maps, CloudDbService};
use crate::profile::{
    compute_gamer_level, format_playtime, tick_running_games_playtime, ProfileService,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use gg_opt_core::{ProfileTier, SnapshotEngine, Tweak};
use gg_opt_greengames::{
    format_size_bytes, is_safe_deletable_game_dir, query_volume_space, DownloadState,
    GreenGamesService,
};
use gg_opt_shield::types::ScanMode;
use gg_opt_shield::ShieldService;
use gg_opt_sysinfo::{detect_system_context, SystemContext};
use gg_opt_telemetry::TelemetryService;
use gg_opt_tweaks::{all_tweaks, tweaks_for_profile};
use gg_opt_win32::cleaner::{clean_junk_categories, scan_junk_categories};
use gg_opt_win32::exterminator::{
    bad_process_catalog, block_process_ifeo, is_ifeo_blocked, unblock_process_ifeo,
};
use gg_opt_win32::fps_tracker::{foreground_any_app_pid, FpsTrackerService};
use gg_opt_win32::game_scanner::{
    add_custom_game, format_game_size, launch_game, open_install_folder, scan_installed_games,
    DetectedGame,
};
use gg_opt_win32::gpu_tuner::{FanControlMode, GpuCapabilities, GpuOcProfile, GpuTunerEngine};
use gg_opt_win32::memory_timer::{purge_memory_list, set_timer_resolution, MemoryCleanCommand};
use gg_opt_win32::native_overlay::{NativeOverlayService, OverlayMetrics};
use gg_opt_win32::process::trim_current_process_working_set;
use gg_opt_win32::restore::create_restore_point;
use gg_opt_win32::speake::{CallState, NoiseSuppressionLevel, SpeakeService};
use gg_opt_win32::updater::{
    check_github_update, download_and_apply_update, open_url_in_browser, UpdateCheckResult,
    LOCAL_GIT_SHA, LOCAL_VERSION,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State, WindowEvent};

const TRAY_ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");

#[derive(Debug, Clone, Default, Serialize)]
pub struct ProfileProgress {
    pub running: bool,
    pub tier: String,
    pub total: usize,
    pub done: usize,
    pub current_name: String,
    pub succeeded: usize,
    pub failed: usize,
    pub logs: Vec<String>,
}

pub struct AppState {
    pub sys: SystemContext,
    pub telemetry: Arc<TelemetryService>,
    pub fps_tracker: Arc<FpsTrackerService>,
    pub overlay: NativeOverlayService,
    pub ui_visible: Arc<AtomicBool>,
    pub speake: SpeakeService,
    pub shield: ShieldService,
    pub green_games: GreenGamesService,
    pub gpu_engine: GpuTunerEngine,
    pub gpu_caps: Vec<GpuCapabilities>,
    pub games: Arc<Mutex<Vec<DetectedGame>>>,
    pub games_scanning: Arc<Mutex<bool>>,
    pub favorites: Arc<Mutex<HashSet<String>>>,
    pub exe_overrides: Arc<Mutex<HashMap<String, String>>>,
    pub profile: ProfileService,
    pub cloud: CloudDbService,
    pub profile_progress: Arc<Mutex<ProfileProgress>>,
}

impl AppState {
    pub fn new() -> Self {
        let sys = detect_system_context();
        let telemetry = Arc::new(TelemetryService::start());
        let fps_tracker = Arc::new(FpsTrackerService::start());
        let ui_visible = Arc::new(AtomicBool::new(true));
        fps_tracker.set_active(true);

        // Native Win32 FPS Overlay: runs on its own OS thread, works even when main app is in tray
        let ov_tel = Arc::clone(&telemetry);
        let ov_fps = Arc::clone(&fps_tracker);
        let ov_self_pid = std::process::id();
        let ov_provider = Arc::new(move || {
            // Auto-bind foreground app/game PID for accurate ETW FPS even when GG-OPT is in tray
            if let Some((exe, pid)) = foreground_any_app_pid() {
                let low = exe.to_ascii_lowercase();
                let ignore = pid == ov_self_pid
                    || low == "explorer.exe"
                    || low == "searchhost.exe"
                    || low == "shellexperiencehost.exe"
                    || low == "startmenuexperiencehost.exe"
                    || low == "applicationframehost.exe"
                    || low == "dwm.exe";
                if !ignore {
                    ov_fps.set_target_pid(pid);
                }
            }
            let f = ov_fps.latest();
            let t = ov_tel.latest();
            OverlayMetrics {
                fps: f.fps.round().max(0.0) as u32,
                fps_1pct: f.fps_1pct_low.round().max(0.0) as u32,
                frametime_ms: f.frametime_ms,
                gpu_pct: t.gpu.as_ref().map(|g| g.gpu_load_pct).unwrap_or(0),
                gpu_temp_c: t.gpu.as_ref().map(|g| g.temp_c).unwrap_or(0),
                cpu_pct: t.cpu_usage_pct.round().max(0.0) as u32,
                ram_used_gb: t.ram_used_gb,
            }
        });

        let tog_tel = Arc::clone(&telemetry);
        let tog_fps = Arc::clone(&fps_tracker);
        let tog_ui = Arc::clone(&ui_visible);
        let overlay = NativeOverlayService::start(
            ov_provider,
            Some(Arc::new(move |ov_on: bool| {
                let active = ov_on || tog_ui.load(Ordering::Relaxed);
                tog_tel
                    .controls
                    .ui_or_overlay_active
                    .store(active, Ordering::Relaxed);
                tog_fps.set_active(active);
                if !ov_on {
                    tog_fps.set_target_pid(0);
                }
            })),
        );

        let speake = SpeakeService::start(Box::new(|| {}));
        let shield = ShieldService::start(Box::new(|| {}));
        let green_games = GreenGamesService::start(Box::new(|| {}));
        let gpu_engine = GpuTunerEngine::detect();
        let gpu_caps = gpu_engine.list_gpus();
        let games = Arc::new(Mutex::new(Vec::<DetectedGame>::new()));
        let games_scanning = Arc::new(Mutex::new(true));
        let favorites = Arc::new(Mutex::new(load_favorites()));
        let exe_overrides = Arc::new(Mutex::new(load_exe_overrides()));
        let profile = ProfileService::load();
        let cloud = CloudDbService::load();
        if profile.snapshot().account_created {
            speake.set_display_name(&profile.snapshot().display_name);
        }

        // Background playtime tracker + periodic cloud push every 15s (cloud push every ~60s)
        let pt_profile = profile.clone_arc();
        let pt_games = Arc::clone(&games);
        let pt_overrides = Arc::clone(&exe_overrides);
        let pt_cloud = cloud.clone();
        let _ = std::thread::Builder::new()
            .name("gg-opt-playtime-watch".to_string())
            .spawn(move || {
                let mut tick_count = 0u64;
                let mut playtime_dirty = false;
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(15));
                    tick_count += 1;
                    let overrides_map = pt_overrides
                        .lock()
                        .map(|m| m.clone())
                        .unwrap_or_default();
                    let mut known: Vec<(String, String, String, String)> = pt_games
                        .lock()
                        .map(|list| {
                            list.iter()
                                .filter_map(|g| {
                                    let exe = overrides_map
                                        .get(&g.id)
                                        .and_then(|p| std::path::Path::new(p).file_name())
                                        .map(|n| n.to_string_lossy().to_ascii_lowercase())
                                        .or_else(|| g.exe_name.as_ref().map(|n| n.to_ascii_lowercase()))?;
                                    Some((g.id.clone(), g.title.clone(), g.platform.label().to_string(), exe))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if let Ok(p) = pt_profile.lock() {
                        for gp in p.playtime.values() {
                            if !gp.exe_name.is_empty() && !known.iter().any(|k| k.0 == gp.game_id) {
                                known.push((
                                    gp.game_id.clone(),
                                    gp.title.clone(),
                                    gp.platform.clone(),
                                    gp.exe_name.to_ascii_lowercase(),
                                ));
                            }
                        }
                    }
                    if tick_running_games_playtime(&pt_profile, &known, 15) {
                        playtime_dirty = true;
                    }
                    if playtime_dirty && tick_count % 4 == 0 && pt_cloud.is_signed_in() {
                        if let Ok(p) = pt_profile.lock() {
                            let items: Vec<_> = p.playtime.values().cloned().collect();
                            drop(p);
                            if pt_cloud.push_playtime_batch(&items).is_ok() {
                                playtime_dirty = false;
                            }
                        }
                    }
                }
            });

        // Initial background cloud pull if already signed in
        if cloud.is_signed_in() {
            let c_cloud = cloud.clone();
            let c_prof = profile.clone_arc();
            let c_favs = Arc::clone(&favorites);
            std::thread::spawn(move || {
                if let Ok(Some(row)) = c_cloud.pull_profile() {
                    if let Ok(mut p) = c_prof.lock() {
                        p.account_created = true;
                        if !row.display_name.is_empty() { p.display_name = row.display_name; }
                        if !row.handle.is_empty() { p.handle = row.handle; }
                        if !row.bio.is_empty() { p.bio = row.bio; }
                        if !row.avatar_data_url.is_empty() { p.avatar_data_url = row.avatar_data_url; }
                        if !row.banner_theme.is_empty() { p.banner_theme = row.banner_theme; }
                        p.save();
                    }
                }
                if let Ok(cloud_pt) = c_cloud.pull_playtime() {
                    if let Ok(mut p) = c_prof.lock() {
                        if merge_playtime_maps(&mut p.playtime, cloud_pt) {
                            p.save();
                        }
                    }
                }
                if let Ok(cloud_favs) = c_cloud.pull_favorites() {
                    if let Ok(mut f) = c_favs.lock() {
                        let before = f.len();
                        for gid in cloud_favs { f.insert(gid); }
                        if f.len() != before { save_favorites(&f); }
                    }
                }
            });
        }

        // Initial background game scan
        let bg_games = Arc::clone(&games);
        let bg_scan = Arc::clone(&games_scanning);
        std::thread::spawn(move || {
            let found = scan_installed_games();
            if let Ok(mut g) = bg_games.lock() {
                *g = found;
            }
            if let Ok(mut s) = bg_scan.lock() {
                *s = false;
            }
        });

        Self {
            sys,
            telemetry,
            fps_tracker,
            overlay,
            ui_visible,
            speake,
            shield,
            green_games,
            gpu_engine,
            gpu_caps,
            games,
            games_scanning,
            favorites,
            exe_overrides,
            profile,
            cloud,
            profile_progress: Arc::new(Mutex::new(ProfileProgress::default())),
        }
    }
}

fn favorites_path() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("GG-OPT").join("gaming_favorites.json")
}

fn load_favorites() -> HashSet<String> {
    std::fs::read_to_string(favorites_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn save_favorites(set: &HashSet<String>) {
    let p = favorites_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let list: Vec<&String> = set.iter().collect();
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(p, json);
    }
}

fn exe_overrides_path() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("GG-OPT").join("game_exe_overrides.json")
}

fn load_exe_overrides() -> HashMap<String, String> {
    std::fs::read_to_string(exe_overrides_path())
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
        .unwrap_or_default()
}

fn save_exe_overrides(map: &HashMap<String, String>) {
    let p = exe_overrides_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(map) {
        let _ = std::fs::write(p, json);
    }
}

fn file_to_data_uri(path: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 12 || bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mime = if bytes[0] == 0xFF && bytes[1] == 0xD8 {
        "image/jpeg"
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", B64.encode(&bytes)))
}

// ---------------------------------------------------------------------------
// System Overview & Window Commands
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct SystemOverviewDto {
    version: String,
    git_sha: String,
    is_admin: bool,
    os_label: String,
    cpu_name: String,
    cpu_cores: usize,
    gpu_name: String,
    ram_total_gb: f32,
    ram_used_gb: f32,
    cpu_pct: f32,
    gpu_load_pct: u32,
    gpu_temp_c: u32,
    gpu_vram_used_mb: u64,
    gpu_vram_total_mb: u64,
    gpu_clock_mhz: u32,
    fps: f32,
    fps_1pct_low: f32,
    frametime_ms: f32,
    frametime_history: Vec<f32>,
    game_boost_active: bool,
    speake_latency_ms: Option<u32>,
    speake_in_call: bool,
    games_count: usize,
    green_active_downloads: usize,
    overlay_enabled: bool,
}

#[tauri::command]
fn get_system_overview(state: State<'_, AppState>) -> SystemOverviewDto {
    let snap = state.telemetry.latest();
    let fps = state.fps_tracker.latest();
    let (speake_latency_ms, speake_in_call) = state.speake.overview_stats();
    let green_active = state.green_games.active_downloads_count();
    let games_count = state.games.lock().map(|g| g.len()).unwrap_or(0);
    let gpu_name = state
        .gpu_caps
        .first()
        .map(|c| c.name.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| state.sys.gpu_vendor.label().to_string());

    SystemOverviewDto {
        version: LOCAL_VERSION.to_string(),
        git_sha: LOCAL_GIT_SHA.to_string(),
        is_admin: state.sys.is_admin,
        os_label: format!(
            "Windows {} ({})",
            if state.sys.is_win11 { "11" } else { "10" },
            state.sys.os_build
        ),
        cpu_name: state.sys.cpu_name.trim().to_string(),
        cpu_cores: state.sys.cpu_logical_cores,
        gpu_name,
        ram_total_gb: snap.ram_total_gb.max(state.sys.total_ram_gb as f32),
        ram_used_gb: snap.ram_used_gb,
        cpu_pct: snap.cpu_usage_pct,
        gpu_load_pct: snap.gpu.as_ref().map(|g| g.gpu_load_pct).unwrap_or(0),
        gpu_temp_c: snap.gpu.as_ref().map(|g| g.temp_c).unwrap_or(0),
        gpu_vram_used_mb: snap.gpu.as_ref().map(|g| g.vram_used_mb).unwrap_or(0),
        gpu_vram_total_mb: snap.gpu.as_ref().map(|g| g.vram_total_mb).unwrap_or(0),
        gpu_clock_mhz: snap.gpu.as_ref().map(|g| g.core_clock_mhz).unwrap_or(0),
        fps: fps.fps,
        fps_1pct_low: fps.fps_1pct_low,
        frametime_ms: fps.frametime_ms,
        frametime_history: fps.history_ms.iter().copied().collect(),
        game_boost_active: state
            .telemetry
            .controls
            .game_boost_enabled
            .load(Ordering::Relaxed),
        speake_latency_ms,
        speake_in_call,
        games_count,
        green_active_downloads: green_active,
        overlay_enabled: state.overlay.is_enabled(),
    }
}

#[tauri::command]
fn toggle_overlay_cmd(state: State<'_, AppState>) -> bool {
    state.overlay.toggle()
}

#[tauri::command]
fn set_overlay_enabled_cmd(state: State<'_, AppState>, enabled: bool) -> bool {
    state.overlay.set_enabled(enabled);
    state.overlay.is_enabled()
}

fn sync_background_activity(state: &AppState, visible: bool) {
    state.ui_visible.store(visible, Ordering::Relaxed);
    let active = visible || state.overlay.is_enabled();
    state
        .telemetry
        .controls
        .ui_or_overlay_active
        .store(active, Ordering::Relaxed);
    state.fps_tracker.set_active(active);
    if !visible {
        let ui_flag = Arc::clone(&state.ui_visible);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            if !ui_flag.load(Ordering::Relaxed) {
                trim_current_process_working_set();
            }
        });
    }
}

#[tauri::command]
fn set_ui_visible_cmd(state: State<'_, AppState>, visible: bool) {
    sync_background_activity(&state, visible);
}

#[tauri::command]
fn toggle_game_boost(state: State<'_, AppState>, enabled: bool) -> bool {
    state
        .telemetry
        .controls
        .game_boost_enabled
        .store(enabled, Ordering::Relaxed);
    if enabled {
        let _ = purge_memory_list(MemoryCleanCommand::PurgeStandbyList);
        let _ = set_timer_resolution(5000, true);
    }
    enabled
}

#[tauri::command]
async fn check_update_cmd() -> serde_json::Value {
    let res = tauri::async_runtime::spawn_blocking(check_github_update)
        .await
        .unwrap_or_else(|e| UpdateCheckResult::Error(format!("Erro interno: {e}")));
    match res {
        UpdateCheckResult::UpToDate {
            remote_version,
            summary,
            ..
        } => serde_json::json!({
            "status": "up_to_date",
            "local_version": LOCAL_VERSION,
            "remote_version": remote_version,
            "summary": summary,
        }),
        UpdateCheckResult::UpdateAvailable {
            remote_version,
            html_url,
            download_url,
            ..
        } => serde_json::json!({
            "status": "update_available",
            "local_version": LOCAL_VERSION,
            "remote_version": remote_version,
            "release_url": html_url,
            "has_exe": download_url.is_some(),
            "asset_url": download_url.unwrap_or(html_url),
        }),
        UpdateCheckResult::Error(e) => serde_json::json!({
            "status": "error",
            "message": e,
        }),
    }
}

#[tauri::command]
async fn apply_update_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_url: String,
) -> Result<String, String> {
    let url = asset_url.clone();
    tauri::async_runtime::spawn_blocking(move || download_and_apply_update(&url))
        .await
        .map_err(|e| format!("Erro interno ao baixar atualização: {e}"))??;

    // Flush active voice call and exit cleanly so the updater script can replace gg-opt.exe and relaunch
    state.speake.hangup_and_flush();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(350));
        app.exit(0);
        std::thread::sleep(std::time::Duration::from_millis(400));
        std::process::exit(0);
    });
    Ok("Atualização baixada! Reiniciando GG-OPT...".to_string())
}

#[tauri::command]
fn open_external_url_cmd(url: String) {
    let _ = open_url_in_browser(&url);
}

#[tauri::command]
fn window_hide_to_tray(app: AppHandle, state: State<'_, AppState>) {
    sync_background_activity(&state, false);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn quit_app_cmd(app: AppHandle, state: State<'_, AppState>) {
    state.speake.hangup_and_flush();
    app.exit(0);
}

// ---------------------------------------------------------------------------
// Gaming Hub Commands
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct GameDto {
    id: String,
    title: String,
    platform: String,
    platform_key: String,
    install_dir: String,
    exe_name: Option<String>,
    cover_path: Option<String>,
    size_bytes: u64,
    size_label: String,
    favorite: bool,
    has_exe: bool,
    can_delete: bool,
    playtime_secs: u64,
    playtime_label: String,
    last_played_unix: u64,
    ach_unlocked: usize,
    ach_total: usize,
}

#[derive(Serialize)]
struct GamesListDto {
    scanning: bool,
    games: Vec<GameDto>,
}

#[tauri::command]
fn get_games(state: State<'_, AppState>) -> GamesListDto {
    let scanning = state.games_scanning.lock().map(|s| *s).unwrap_or(false);
    let favs = state
        .favorites
        .lock()
        .map(|f| f.clone())
        .unwrap_or_default();
    let overrides = state
        .exe_overrides
        .lock()
        .map(|o| o.clone())
        .unwrap_or_default();
    let mut list = state
        .games
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    // Merge installed Green Games into the Gaming Library
    let mut seen_dirs: HashSet<String> = list
        .iter()
        .map(|g| g.install_dir.trim_end_matches('\\').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    for gg in state.green_games.installed_as_detected_games() {
        let key = gg.install_dir.trim_end_matches('\\').to_ascii_lowercase();
        if seen_dirs.insert(key) {
            list.push(gg);
        }
    }

    let ach_summary = state.green_games.achievements_summary();
    let games = list
        .into_iter()
        .map(|g| {
            let is_green = g.id.starts_with("green:");
            let (platform, pk) = if is_green {
                ("Green Games".to_string(), "green")
            } else {
                let pk = match g.platform {
                    gg_opt_win32::game_scanner::GamePlatform::Steam => "steam",
                    gg_opt_win32::game_scanner::GamePlatform::Epic => "epic",
                    gg_opt_win32::game_scanner::GamePlatform::Xbox => "xbox",
                    gg_opt_win32::game_scanner::GamePlatform::Riot => "riot",
                    gg_opt_win32::game_scanner::GamePlatform::Gog => "gog",
                    gg_opt_win32::game_scanner::GamePlatform::Ubisoft => "ubisoft",
                    gg_opt_win32::game_scanner::GamePlatform::Custom => "custom",
                };
                (g.platform.label().to_string(), pk)
            };
            let override_exe = overrides
                .get(&g.id)
                .filter(|p| std::path::Path::new(p).is_file())
                .cloned();
            let exe_name = override_exe
                .as_deref()
                .and_then(|p| std::path::Path::new(p).file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .or(g.exe_name);
            let has_exe = override_exe.is_some()
                || (!g.launch_uri.trim().is_empty()
                    && (g.launch_uri.contains("://")
                        || std::path::Path::new(&g.launch_uri).is_file()));
            let can_delete = is_safe_deletable_game_dir(std::path::Path::new(&g.install_dir));
            let (playtime_secs, last_played_unix) = state.profile.playtime_for(&g.id);
            let playtime_label = format_playtime(playtime_secs);
            let green_key = g.id.strip_prefix("green:").unwrap_or(&g.id);
            let slug_title = gg_opt_greengames::slugify_id(&g.title);
            let (ach_unlocked, ach_total) = ach_summary
                .get(green_key)
                .or_else(|| ach_summary.get(&slug_title))
                .copied()
                .unwrap_or((0, 0));
            GameDto {
                favorite: favs.contains(&g.id),
                size_label: format_game_size(g.size_bytes),
                platform,
                platform_key: pk.to_string(),
                id: g.id,
                title: g.title,
                install_dir: g.install_dir,
                exe_name,
                cover_path: g.cover_path,
                size_bytes: g.size_bytes,
                has_exe,
                can_delete,
                playtime_secs,
                playtime_label,
                last_played_unix,
                ach_unlocked,
                ach_total,
            }
        })
        .collect();
    GamesListDto { scanning, games }
}

#[tauri::command]
fn rescan_games(state: State<'_, AppState>) {
    if let Ok(mut s) = state.games_scanning.lock() {
        if *s {
            return;
        }
        *s = true;
    }
    let bg_games = Arc::clone(&state.games);
    let bg_scan = Arc::clone(&state.games_scanning);
    std::thread::spawn(move || {
        let found = scan_installed_games();
        if let Ok(mut g) = bg_games.lock() {
            *g = found;
        }
        if let Ok(mut s) = bg_scan.lock() {
            *s = false;
        }
    });
}

#[tauri::command]
fn get_game_cover(
    state: State<'_, AppState>,
    game_id: String,
    title: String,
    cover_path: Option<String>,
) -> Option<String> {
    if let Some(p) = cover_path {
        let pb = PathBuf::from(&p);
        if pb.is_file() {
            if let Some(uri) = file_to_data_uri(&pb) {
                return Some(uri);
            }
        }
    }
    state
        .green_games
        .ensure_cover_path(&game_id, &title, "")
        .and_then(|p| file_to_data_uri(&p))
}

#[tauri::command]
fn toggle_favorite(state: State<'_, AppState>, game_id: String) -> bool {
    if let Ok(mut favs) = state.favorites.lock() {
        let now_fav = if favs.remove(&game_id) {
            false
        } else {
            favs.insert(game_id.clone());
            true
        };
        save_favorites(&favs);
        if state.cloud.is_signed_in() {
            let cl = state.cloud.clone();
            std::thread::spawn(move || {
                let _ = cl.set_favorite_cloud(&game_id, now_fav);
            });
        }
        return now_fav;
    }
    false
}

#[tauri::command]
fn launch_game_boost(state: State<'_, AppState>, game_id: String) -> Result<String, String> {
    let override_exe = state
        .exe_overrides
        .lock()
        .ok()
        .and_then(|o| o.get(&game_id).cloned())
        .filter(|p| std::path::Path::new(p).is_file());

    let mut target = state
        .games
        .lock()
        .ok()
        .and_then(|g| g.iter().find(|x| x.id == game_id).cloned())
        .or_else(|| {
            state
                .green_games
                .installed_as_detected_games()
                .into_iter()
                .find(|x| x.id == game_id)
        })
        .ok_or_else(|| "Jogo não encontrado na biblioteca.".to_string())?;

    if let Some(exe) = override_exe {
        target.launch_uri = exe.clone();
        target.platform = gg_opt_win32::game_scanner::GamePlatform::Custom;
        if let Some(parent) = std::path::Path::new(&exe).parent() {
            target.install_dir = parent.to_string_lossy().into_owned();
        }
    }

    if target.launch_uri.trim().is_empty() {
        return Err(
            "Nenhum executável .exe vinculado a este jogo. Use 'Selecionar .exe' no menu do jogo."
                .to_string(),
        );
    }

    launch_game(&target).map_err(|e| e.to_string())?;
    let plat_lbl = if target.id.starts_with("green:") {
        "Green Games"
    } else {
        target.platform.label()
    };
    state.profile.record_launch(
        &target.id,
        &target.title,
        plat_lbl,
        target.exe_name.as_deref(),
    );
    let _ = purge_memory_list(MemoryCleanCommand::PurgeStandbyList);
    let _ = set_timer_resolution(5000, true);
    state
        .telemetry
        .controls
        .game_boost_enabled
        .store(true, Ordering::Relaxed);
    Ok(format!("Iniciado com Game Boost: {}", target.title))
}

#[tauri::command]
fn set_game_exe_cmd(
    state: State<'_, AppState>,
    game_id: String,
    exe_path: String,
) -> Result<String, String> {
    let p = std::path::Path::new(exe_path.trim());
    if !p.is_file() {
        return Err("Arquivo .exe selecionado não existe.".to_string());
    }
    let clean = p.to_string_lossy().into_owned();
    if let Some(gid) = game_id.strip_prefix("green:") {
        let _ = state.green_games.set_installed_exe(gid, &clean);
    }
    if let Ok(mut map) = state.exe_overrides.lock() {
        map.insert(game_id, clean.clone());
        save_exe_overrides(&map);
    }
    Ok(format!(
        "Executável vinculado: {}",
        p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
    ))
}

#[tauri::command]
fn delete_game_folder_cmd(state: State<'_, AppState>, game_id: String) -> Result<String, String> {
    if let Some(gid) = game_id.strip_prefix("green:") {
        state.green_games.uninstall_game(gid);
        if let Ok(mut map) = state.exe_overrides.lock() {
            if map.remove(&game_id).is_some() {
                save_exe_overrides(&map);
            }
        }
        return Ok("Pasta do jogo excluída com sucesso.".to_string());
    }

    let target = state
        .games
        .lock()
        .ok()
        .and_then(|g| g.iter().find(|x| x.id == game_id).cloned())
        .ok_or_else(|| "Jogo não encontrado na biblioteca.".to_string())?;
    let dir = std::path::Path::new(&target.install_dir);
    if !is_safe_deletable_game_dir(dir) {
        return Err(
            "Por segurança, esta pasta não pode ser excluída automaticamente pelo app.".to_string(),
        );
    }
    std::fs::remove_dir_all(dir)
        .map_err(|e| format!("Falha ao excluir pasta do jogo: {e}"))?;
    if let Ok(mut g) = state.games.lock() {
        g.retain(|x| x.id != game_id);
    }
    if let Ok(mut map) = state.exe_overrides.lock() {
        if map.remove(&game_id).is_some() {
            save_exe_overrides(&map);
        }
    }
    Ok(format!("Pasta de '{}' excluída do disco.", target.title))
}

#[tauri::command]
fn list_drives_cmd() -> Vec<serde_json::Value> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLogicalDrives() -> u32;
            fn GetDriveTypeW(lpRootPathName: *const u16) -> u32;
        }
        const DRIVE_REMOVABLE: u32 = 2;
        const DRIVE_FIXED: u32 = 3;

        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for i in 0..26u32 {
            if (mask & (1 << i)) == 0 {
                continue;
            }
            let ch = (b'A' + i as u8) as char;
            let root = format!("{ch}:\\");
            let wide: Vec<u16> = std::ffi::OsStr::new(&root)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let dtype = unsafe { GetDriveTypeW(wide.as_ptr()) };
            if dtype != DRIVE_FIXED && dtype != DRIVE_REMOVABLE {
                continue;
            }
            if let Some((free_bytes, total_bytes)) =
                query_volume_space(std::path::Path::new(&root))
            {
                let default_green_dir = if ch == 'C' {
                    gg_opt_greengames::default_download_dir()
                        .to_string_lossy()
                        .into_owned()
                } else {
                    format!("{ch}:\\GreenGames")
                };
                out.push(serde_json::json!({
                    "letter": format!("{ch}:"),
                    "root": root,
                    "removable": dtype == DRIVE_REMOVABLE,
                    "free_bytes": free_bytes,
                    "total_bytes": total_bytes,
                    "free_label": format_size_bytes(free_bytes),
                    "total_label": format_size_bytes(total_bytes),
                    "default_green_dir": default_green_dir,
                }));
            }
        }
        out
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[tauri::command]
fn check_path_space_cmd(path: String) -> serde_json::Value {
    match query_volume_space(std::path::Path::new(path.trim())) {
        Some((free_bytes, total_bytes)) => serde_json::json!({
            "ok": true,
            "free_bytes": free_bytes,
            "total_bytes": total_bytes,
            "free_label": format_size_bytes(free_bytes),
            "total_label": format_size_bytes(total_bytes),
        }),
        None => serde_json::json!({ "ok": false, "free_bytes": 0, "total_bytes": 0 }),
    }
}

#[tauri::command]
async fn pick_exe_file_cmd(initial_dir: Option<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let init = initial_dir
            .unwrap_or_default()
            .replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Title = 'Selecionar executável do jogo (.exe)'; \
             $d.Filter = 'Executáveis (*.exe)|*.exe|Todos os arquivos (*.*)|*.*'; \
             if ('{init}' -and (Test-Path '{init}')) {{ $d.InitialDirectory = '{init}' }}; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.FileName }}"
        );
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn pick_folder_cmd(initial_dir: Option<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let init = initial_dir
            .unwrap_or_default()
            .replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = 'Escolha a pasta onde o jogo será instalado'; \
             if ('{init}' -and (Test-Path '{init}')) {{ $d.SelectedPath = '{init}' }}; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.SelectedPath }}"
        );
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
fn add_custom_game_cmd(
    state: State<'_, AppState>,
    title: String,
    exe_path: String,
) -> Result<String, String> {
    add_custom_game(&title, &exe_path).map_err(|e| e.to_string())?;
    let found = scan_installed_games();
    if let Ok(mut g) = state.games.lock() {
        *g = found;
    }
    Ok("Jogo adicionado à biblioteca.".to_string())
}

#[tauri::command]
fn open_folder_cmd(path: String) {
    if !path.trim().is_empty() {
        open_install_folder(&path);
    }
}

// ---------------------------------------------------------------------------
// Optimization Commands (100 Tweaks, Profiles, Exterminator, Cleaner, GPU, Snapshots)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct TweakDto {
    id: String,
    number: u16,
    name: String,
    summary: String,
    category: String,
    risk: String,
    state: String,
    applied: bool,
}

#[tauri::command]
fn list_tweaks(state: State<'_, AppState>) -> Vec<TweakDto> {
    all_tweaks()
        .into_iter()
        .map(|t| {
            let m = t.meta();
            let st = t.detect(&state.sys);
            TweakDto {
                id: m.id.to_string(),
                number: m.number,
                name: m.name.to_string(),
                summary: m.summary.to_string(),
                category: m.category.title().to_string(),
                risk: m.risk.label().to_string(),
                applied: matches!(st, gg_opt_core::TweakState::Applied),
                state: st.label().to_string(),
            }
        })
        .collect()
}

#[tauri::command]
fn apply_single_tweak(state: State<'_, AppState>, tweak_id: String) -> Result<String, String> {
    let tweaks = all_tweaks();
    let t: &Box<dyn Tweak> = tweaks
        .iter()
        .find(|x| x.meta().id == tweak_id)
        .ok_or_else(|| format!("Tweak '{tweak_id}' não encontrado."))?;
    let plan = t.plan_apply(&state.sys);
    let _ = SnapshotEngine::create_snapshot(&format!("tweak_{tweak_id}"), &plan);
    let results = SnapshotEngine::apply_plan(&plan);
    let ok = results.iter().filter(|r| r.success).count();
    let fail = results.len().saturating_sub(ok);
    if fail == 0 {
        Ok(format!("{} aplicado ({ok} item(ns)).", t.meta().name))
    } else {
        let first_err = results
            .iter()
            .find(|r| !r.success)
            .map(|r| r.message.clone())
            .unwrap_or_default();
        Err(format!("Parcial ({ok} OK, {fail} falhas): {first_err}"))
    }
}

#[tauri::command]
fn revert_single_tweak(state: State<'_, AppState>, tweak_id: String) -> Result<String, String> {
    let tweaks = all_tweaks();
    let t: &Box<dyn Tweak> = tweaks
        .iter()
        .find(|x| x.meta().id == tweak_id)
        .ok_or_else(|| format!("Tweak '{tweak_id}' não encontrado."))?;
    let plan = t.plan_revert(&state.sys);
    let results = SnapshotEngine::apply_plan(&plan);
    let ok = results.iter().filter(|r| r.success).count();
    let fail = results.len().saturating_sub(ok);
    if fail == 0 {
        Ok(format!("{} revertido ({ok} item(ns)).", t.meta().name))
    } else {
        let first_err = results
            .iter()
            .find(|r| !r.success)
            .map(|r| r.message.clone())
            .unwrap_or_default();
        Err(format!("Reversão parcial ({ok} OK, {fail} falhas): {first_err}"))
    }
}

#[tauri::command]
fn apply_profile_cmd(state: State<'_, AppState>, tier: String) -> Result<(), String> {
    let profile = ProfileTier::from_cli(&tier)
        .ok_or_else(|| format!("Perfil desconhecido: {tier}"))?;
    {
        let mut p = state
            .profile_progress
            .lock()
            .map_err(|_| "Lock indisponível".to_string())?;
        if p.running {
            return Err("Um perfil já está sendo aplicado.".to_string());
        }
        let total = tweaks_for_profile(profile).len();
        *p = ProfileProgress {
            running: true,
            tier: profile.label().to_string(),
            total,
            done: 0,
            current_name: "Criando snapshot de segurança...".to_string(),
            succeeded: 0,
            failed: 0,
            logs: Vec::new(),
        };
    }

    let progress = Arc::clone(&state.profile_progress);
    let sys = state.sys.clone();
    std::thread::spawn(move || {
        let tweaks = tweaks_for_profile(profile);
        let mut all_plan = Vec::new();
        for t in &tweaks {
            all_plan.extend(t.plan_apply(&sys));
        }
        let _ = SnapshotEngine::create_snapshot(&format!("profile_{}", profile.label()), &all_plan);
        for t in tweaks {
            let name = t.meta().name.to_string();
            if let Ok(mut p) = progress.lock() {
                p.current_name = name.clone();
            }
            let plan = t.plan_apply(&sys);
            let results = SnapshotEngine::apply_plan(&plan);
            let all_ok = results.iter().all(|r| r.success);
            let err_msg = results
                .iter()
                .find(|r| !r.success)
                .map(|r| r.message.clone())
                .unwrap_or_default();
            if let Ok(mut p) = progress.lock() {
                p.done += 1;
                if all_ok {
                    p.succeeded += 1;
                    p.logs.push(format!("[OK] {name}"));
                } else {
                    p.failed += 1;
                    p.logs.push(format!("[AVISO] {name}: {err_msg}"));
                }
            }
        }
        if let Ok(mut p) = progress.lock() {
            p.running = false;
            p.current_name = "Concluído".to_string();
        }
    });
    Ok(())
}

#[tauri::command]
fn get_profile_progress(state: State<'_, AppState>) -> ProfileProgress {
    state
        .profile_progress
        .lock()
        .map(|p| p.clone())
        .unwrap_or_default()
}

#[derive(Serialize)]
struct ExterminatorDto {
    exe: String,
    name: String,
    category: String,
    impact: String,
    blocked: bool,
}

#[tauri::command]
fn list_exterminator() -> Vec<ExterminatorDto> {
    bad_process_catalog()
        .into_iter()
        .map(|t| ExterminatorDto {
            blocked: is_ifeo_blocked(t.exe_name),
            exe: t.exe_name.to_string(),
            name: t.display_name.to_string(),
            category: t.category.to_string(),
            impact: t.description.to_string(),
        })
        .collect()
}

#[tauri::command]
fn toggle_exterminator_cmd(exe: String, block: bool) -> Result<bool, String> {
    if block {
        block_process_ifeo(&exe).map_err(|e| e.to_string())?;
    } else {
        unblock_process_ifeo(&exe).map_err(|e| e.to_string())?;
    }
    Ok(is_ifeo_blocked(&exe))
}

#[derive(Serialize)]
struct CleanerItemDto {
    key: String,
    label: String,
    files: u64,
    bytes: u64,
}

#[tauri::command]
fn scan_cleaner_cmd() -> Vec<CleanerItemDto> {
    scan_junk_categories()
        .into_iter()
        .map(|s| CleanerItemDto {
            key: s.id,
            label: s.name,
            files: s.file_count as u64,
            bytes: s.size_bytes,
        })
        .collect()
}

#[tauri::command]
fn run_cleaner_cmd() -> serde_json::Value {
    let ids: Vec<String> = scan_junk_categories().into_iter().map(|c| c.id).collect();
    let res = clean_junk_categories(&ids);
    serde_json::json!({
        "deleted_files": res.deleted_files,
        "freed_bytes": res.freed_bytes,
        "errors": res.skipped_locked,
    })
}

#[tauri::command]
fn get_gpu_info(state: State<'_, AppState>) -> serde_json::Value {
    let cap = state.gpu_caps.first();
    let tele = cap.and_then(|c| state.gpu_engine.poll_telemetry(c.index));
    serde_json::json!({
        "available": cap.is_some(),
        "name": cap.map(|c| c.name.clone()).unwrap_or_else(|| state.sys.gpu_vendor.label().to_string()),
        "vendor": cap.map(|c| c.backend.label().to_string()).unwrap_or_else(|| state.sys.gpu_vendor.label().to_string()),
        "min_core": cap.map(|c| c.core_offset_min_mhz).unwrap_or(-200),
        "max_core": cap.map(|c| c.core_offset_max_mhz).unwrap_or(250),
        "min_mem": cap.map(|c| c.mem_offset_min_mhz).unwrap_or(-500),
        "max_mem": cap.map(|c| c.mem_offset_max_mhz).unwrap_or(1000),
        "temp_c": tele.as_ref().map(|t| t.temp_c).unwrap_or(0),
        "load_pct": tele.as_ref().map(|t| t.gpu_load_pct).unwrap_or(0),
        "clock_mhz": tele.as_ref().map(|t| t.core_clock_mhz).unwrap_or(0),
        "fan_pct": tele.as_ref().map(|t| t.fan_pct).unwrap_or(0),
        "power_w": tele.as_ref().map(|t| t.power_w).unwrap_or(0.0),
    })
}

#[tauri::command]
fn apply_gpu_oc_cmd(
    state: State<'_, AppState>,
    core_mhz: i32,
    mem_mhz: i32,
    power_pct: u32,
    fan_pct: u32,
) -> Result<String, String> {
    let idx = state.gpu_caps.first().map(|c| c.index).unwrap_or(0);
    let mut prof = GpuOcProfile::stock();
    prof.core_offset_mhz = core_mhz;
    prof.mem_offset_mhz = mem_mhz;
    prof.power_limit_pct = power_pct;
    if fan_pct > 0 {
        prof.fan_curve.mode = FanControlMode::FixedManual;
        prof.fan_curve.fixed_pct = fan_pct;
    }
    state
        .gpu_engine
        .apply_profile(idx, &prof)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn reset_gpu_oc_cmd(state: State<'_, AppState>) -> Result<String, String> {
    let idx = state.gpu_caps.first().map(|c| c.index).unwrap_or(0);
    state.gpu_engine.reset_stock(idx).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_snapshots_cmd() -> Vec<serde_json::Value> {
    SnapshotEngine::list_snapshots()
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "id": s.id,
                "label": s.name,
                "created_at": format!("Snapshot #{}", s.created_unix_secs),
                "items": s.entry_count,
            })
        })
        .collect()
}

#[tauri::command]
fn create_restore_point_cmd() -> Result<String, String> {
    create_restore_point("GG-OPT Restore Point").map_err(|e| e.to_string())?;
    Ok("Ponto de restauração do Windows criado com sucesso.".to_string())
}

// ---------------------------------------------------------------------------
// Speake Commands (Cloud Voice & Chat)
// ---------------------------------------------------------------------------

#[tauri::command]
fn speake_snapshot_cmd(state: State<'_, AppState>) -> serde_json::Value {
    let s = state.speake.snapshot();
    let call_json = match &s.call_state {
        CallState::Idle => serde_json::json!({ "kind": "idle" }),
        CallState::OutgoingRing { friend_id, .. } => {
            serde_json::json!({ "kind": "outgoing", "friend_id": friend_id })
        }
        CallState::IncomingRing {
            friend_id,
            friend_name,
            from_tag,
            ..
        } => serde_json::json!({
            "kind": "incoming",
            "friend_id": friend_id,
            "friend_name": friend_name,
            "from_tag": from_tag,
        }),
        CallState::Active {
            friend_id,
            friend_name,
            peer_tag,
            started_at,
            ..
        } => serde_json::json!({
            "kind": "active",
            "friend_id": friend_id,
            "friend_name": friend_name,
            "peer_tag": peer_tag,
            "elapsed_secs": started_at.elapsed().as_secs(),
        }),
    };
    let friends: Vec<serde_json::Value> = s
        .friends
        .iter()
        .map(|f| {
            serde_json::json!({
                "id": f.id,
                "name": f.name,
                "tag": f.tag,
                "online": f.online,
                "unread": f.unread,
                "volume_pct": f.volume_pct,
                "messages": f.messages,
            })
        })
        .collect();
    let inputs: Vec<serde_json::Value> = s
        .input_devices
        .iter()
        .map(|d| serde_json::json!({ "id": d.id, "name": d.name }))
        .collect();
    let outputs: Vec<serde_json::Value> = s
        .output_devices
        .iter()
        .map(|d| serde_json::json!({ "id": d.id, "name": d.name }))
        .collect();

    serde_json::json!({
        "display_name": s.display_name,
        "user_tag": s.user_tag,
        "connected": s.supabase_connected,
        "latency_ms": s.turn_latency_ms.or(s.supabase_latency_ms),
        "turn_ready": s.turn_ready,
        "turn_status": s.turn_status,
        "friends": friends,
        "requests": s.friend_requests,
        "call": call_json,
        "muted": s.voice_cfg.muted,
        "deafened": s.voice_cfg.deafened,
        "mic_test_active": s.mic_test_active,
        "local_mic_db": s.local_mic_db,
        "local_speaking": s.local_speaking,
        "remote_speaking": s.remote_speaking,
        "vad_threshold_db": s.voice_cfg.vad_threshold_db,
        "noise_suppression": format!("{:?}", s.voice_cfg.noise_suppression),
        "input_device_id": s.voice_cfg.input_device_id,
        "output_device_id": s.voice_cfg.output_device_id,
        "input_devices": inputs,
        "output_devices": outputs,
    })
}

#[tauri::command]
fn speake_set_name_cmd(state: State<'_, AppState>, name: String) {
    state.speake.set_display_name(&name);
}

#[tauri::command]
fn speake_add_friend_cmd(
    state: State<'_, AppState>,
    name: String,
    tag: String,
) -> Result<String, String> {
    state.speake.add_friend(&name, &tag)
}

#[tauri::command]
fn speake_accept_request_cmd(state: State<'_, AppState>, tag: String) {
    let _ = state.speake.accept_friend_request(&tag);
}

#[tauri::command]
fn speake_decline_request_cmd(state: State<'_, AppState>, tag: String) {
    state.speake.decline_friend_request(&tag);
}

#[tauri::command]
fn speake_remove_friend_cmd(state: State<'_, AppState>, friend_id: String) {
    state.speake.remove_friend(&friend_id);
}

#[tauri::command]
fn speake_send_chat_cmd(state: State<'_, AppState>, friend_id: String, text: String) {
    state.speake.send_chat(&friend_id, &text);
}

#[tauri::command]
fn speake_send_media_cmd(
    state: State<'_, AppState>,
    friend_id: String,
    kind: String,
    mime: String,
    data_b64: String,
    caption: Option<String>,
    duration_s: Option<f32>,
) -> Result<(), String> {
    let k = kind.trim().to_ascii_lowercase();
    if k != "image" && k != "audio" {
        return Err("Tipo de mídia não suportado (use 'image' ou 'audio').".to_string());
    }
    if data_b64.is_empty() {
        return Err("Arquivo de mídia vazio.".to_string());
    }
    if data_b64.len() > 2_400_000 {
        return Err("Mídia muito grande (limite ~1.8 MB após compressão).".to_string());
    }
    let payload = serde_json::json!({
        "__gg_media": k,
        "mime": mime.trim(),
        "data": data_b64,
        "caption": caption.unwrap_or_default().trim(),
        "duration_s": duration_s.unwrap_or(0.0),
    })
    .to_string();
    state.speake.send_chat(&friend_id, &payload);
    Ok(())
}

#[tauri::command]
fn speake_start_call_cmd(state: State<'_, AppState>, friend_id: String) {
    state.speake.start_call(&friend_id);
}

#[tauri::command]
fn speake_accept_call_cmd(state: State<'_, AppState>) {
    state.speake.accept_call();
}

#[tauri::command]
fn speake_hangup_cmd(state: State<'_, AppState>) {
    state.speake.hangup_call();
}

#[tauri::command]
fn speake_toggle_mute_cmd(state: State<'_, AppState>) {
    state.speake.update_voice_cfg(|c| c.muted = !c.muted);
}

#[tauri::command]
fn speake_toggle_deafen_cmd(state: State<'_, AppState>) {
    state.speake.update_voice_cfg(|c| c.deafened = !c.deafened);
}

#[tauri::command]
fn speake_toggle_mic_test_cmd(state: State<'_, AppState>) {
    state.speake.toggle_mic_test();
}

#[tauri::command]
fn speake_set_voice_cfg_cmd(
    state: State<'_, AppState>,
    noise: String,
    vad_db: f32,
    input_id: Option<u32>,
    output_id: Option<u32>,
) {
    let ns = match noise.as_str() {
        "Off" => NoiseSuppressionLevel::Off,
        "Low" => NoiseSuppressionLevel::Low,
        "High" => NoiseSuppressionLevel::High,
        _ => NoiseSuppressionLevel::Medium,
    };
    state.speake.update_voice_cfg(|c| {
        c.noise_suppression = ns;
        c.vad_threshold_db = vad_db.clamp(-65.0, -15.0);
        c.input_device_id = input_id;
        c.output_device_id = output_id;
    });
}

// ---------------------------------------------------------------------------
// Shield Commands (Antivirus & Quarantine)
// ---------------------------------------------------------------------------

#[tauri::command]
fn shield_snapshot_cmd(state: State<'_, AppState>) -> serde_json::Value {
    let s = state.shield.snapshot();
    serde_json::json!({
        "config": s.config,
        "watcher_active": s.watcher_active,
        "honeypot_armed": s.honeypot_armed,
        "scan": {
            "running": s.scan_progress.running,
            "files_scanned": s.scan_progress.files_scanned,
            "files_total_est": s.scan_progress.files_total_est,
            "threats_found": s.scan_progress.threats_found,
            "suspicious_found": s.scan_progress.suspicious_found,
            "current_path": s.scan_progress.current_path,
            "summary": s.scan_progress.last_completed_summary,
        },
        "findings": s.findings,
        "quarantine": s.quarantine,
        "alerts": s.alerts,
        "status_log": s.status_log,
    })
}

#[tauri::command]
fn shield_start_scan_cmd(state: State<'_, AppState>, mode: String, custom_path: Option<String>) {
    let m = match mode.as_str() {
        "full" => ScanMode::Full,
        "custom" => ScanMode::CustomPath,
        "memory" => ScanMode::MemoryAndNet,
        _ => ScanMode::Quick,
    };
    let pb = custom_path
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    state.shield.start_scan(m, pb);
}

#[tauri::command]
fn shield_cancel_scan_cmd(state: State<'_, AppState>) {
    state.shield.cancel_scan();
}

#[tauri::command]
fn shield_toggle_realtime_cmd(state: State<'_, AppState>, enabled: bool) {
    state.shield.update_config(|c| c.realtime_enabled = enabled);
}

#[tauri::command]
fn shield_toggle_honeypot_cmd(state: State<'_, AppState>, enabled: bool) {
    state
        .shield
        .update_config(|c| c.ransomware_honeypot_enabled = enabled);
}

#[tauri::command]
fn shield_toggle_c2_cmd(state: State<'_, AppState>, enabled: bool) -> Result<String, String> {
    state.shield.toggle_c2_hosts_shield(enabled)?;
    Ok(if enabled {
        "Bloqueio de hosts C2 ativado.".to_string()
    } else {
        "Bloqueio de hosts C2 desativado.".to_string()
    })
}

#[tauri::command]
fn shield_quarantine_cmd(state: State<'_, AppState>, finding_id: String) -> Result<String, String> {
    state
        .shield
        .quarantine_threat(&finding_id)
        .map(|e| format!("Quarentenado: {}", e.original_path))
}

#[tauri::command]
fn shield_restore_quarantine_cmd(
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<String, String> {
    state
        .shield
        .restore_from_quarantine(&entry_id)
        .map(|p| format!("Restaurado: {}", p.display()))
}

#[tauri::command]
fn shield_shred_quarantine_cmd(
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<String, String> {
    state
        .shield
        .shred_quarantine(&entry_id)
        .map(|_| "Arquivo destruído com segurança.".to_string())
}

// ---------------------------------------------------------------------------
// Green Games Commands (Catalog + Embedded BitTorrent Engine)
// ---------------------------------------------------------------------------

#[tauri::command]
fn green_snapshot_cmd(state: State<'_, AppState>) -> serde_json::Value {
    let s = state.green_games.snapshot();
    let downloads: HashMap<String, serde_json::Value> = s
        .downloads
        .into_iter()
        .map(|(k, d)| {
            let (st_key, err) = match d.state {
                DownloadState::Idle => ("idle", None),
                DownloadState::FetchingMetadata => ("fetching", None),
                DownloadState::Downloading => ("downloading", None),
                DownloadState::Paused => ("paused", None),
                DownloadState::Completed => ("completed", None),
                DownloadState::Error(e) => ("error", Some(e)),
            };
            (
                k,
                serde_json::json!({
                    "game_id": d.game_id,
                    "title": d.title,
                    "state": st_key,
                    "error": err,
                    "progress_bytes": d.progress_bytes,
                    "total_bytes": d.total_bytes,
                    "progress_pct": d.progress_pct,
                    "download_speed_bps": d.download_speed_bps,
                    "upload_speed_bps": d.upload_speed_bps,
                    "peers_live": d.peers_live,
                    "peers_seen": d.peers_seen,
                    "eta_secs": d.eta_secs,
                    "output_dir": d.output_dir,
                }),
            )
        })
        .collect();
    serde_json::json!({
        "catalog_version": state.green_games.catalog_version(),
        "games": s.games,
        "installed": s.installed,
        "downloads": downloads,
        "download_dir": s.download_dir,
        "last_sync_status": s.last_sync_status,
        "syncing": s.syncing,
        "achievements_summary": state.green_games.achievements_summary(),
    })
}

/// Lightweight status polling command that omits the full `games` array.
#[tauri::command]
fn green_status_cmd(state: State<'_, AppState>) -> serde_json::Value {
    let s = state.green_games.status_snapshot();
    let downloads: HashMap<String, serde_json::Value> = s
        .downloads
        .into_iter()
        .map(|(k, d)| {
            let (st_key, err) = match d.state {
                DownloadState::Idle => ("idle", None),
                DownloadState::FetchingMetadata => ("fetching", None),
                DownloadState::Downloading => ("downloading", None),
                DownloadState::Paused => ("paused", None),
                DownloadState::Completed => ("completed", None),
                DownloadState::Error(e) => ("error", Some(e)),
            };
            (
                k,
                serde_json::json!({
                    "game_id": d.game_id,
                    "title": d.title,
                    "state": st_key,
                    "error": err,
                    "progress_bytes": d.progress_bytes,
                    "total_bytes": d.total_bytes,
                    "progress_pct": d.progress_pct,
                    "download_speed_bps": d.download_speed_bps,
                    "upload_speed_bps": d.upload_speed_bps,
                    "peers_live": d.peers_live,
                    "peers_seen": d.peers_seen,
                    "eta_secs": d.eta_secs,
                    "output_dir": d.output_dir,
                }),
            )
        })
        .collect();
    serde_json::json!({
        "catalog_version": s.catalog_version,
        "games_count": s.games_count,
        "installed": s.installed,
        "downloads": downloads,
        "download_dir": s.download_dir,
        "last_sync_status": s.last_sync_status,
        "syncing": s.syncing,
        "achievements_summary": state.green_games.achievements_summary(),
    })
}

#[tauri::command]
fn green_sync_cloud_cmd(state: State<'_, AppState>) {
    state.green_games.sync_from_cloud();
}

#[tauri::command]
fn green_set_download_dir_cmd(state: State<'_, AppState>, dir: String) {
    state.green_games.set_download_dir(&dir);
}

#[tauri::command]
fn green_start_download_cmd(state: State<'_, AppState>, game_id: String) {
    state.green_games.start_download(&game_id);
}

#[tauri::command]
fn green_start_download_to_cmd(
    state: State<'_, AppState>,
    game_id: String,
    download_dir: Option<String>,
    mode: Option<String>,
) {
    state
        .green_games
        .start_download_with_mode(&game_id, download_dir.as_deref(), mode.as_deref());
}

#[tauri::command]
async fn green_inspect_magnet_cmd(
    state: State<'_, AppState>,
    game_id: String,
) -> Result<serde_json::Value, String> {
    let res = state.green_games.inspect_magnet_size_async(&game_id).await;
    serde_json::to_value(res).map_err(|e| e.to_string())
}

#[tauri::command]
fn green_set_exe_cmd(
    state: State<'_, AppState>,
    game_id: String,
    exe_path: String,
) -> Result<(), String> {
    state.green_games.set_installed_exe(&game_id, &exe_path)
}

#[tauri::command]
fn green_pause_download_cmd(state: State<'_, AppState>, game_id: String) {
    state.green_games.pause_download(&game_id);
}

#[tauri::command]
fn green_resume_download_cmd(state: State<'_, AppState>, game_id: String) {
    state.green_games.resume_download(&game_id);
}

#[tauri::command]
fn green_cancel_download_cmd(
    state: State<'_, AppState>,
    game_id: String,
    delete_files: bool,
) {
    state.green_games.cancel_download(&game_id, delete_files);
}

#[tauri::command]
fn green_launch_cmd(state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    let snap = state.green_games.snapshot();
    let title = snap
        .games
        .iter()
        .find(|g| g.id == game_id)
        .map(|g| g.title.clone())
        .unwrap_or_else(|| game_id.clone());
    let exe_name = snap
        .installed
        .get(&game_id)
        .and_then(|i| i.exe_path.as_deref())
        .and_then(|p| std::path::Path::new(p).file_name())
        .map(|n| n.to_string_lossy().into_owned());
    state.green_games.launch_installed(&game_id)?;
    state.profile.record_launch(
        &format!("green:{game_id}"),
        &title,
        "Green Games",
        exe_name.as_deref(),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// User Profile & Playtime Commands (v8.4.0)
// ---------------------------------------------------------------------------

#[tauri::command]
fn profile_get_cmd(state: State<'_, AppState>) -> serde_json::Value {
    let prof = state.profile.snapshot();
    let sp = state.speake.snapshot();
    let ach_summary = state.green_games.achievements_summary();

    let mut ach_unlocked_total = 0usize;
    let mut ach_total_all = 0usize;
    for &(u, t) in ach_summary.values() {
        ach_unlocked_total += u;
        ach_total_all += t;
    }

    let mut played: Vec<_> = prof.playtime.values().cloned().collect();
    played.sort_by(|a, b| {
        b.last_played_unix
            .cmp(&a.last_played_unix)
            .then_with(|| b.playtime_secs.cmp(&a.playtime_secs))
    });
    let total_playtime_secs: u64 = played.iter().map(|p| p.playtime_secs).sum();
    let games_played_count = played.len();
    let library_count = state.games.lock().map(|g| g.len()).unwrap_or(0)
        + state.green_games.installed_count();
    let (level, xp_in_level, xp_needed) =
        compute_gamer_level(total_playtime_secs, ach_unlocked_total);

    let recent_games: Vec<serde_json::Value> = played
        .into_iter()
        .take(12)
        .map(|gp| {
            let green_key = gp.game_id.strip_prefix("green:").unwrap_or(&gp.game_id);
            let slug_title = gg_opt_greengames::slugify_id(&gp.title);
            let (au, at) = ach_summary
                .get(green_key)
                .or_else(|| ach_summary.get(&slug_title))
                .copied()
                .unwrap_or((0, 0));
            serde_json::json!({
                "game_id": gp.game_id,
                "title": gp.title,
                "platform": gp.platform,
                "playtime_secs": gp.playtime_secs,
                "playtime_label": format_playtime(gp.playtime_secs),
                "last_played_unix": gp.last_played_unix,
                "sessions": gp.sessions,
                "ach_unlocked": au,
                "ach_total": at,
            })
        })
        .collect();

    serde_json::json!({
        "account_created": prof.account_created,
        "display_name": prof.display_name,
        "handle": prof.handle,
        "user_tag": sp.user_tag,
        "bio": prof.bio,
        "avatar_data_url": prof.avatar_data_url,
        "banner_theme": prof.banner_theme,
        "created_unix": prof.created_unix,
        "level": level,
        "xp_in_level": xp_in_level,
        "xp_needed": xp_needed,
        "total_playtime_secs": total_playtime_secs,
        "total_playtime_label": if total_playtime_secs > 0 { format_playtime(total_playtime_secs) } else { "0h".to_string() },
        "games_played_count": games_played_count,
        "library_count": library_count,
        "ach_unlocked_total": ach_unlocked_total,
        "ach_total_all": ach_total_all,
        "recent_games": recent_games,
    })
}

#[tauri::command]
fn profile_save_cmd(
    state: State<'_, AppState>,
    display_name: String,
    handle: String,
    bio: String,
    avatar_data_url: Option<String>,
    banner_theme: String,
) -> Result<serde_json::Value, String> {
    let updated = state.profile.update_profile(
        &display_name,
        &handle,
        &bio,
        avatar_data_url.as_deref(),
        &banner_theme,
    )?;
    state.speake.set_display_name(&updated.display_name);
    if state.cloud.is_signed_in() {
        let cl = state.cloud.clone();
        let tag = state.speake.snapshot().user_tag;
        let prof_clone = updated.clone();
        std::thread::spawn(move || {
            let _ = cl.push_profile(&prof_clone, &tag);
        });
    }
    Ok(profile_get_cmd(state))
}

// ---------------------------------------------------------------------------
// Supabase Auth & Full Two-Way Cloud Sync Commands (v8.5.0)
// ---------------------------------------------------------------------------

fn perform_full_cloud_sync(state: &AppState) -> Result<String, String> {
    if !state.cloud.is_signed_in() {
        return Err("Faça login para sincronizar sua conta na nuvem.".to_string());
    }
    let tag = state.speake.snapshot().user_tag;

    // 1. Pull cloud -> merge into local
    if let Ok(Some(row)) = state.cloud.pull_profile() {
        if let Ok(mut p) = state.profile.clone_arc().lock() {
            p.account_created = true;
            if !row.display_name.is_empty() { p.display_name = row.display_name.clone(); }
            if !row.handle.is_empty() { p.handle = row.handle; }
            if !row.bio.is_empty() { p.bio = row.bio; }
            if !row.avatar_data_url.is_empty() { p.avatar_data_url = row.avatar_data_url; }
            if !row.banner_theme.is_empty() { p.banner_theme = row.banner_theme; }
            p.save();
            state.speake.set_display_name(&p.display_name);
        }
    }
    if let Ok(cloud_pt) = state.cloud.pull_playtime() {
        if let Ok(mut p) = state.profile.clone_arc().lock() {
            if merge_playtime_maps(&mut p.playtime, cloud_pt) {
                p.save();
            }
        }
    }
    if let Ok(cloud_ach) = state.cloud.pull_achievements() {
        let _ = state.green_games.merge_cloud_achievements(cloud_ach);
    }
    if let Ok(cloud_favs) = state.cloud.pull_favorites() {
        if let Ok(mut f) = state.favorites.lock() {
            let before = f.len();
            for gid in cloud_favs { f.insert(gid); }
            if f.len() != before { save_favorites(&f); }
        }
    }

    // 2. Push merged local -> cloud
    let prof_snap = state.profile.snapshot();
    state.cloud.push_profile(&prof_snap, &tag)?;
    let pt_items: Vec<_> = prof_snap.playtime.values().cloned().collect();
    let _ = state.cloud.push_playtime_batch(&pt_items);
    let ach_items = state.green_games.export_unlocked_achievements();
    let _ = state.cloud.push_achievements_batch(&ach_items);
    if let Ok(favs) = state.favorites.lock() {
        let _ = state.cloud.push_favorites_batch(&favs);
    }

    Ok("Sincronização na nuvem concluída!".to_string())
}

#[tauri::command]
fn auth_status_cmd(state: State<'_, AppState>) -> serde_json::Value {
    serde_json::to_value(state.cloud.status()).unwrap_or(serde_json::Value::Null)
}

#[tauri::command]
async fn auth_sign_up_cmd(
    state: State<'_, AppState>,
    email: String,
    password: String,
    display_name: String,
    handle: String,
) -> Result<serde_json::Value, String> {
    let cl = state.cloud.clone();
    let dn = display_name.clone();
    let (sess_opt, msg) = tauri::async_runtime::spawn_blocking(move || cl.sign_up(&email, &password, &dn))
        .await
        .map_err(|e| format!("Erro interno: {e}"))??;

    let _ = state.profile.update_profile(&display_name, &handle, "", None, "violet");
    state.speake.set_display_name(&display_name);

    if sess_opt.is_some() {
        let _ = perform_full_cloud_sync(&state);
    }
    Ok(serde_json::json!({
        "signed_in": sess_opt.is_some(),
        "message": msg,
        "auth": state.cloud.status(),
        "profile": profile_get_cmd(state),
    }))
}

#[tauri::command]
async fn auth_sign_in_cmd(
    state: State<'_, AppState>,
    email: String,
    password: String,
) -> Result<serde_json::Value, String> {
    let cl = state.cloud.clone();
    tauri::async_runtime::spawn_blocking(move || cl.sign_in(&email, &password))
        .await
        .map_err(|e| format!("Erro interno: {e}"))??;

    let sync_msg = perform_full_cloud_sync(&state)
        .unwrap_or_else(|e| format!("Logado, mas o sync falhou: {e}"));
    Ok(serde_json::json!({
        "signed_in": true,
        "message": sync_msg,
        "auth": state.cloud.status(),
        "profile": profile_get_cmd(state),
    }))
}

#[tauri::command]
fn auth_sign_out_cmd(state: State<'_, AppState>) -> serde_json::Value {
    state.cloud.sign_out();
    serde_json::to_value(state.cloud.status()).unwrap_or(serde_json::Value::Null)
}

#[tauri::command]
fn cloud_sync_now_cmd(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let msg = perform_full_cloud_sync(&state)?;
    Ok(serde_json::json!({
        "message": msg,
        "auth": state.cloud.status(),
        "profile": profile_get_cmd(state),
    }))
}

#[tauri::command]
fn green_open_folder_cmd(state: State<'_, AppState>, game_id: String) {
    state.green_games.open_game_folder(&game_id);
}

#[tauri::command]
fn green_uninstall_cmd(state: State<'_, AppState>, game_id: String) {
    state.green_games.uninstall_game(&game_id);
}

#[tauri::command]
fn green_get_cover_cmd(
    state: State<'_, AppState>,
    game_id: String,
    title: String,
    cover_url: String,
) -> Option<String> {
    state
        .green_games
        .ensure_cover_path(&game_id, &title, &cover_url)
        .and_then(|p| file_to_data_uri(&p))
}

#[tauri::command]
fn green_get_achievements_cmd(
    state: State<'_, AppState>,
    game_id: String,
    title: String,
) -> serde_json::Value {
    let snap = state.green_games.achievements_for_game(&game_id, &title);
    serde_json::to_value(snap).unwrap_or(serde_json::Value::Null)
}

#[tauri::command]
fn green_sync_achievements_cmd(
    state: State<'_, AppState>,
    game_id: String,
    title: String,
) -> usize {
    state.green_games.sync_achievements_now(&game_id, &title)
}

#[tauri::command]
fn green_poll_achievement_toasts_cmd(state: State<'_, AppState>) -> serde_json::Value {
    let list = state.green_games.drain_achievement_toasts();
    serde_json::to_value(list).unwrap_or_else(|_| serde_json::json!([]))
}

// ---------------------------------------------------------------------------
// Tauri Runner Entrypoint
// ---------------------------------------------------------------------------

pub fn run_tauri_app() -> Result<(), String> {
    let app_state = AppState::new();

    tauri::Builder::default()
        .manage(app_state)
        .setup(|app| {
            // Set official README hexagonal logo on main window
            if let Ok(icon) = Image::from_bytes(TRAY_ICON_PNG) {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_icon(icon.clone());
                }
                let show_i = MenuItem::with_id(app, "show", "Abrir GG-OPT", true, None::<&str>)?;
                let overlay_i = MenuItem::with_id(
                    app,
                    "toggle_overlay",
                    "Overlay FPS (Alt+F9)",
                    true,
                    None::<&str>,
                )?;
                let quit_i = MenuItem::with_id(app, "quit", "Sair do GG-OPT", true, None::<&str>)?;
                let menu = Menu::with_items(app, &[&show_i, &overlay_i, &quit_i])?;
                let _tray = TrayIconBuilder::new()
                    .icon(icon)
                    .tooltip("GG-OPT — Performance & Gaming Suite")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "show" => {
                            let st: State<'_, AppState> = app.state();
                            sync_background_activity(&st, true);
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.unminimize();
                                let _ = w.set_focus();
                            }
                        }
                        "toggle_overlay" => {
                            let st: State<'_, AppState> = app.state();
                            let _ = st.overlay.toggle();
                        }
                        "quit" => {
                            let st: State<'_, AppState> = app.state();
                            st.speake.hangup_and_flush();
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            let st: State<'_, AppState> = app.state();
                            sync_background_activity(&st, true);
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.unminimize();
                                let _ = w.set_focus();
                            }
                        }
                    })
                    .build(app)?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let st: State<'_, AppState> = window.state();
                sync_background_activity(&st, false);
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_system_overview,
            toggle_overlay_cmd,
            set_overlay_enabled_cmd,
            set_ui_visible_cmd,
            toggle_game_boost,
            check_update_cmd,
            apply_update_cmd,
            open_external_url_cmd,
            window_hide_to_tray,
            quit_app_cmd,
            get_games,
            rescan_games,
            get_game_cover,
            toggle_favorite,
            launch_game_boost,
            set_game_exe_cmd,
            delete_game_folder_cmd,
            list_drives_cmd,
            check_path_space_cmd,
            pick_exe_file_cmd,
            pick_folder_cmd,
            add_custom_game_cmd,
            open_folder_cmd,
            list_tweaks,
            apply_single_tweak,
            revert_single_tweak,
            apply_profile_cmd,
            get_profile_progress,
            list_exterminator,
            toggle_exterminator_cmd,
            scan_cleaner_cmd,
            run_cleaner_cmd,
            get_gpu_info,
            apply_gpu_oc_cmd,
            reset_gpu_oc_cmd,
            list_snapshots_cmd,
            create_restore_point_cmd,
            speake_snapshot_cmd,
            speake_set_name_cmd,
            speake_add_friend_cmd,
            speake_accept_request_cmd,
            speake_decline_request_cmd,
            speake_remove_friend_cmd,
            speake_send_chat_cmd,
            speake_send_media_cmd,
            speake_start_call_cmd,
            speake_accept_call_cmd,
            speake_hangup_cmd,
            speake_toggle_mute_cmd,
            speake_toggle_deafen_cmd,
            speake_toggle_mic_test_cmd,
            speake_set_voice_cfg_cmd,
            shield_snapshot_cmd,
            shield_start_scan_cmd,
            shield_cancel_scan_cmd,
            shield_toggle_realtime_cmd,
            shield_toggle_honeypot_cmd,
            shield_toggle_c2_cmd,
            shield_quarantine_cmd,
            shield_restore_quarantine_cmd,
            shield_shred_quarantine_cmd,
            green_snapshot_cmd,
            green_status_cmd,
            green_sync_cloud_cmd,
            green_set_download_dir_cmd,
            green_start_download_cmd,
            green_start_download_to_cmd,
            green_inspect_magnet_cmd,
            green_set_exe_cmd,
            green_pause_download_cmd,
            green_resume_download_cmd,
            green_cancel_download_cmd,
            green_launch_cmd,
            green_open_folder_cmd,
            green_uninstall_cmd,
            green_get_cover_cmd,
            green_get_achievements_cmd,
            green_sync_achievements_cmd,
            green_poll_achievement_toasts_cmd,
            profile_get_cmd,
            profile_save_cmd,
            auth_status_cmd,
            auth_sign_up_cmd,
            auth_sign_in_cmd,
            auth_sign_out_cmd,
            cloud_sync_now_cmd,
        ])
        .run(tauri::generate_context!())
        .map_err(|e| e.to_string())
}
