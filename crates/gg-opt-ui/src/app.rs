use crate::green_games::{render_green_games_workspace, GreenGamesUiState};
use crate::icons::IconKind;
use crate::overlay::{close_mangohud_viewport, show_mangohud_viewport, OverlayConfig};
use crate::panels::risk_color;
use crate::shield::{render_shield_workspace, ShieldUiState};
use crate::speake::{render_speake_workspace, SpeakeUiState};
use crate::theme::{
    ACCENT_PRIMARY, BG_CANVAS, BG_SIDEBAR, BG_SURFACE, BG_SURFACE_ALT, BG_TITLEBAR,
    BORDER_HAIRLINE, BORDER_STRONG, STATUS_DANGER, STATUS_OK, STATUS_WARN, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::{
    badge, card, card_accent, danger_button, diff_highlight_row, glow_area_chart,
    glow_radial_gauge, hero_header, inset_box, modal_scrim, pill_toggle, primary_button, score_bar,
    segmented_bar, sidebar_group_label, sidebar_nav_item, steam_mode_titlebar, subtle_button,
    TitlebarUpdateVisual,
};
use egui::{Align, Color32, Layout, Margin, RichText, Rounding, ScrollArea, Stroke, Ui, Vec2};
use gg_opt_core::{
    ApplyResult, DiffItem, ProfileTier, RiskLevel, SnapshotEngine, SnapshotSummary, Tweak,
    TweakCategory, TweakState,
};
use gg_opt_greengames::{DownloadState, GreenGamesService};
use gg_opt_sysinfo::{detect_system_context, SystemContext};
use gg_opt_telemetry::TelemetryService;
use gg_opt_tweaks::m4_network::DnsBenchmarkEntry;
use gg_opt_tweaks::{all_tweaks, tweaks_for_profile};
use gg_opt_shield::ShieldService;
use gg_opt_win32::cleaner::{CleanResult, JunkCategory};
use gg_opt_win32::ddcci::PhysicalMonitorControl;
use gg_opt_win32::display_edid::{
    clear_edid_override, hot_restart_gpu_driver, read_active_monitors_edid, MonitorInfo,
};
use gg_opt_win32::exterminator::{bad_process_catalog, is_ifeo_blocked, BadProcessTarget};
use gg_opt_win32::fps_tracker::{
    foreground_any_app_pid, foreground_window_game_with_pid, is_screen_capture_or_lock_foreground,
    poll_hotkey_edge, FpsTrackerService,
};
use gg_opt_win32::game_scanner::{scan_installed_games, DetectedGame, GamePlatform};
use gg_opt_win32::gpu_tuner::{
    FanControlMode, GpuCapabilities, GpuOcProfile, GpuProfilesStore, GpuTunerEngine,
};
use gg_opt_win32::managers::{AppxItem, ServiceItem, StartupItem};
use gg_opt_win32::memory_timer::{
    measure_sleep_jitter, purge_memory_list, MemoryCleanCommand, SleepBenchmarkResult,
};
use gg_opt_win32::pci_msi::PciDeviceMsiInfo;
use gg_opt_win32::process::{
    kill_explorer, launch_explorer, list_processes_detailed, DetailedProcess,
};
use gg_opt_win32::restore::create_restore_point;
use gg_opt_win32::speake::{CallState, SpeakeService};
use gg_opt_win32::tray::{SystemTrayService, TrayAction};
use gg_opt_win32::updater::{
    check_github_update, download_and_apply_update, open_url_in_browser, UpdateCheckResult,
    GITHUB_REPO_URL, LOCAL_GIT_SHA, LOCAL_VERSION,
};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Optimization,
    Gaming,
    Speake,
    Shield,
    GreenGames,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamingSubTab {
    Library,
    Overlay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Exterminator,
    DeepRegedit,
    Processes,
    Cleaner,
    Managers,
    GpuTuner,
    DisplayOc,
    PciNetwork,
    Catalog,
    Snapshots,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerSubTab {
    Appx,
    Services,
    Startup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcSortBy {
    RamDesc,
    ThreadsDesc,
    NameAsc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskFilter {
    All,
    Safe,
    Advanced,
    Extreme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcCalcMode {
    CvtRb2,
    QftLvt,
}

pub struct PendingModal {
    pub title: String,
    pub is_revert: bool,
    pub items: Vec<DiffItem>,
    pub create_restore_point: bool,
}

pub struct MonitorWatchdog {
    pub device_params_path: String,
    pub expires_at: Instant,
}

pub struct GpuWatchdog {
    pub gpu_idx: u32,
    pub expires_at: Instant,
    pub previous_profile: GpuOcProfile,
}

pub struct GpuStabilityState {
    pub started_at: Instant,
    pub duration_secs: u64,
    pub min_clock: u32,
    pub max_clock: u32,
    pub max_temp: u32,
    pub throttle_events: u32,
    pub finished: bool,
}

pub enum ApplyEvent {
    Stage(String),
    MetaResult(ApplyResult),
    ItemDone {
        completed: usize,
        total: usize,
        result: ApplyResult,
    },
    Finished,
}

pub struct ExecutionState {
    pub title: String,
    pub total: usize,
    pub completed: usize,
    pub ok_count: usize,
    pub fail_count: usize,
    pub current_stage: String,
    pub finished: bool,
    pub only_errors: bool,
    pub results: Vec<ApplyResult>,
    pub rx: Receiver<ApplyEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateUiStatus {
    Idle,
    Checking,
    Result(UpdateCheckResult),
}

pub struct GgOptApp {
    pub sys: SystemContext,
    pub telemetry: TelemetryService,
    pub tweaks: Vec<Box<dyn Tweak>>,
    pub states: HashMap<&'static str, TweakState>,
    pub cached_diffs: HashMap<&'static str, Vec<DiffItem>>,
    pub profile_counts: [usize; 4],
    pub selected: HashSet<&'static str>,

    pub active_tab: NavTab,
    pub catalog_cat: Option<TweakCategory>,
    pub search_query: String,
    pub risk_filter: RiskFilter,
    pub expanded_id: Option<&'static str>,

    pub pending_modal: Option<PendingModal>,
    pub active_execution: Option<ExecutionState>,
    pub applying: bool,
    pub action_logs: Vec<String>,
    pub show_logs_drawer: bool,

    // Dashboard & Daemons
    pub sleep_bench: Option<SleepBenchmarkResult>,
    pub islc_threshold_mb: u32,
    pub watchlist_input: String,
    pub new_game_exe: String,

    // Processes
    pub processes: Vec<DetailedProcess>,
    pub proc_search: String,
    pub proc_sort: ProcSortBy,

    // Cleaner
    pub junk_categories: Vec<JunkCategory>,
    pub selected_junk: HashSet<String>,
    pub junk_scan_rx: Option<Receiver<Vec<JunkCategory>>>,
    pub junk_clean_rx: Option<Receiver<CleanResult>>,
    pub last_clean_result: Option<CleanResult>,

    // Managers
    pub manager_subtab: ManagerSubTab,
    pub manager_search: String,
    pub appx_items: Vec<AppxItem>,
    pub selected_appx: HashSet<String>,
    pub appx_rx: Option<Receiver<Vec<AppxItem>>>,
    pub service_items: Vec<ServiceItem>,
    pub startup_items: Vec<StartupItem>,

    // Display OC / VRR / DDC-CI
    pub monitors: Vec<MonitorInfo>,
    pub selected_monitor_idx: usize,
    pub oc_width: u32,
    pub oc_height: u32,
    pub oc_native_hz: f64,
    pub oc_target_hz: f64,
    pub oc_mode: OcCalcMode,
    pub vrr_min_hz: u8,
    pub vrr_max_hz: u8,
    pub oc_watchdog: Option<MonitorWatchdog>,
    pub ddcci_monitors: Vec<PhysicalMonitorControl>,

    // PCIe MSI & DNS
    pub pci_devices: Vec<PciDeviceMsiInfo>,
    pub pci_affinity_drafts: HashMap<String, u64>,
    pub dns_results: Vec<DnsBenchmarkEntry>,
    pub dns_rx: Option<Receiver<Vec<DnsBenchmarkEntry>>>,

    // Exterminator & Deep Regedit
    pub exterminator_targets: Vec<BadProcessTarget>,
    pub exterminator_ifeo: bool,
    pub running_exe_names: HashSet<String>,
    pub ifeo_blocked_exes: HashSet<String>,
    pub regedit_filter_cat: Option<TweakCategory>,

    // Snapshots
    pub snapshots: Vec<SnapshotSummary>,

    // Native GPU Tuner & Fan Curve
    pub gpu_engine: GpuTunerEngine,
    pub gpu_caps: Vec<GpuCapabilities>,
    pub selected_gpu_idx: usize,
    pub gpu_profiles: GpuProfilesStore,
    pub gpu_draft: GpuOcProfile,
    pub gpu_watchdog: Option<GpuWatchdog>,
    pub gpu_stability_test: Option<GpuStabilityState>,
    pub gpu_crash_guard_banner: bool,

    // Steam-style Gaming Hub & MangoHud FPS Overlay
    pub app_mode: AppMode,
    pub gaming_subtab: GamingSubTab,
    pub fps_tracker: FpsTrackerService,
    pub overlay_cfg: OverlayConfig,
    pub games: Vec<DetectedGame>,
    pub selected_game_id: Option<String>,
    pub game_filter: Option<GamePlatform>,
    pub game_search: String,
    pub games_scan_rx: Option<Receiver<Vec<DetectedGame>>>,
    pub cover_textures: HashMap<String, Option<egui::TextureHandle>>,
    pub gaming_favorites: HashSet<String>,
    pub gaming_only_favorites: bool,
    pub gaming_hero_tex: Option<Option<egui::TextureHandle>>,
    pub custom_game_title: String,
    pub custom_game_path: String,
    pub show_add_game_modal: bool,
    pub hotkey_was_down: bool,
    pub overlay_viewport_open: bool,
    pub overlay_visible_flag: Arc<AtomicBool>,
    pub background_active_flag: Arc<AtomicBool>,
    pub last_fg_check: Option<Instant>,
    pub cached_fg_game: Option<String>,
    pub tray: SystemTrayService,
    pub speake: SpeakeService,
    pub speake_ui: SpeakeUiState,
    pub shield: ShieldService,
    pub shield_ui: ShieldUiState,
    pub green_games: GreenGamesService,
    pub green_ui: GreenGamesUiState,
    pub force_quit: bool,
    pub window_hidden: bool,
    pub update_status: UpdateUiStatus,
    pub update_rx: Option<Receiver<UpdateCheckResult>>,
    pub show_update_popup: bool,
    pub update_apply_rx: Option<Receiver<Result<(), String>>>,
    pub updating_now: bool,
    pub update_apply_error: Option<String>,
}

impl GgOptApp {
    pub fn new(ctx: egui::Context) -> Self {
        let wake_ctx = ctx.clone();
        let tray = SystemTrayService::start(Box::new(move || {
            wake_ctx.request_repaint();
        }));
        let speake_wake = ctx.clone();
        let speake = SpeakeService::start(Box::new(move || {
            speake_wake.request_repaint();
        }));
        let shield_wake = ctx.clone();
        let shield = ShieldService::start(Box::new(move || {
            shield_wake.request_repaint();
        }));
        let green_wake = ctx.clone();
        let green_games = GreenGamesService::start(Box::new(move || {
            green_wake.request_repaint();
        }));
        let overlay_visible_flag = Arc::new(AtomicBool::new(false));
        let background_active_flag = Arc::new(AtomicBool::new(false));
        let pacer_flag = Arc::clone(&overlay_visible_flag);
        let pacer_bg_flag = Arc::clone(&background_active_flag);
        let pacer_ctx = ctx;
        std::thread::spawn(move || {
            let mut tick = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(33));
                tick = tick.wrapping_add(1);
                if pacer_flag.load(Ordering::Relaxed) {
                    pacer_ctx.request_repaint();
                } else if pacer_bg_flag.load(Ordering::Relaxed) && tick % 3 == 0 {
                    pacer_ctx.request_repaint();
                }
            }
        });
        let sys = detect_system_context();
        let telemetry = TelemetryService::start();
        let gpu_engine = telemetry.gpu_engine.clone();
        let gpu_caps = gpu_engine.list_gpus();
        let gpu_crash_guard_banner = GpuProfilesStore::check_and_clear_crash_guard();
        let mut gpu_profiles = GpuProfilesStore::load();
        if gpu_crash_guard_banner {
            gpu_profiles.last_crash_guard_triggered = true;
            gpu_profiles.auto_game_oc_enabled = false;
            let _ = gpu_engine.reset_stock(0);
            let _ = gpu_profiles.save();
        }
        let mut gpu_draft = gpu_profiles
            .slots
            .get(gpu_profiles.active_slot)
            .cloned()
            .unwrap_or_else(GpuOcProfile::stock);
        if let Some(first_caps) = gpu_caps.first() {
            gpu_draft.clamp_to(first_caps);
        }
        telemetry
            .controls
            .auto_game_oc_enabled
            .store(gpu_profiles.auto_game_oc_enabled, Ordering::Relaxed);
        if let Some(auto_prof) = gpu_profiles.slots.get(gpu_profiles.auto_game_oc_slot) {
            telemetry
                .controls
                .set_auto_game_oc_profile(Some(auto_prof.clone()));
        }
        let cfg = telemetry.controls.export_config();
        let fps_tracker = FpsTrackerService::start();
        let overlay_cfg = OverlayConfig::load();
        let (games_tx, games_scan_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = games_tx.send(scan_installed_games());
        });
        let tweaks = all_tweaks();
        let profile_counts = [
            tweaks_for_profile(ProfileTier::Safe).len(),
            tweaks_for_profile(ProfileTier::Gamer).len(),
            tweaks_for_profile(ProfileTier::ProLinuxMinimal).len(),
            tweaks_for_profile(ProfileTier::Extreme).len(),
        ];
        let monitors = read_active_monitors_edid();
        let first_mon = monitors.first();

        let mut app = Self {
            sys,
            telemetry,
            tweaks,
            states: HashMap::new(),
            cached_diffs: HashMap::new(),
            profile_counts,
            selected: HashSet::new(),
            active_tab: NavTab::Dashboard,
            catalog_cat: None,
            search_query: String::new(),
            risk_filter: RiskFilter::All,
            expanded_id: None,
            pending_modal: None,
            active_execution: None,
            applying: false,
            action_logs: vec!["Suite carregada com 100 ferramentas nativas.".into()],
            show_logs_drawer: false,
            sleep_bench: None,
            islc_threshold_mb: cfg.islc_threshold_mb,
            watchlist_input: cfg.game_watchlist.join(", "),
            new_game_exe: String::new(),
            processes: list_processes_detailed(),
            proc_search: String::new(),
            proc_sort: ProcSortBy::RamDesc,
            junk_categories: Vec::new(),
            selected_junk: HashSet::new(),
            junk_scan_rx: None,
            junk_clean_rx: None,
            last_clean_result: None,
            manager_subtab: ManagerSubTab::Appx,
            manager_search: String::new(),
            appx_items: Vec::new(),
            selected_appx: HashSet::new(),
            appx_rx: None,
            service_items: Vec::new(),
            startup_items: Vec::new(),
            oc_width: first_mon.map(|m| m.native_width).unwrap_or(1920),
            oc_height: first_mon.map(|m| m.native_height).unwrap_or(1080),
            oc_native_hz: first_mon.map(|m| m.native_hz).unwrap_or(144.0),
            oc_target_hz: first_mon.map(|m| (m.native_hz + 15.0).min(540.0)).unwrap_or(165.0),
            oc_mode: OcCalcMode::CvtRb2,
            vrr_min_hz: first_mon.and_then(|m| m.vrr_min_hz).unwrap_or(48),
            vrr_max_hz: first_mon.and_then(|m| m.vrr_max_hz).unwrap_or(144),
            monitors,
            selected_monitor_idx: 0,
            oc_watchdog: None,
            ddcci_monitors: Vec::new(),
            pci_devices: Vec::new(),
            pci_affinity_drafts: HashMap::new(),
            dns_results: Vec::new(),
            dns_rx: None,
            exterminator_targets: bad_process_catalog(),
            exterminator_ifeo: true,
            running_exe_names: HashSet::new(),
            ifeo_blocked_exes: HashSet::new(),
            regedit_filter_cat: None,
            snapshots: SnapshotEngine::list_snapshots(),
            gpu_engine,
            gpu_caps,
            selected_gpu_idx: 0,
            gpu_profiles,
            gpu_draft,
            gpu_watchdog: None,
            gpu_stability_test: None,
            gpu_crash_guard_banner,
            app_mode: AppMode::Optimization,
            gaming_subtab: GamingSubTab::Library,
            fps_tracker,
            overlay_cfg,
            games: Vec::new(),
            selected_game_id: None,
            game_filter: None,
            game_search: String::new(),
            games_scan_rx: Some(games_scan_rx),
            cover_textures: HashMap::new(),
            gaming_favorites: HashSet::new(),
            gaming_only_favorites: false,
            gaming_hero_tex: None,
            custom_game_title: String::new(),
            custom_game_path: String::new(),
            show_add_game_modal: false,
            hotkey_was_down: false,
            overlay_viewport_open: false,
            overlay_visible_flag,
            background_active_flag,
            last_fg_check: None,
            cached_fg_game: None,
            tray,
            speake,
            speake_ui: SpeakeUiState::default(),
            shield,
            shield_ui: ShieldUiState::default(),
            green_games,
            green_ui: GreenGamesUiState::default(),
            force_quit: false,
            window_hidden: false,
            update_status: UpdateUiStatus::Idle,
            update_rx: None,
            show_update_popup: false,
            update_apply_rx: None,
            updating_now: false,
            update_apply_error: None,
        };
        app.refresh_running_exes();
        app.refresh_states();
        app
    }

    pub fn refresh_running_exes(&mut self) {
        self.processes = list_processes_detailed();
        self.running_exe_names = self
            .processes
            .iter()
            .map(|p| p.name.to_lowercase())
            .collect();
        self.ifeo_blocked_exes = self
            .exterminator_targets
            .iter()
            .filter(|t| is_ifeo_blocked(t.exe_name))
            .map(|t| t.exe_name.to_lowercase())
            .collect();
    }

    pub fn sync_selected_monitor_fields(&mut self) {
        if let Some(m) = self.monitors.get(self.selected_monitor_idx) {
            self.oc_width = m.native_width;
            self.oc_height = m.native_height;
            self.oc_native_hz = m.native_hz;
            self.oc_target_hz = (m.native_hz + 10.0).min(540.0);
            if let Some(min) = m.vrr_min_hz {
                self.vrr_min_hz = min;
            }
            if let Some(max) = m.vrr_max_hz {
                self.vrr_max_hz = max;
            }
        }
    }

    pub fn refresh_states(&mut self) {
        self.states.clear();
        self.cached_diffs.clear();
        for t in &self.tweaks {
            let m = t.meta();
            let st = t.detect(&self.sys);
            self.states.insert(m.id, st);
            if matches!(
                m.category,
                TweakCategory::RegeditKernelUi
                    | TweakCategory::RegeditNetStorage
                    | TweakCategory::LinuxLeanDeep
            ) {
                self.cached_diffs.insert(m.id, t.plan_apply(&self.sys));
            }
        }
    }

    fn optimization_score_pct(&self) -> (u32, usize, usize) {
        let total = self.tweaks.len().max(1);
        let applied = self
            .states
            .values()
            .filter(|s| matches!(s, TweakState::Applied))
            .count();
        let pct = ((applied as f32 / total as f32) * 100.0).round() as u32;
        (pct, applied, total)
    }

    fn open_profile_modal(&mut self, profile: ProfileTier) {
        let matching = tweaks_for_profile(profile);
        let mut items = Vec::new();
        for t in &matching {
            items.extend(t.plan_apply(&self.sys));
        }
        self.pending_modal = Some(PendingModal {
            title: format!("Aplicar Perfil: {}", profile.label()),
            is_revert: false,
            items,
            create_restore_point: true,
        });
    }

    fn open_selected_modal(&mut self, is_revert: bool) {
        let mut items = Vec::new();
        for t in &self.tweaks {
            if self.selected.contains(t.meta().id) {
                if is_revert {
                    items.extend(t.plan_revert(&self.sys));
                } else {
                    items.extend(t.plan_apply(&self.sys));
                }
            }
        }
        if items.is_empty() {
            self.action_logs.push("Nenhuma ferramenta selecionada.".into());
            return;
        }
        self.pending_modal = Some(PendingModal {
            title: if is_revert {
                "Prévia: Reverter Selecionadas".into()
            } else {
                "Prévia: Aplicar Selecionadas".into()
            },
            is_revert,
            items,
            create_restore_point: !is_revert,
        });
    }

    pub fn open_single_tweak_modal(&mut self, id: &'static str, is_revert: bool) {
        let Some(t) = self.tweaks.iter().find(|tw| tw.meta().id == id) else {
            return;
        };
        let m = t.meta();
        let items = if is_revert {
            t.plan_revert(&self.sys)
        } else {
            t.plan_apply(&self.sys)
        };
        self.pending_modal = Some(PendingModal {
            title: format!(
                "{} #{:02} {}",
                if is_revert { "Reverter" } else { "Aplicar" },
                m.number,
                m.name
            ),
            is_revert,
            items,
            create_restore_point: false,
        });
    }

    pub fn open_category_safe_modal(&mut self, cats: &[TweakCategory], title: &str) {
        let mut items = Vec::new();
        for t in &self.tweaks {
            let m = t.meta();
            if cats.contains(&m.category) && m.risk == RiskLevel::Safe {
                items.extend(t.plan_apply(&self.sys));
            }
        }
        self.pending_modal = Some(PendingModal {
            title: title.to_string(),
            is_revert: false,
            items,
            create_restore_point: true,
        });
    }

    fn execute_modal(&mut self, modal: PendingModal) {
        self.applying = true;
        let total = modal.items.len();
        let (tx, rx) = mpsc::channel();
        self.action_logs
            .push(format!("Executando: {} ({total} ops)...", modal.title));

        self.active_execution = Some(ExecutionState {
            title: modal.title.clone(),
            total,
            completed: 0,
            ok_count: 0,
            fail_count: 0,
            current_stage: "Iniciando execução...".into(),
            finished: false,
            only_errors: false,
            results: Vec::new(),
            rx,
        });

        std::thread::spawn(move || {
            if modal.create_restore_point {
                let _ = tx.send(ApplyEvent::Stage(
                    "Criando Ponto de Restauração do Windows...".into(),
                ));
                match create_restore_point(&format!("GG-OPT {}", modal.title)) {
                    Ok(()) => {
                        let _ = tx.send(ApplyEvent::MetaResult(ApplyResult {
                            target: "Ponto de Restauração".into(),
                            success: true,
                            message: "Criado com sucesso".into(),
                        }));
                    }
                    Err(e) => {
                        let _ = tx.send(ApplyEvent::MetaResult(ApplyResult {
                            target: "Ponto de Restauração".into(),
                            success: false,
                            message: format!("Ignorado/falhou: {e}"),
                        }));
                    }
                }
            }
            if !modal.is_revert {
                let _ = tx.send(ApplyEvent::Stage(
                    "Salvando Snapshot JSON + emergency_rollback.reg...".into(),
                ));
                match SnapshotEngine::create_snapshot(&modal.title, &modal.items) {
                    Ok(m) => {
                        let _ = tx.send(ApplyEvent::MetaResult(ApplyResult {
                            target: "Snapshot GG-OPT".into(),
                            success: true,
                            message: format!("Salvo {} ({} entradas)", m.id, m.entries.len()),
                        }));
                    }
                    Err(e) => {
                        let _ = tx.send(ApplyEvent::MetaResult(ApplyResult {
                            target: "Snapshot GG-OPT".into(),
                            success: false,
                            message: format!("Aviso snapshot: {e}"),
                        }));
                    }
                }
            }
            for (idx, item) in modal.items.iter().enumerate() {
                let _ = tx.send(ApplyEvent::Stage(format!(
                    "Executando {}/{}: {}",
                    idx + 1,
                    total,
                    item.target
                )));
                let result = SnapshotEngine::apply_single_item(item);
                let _ = tx.send(ApplyEvent::ItemDone {
                    completed: idx + 1,
                    total,
                    result,
                });
            }
            let _ = tx.send(ApplyEvent::Finished);
        });
    }

    fn poll_background(&mut self) {
        let mut finished_now = false;
        let mut log_summary: Option<(usize, usize)> = None;
        let mut disconnected_exec = false;
        if let Some(exec) = &mut self.active_execution {
            loop {
                match exec.rx.try_recv() {
                    Ok(ev) => match ev {
                        ApplyEvent::Stage(s) => exec.current_stage = s,
                        ApplyEvent::MetaResult(r) => {
                            if r.success {
                                exec.ok_count += 1;
                            } else {
                                exec.fail_count += 1;
                            }
                            exec.results.push(r);
                        }
                        ApplyEvent::ItemDone {
                            completed,
                            total,
                            result,
                        } => {
                            exec.completed = completed;
                            exec.total = total;
                            if result.success {
                                exec.ok_count += 1;
                            } else {
                                exec.fail_count += 1;
                            }
                            exec.results.push(result);
                        }
                        ApplyEvent::Finished => {
                            exec.finished = true;
                            exec.current_stage = "Execução concluída!".into();
                            finished_now = true;
                            log_summary = Some((exec.ok_count, exec.fail_count));
                        }
                    },
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if !exec.finished {
                            exec.finished = true;
                            exec.current_stage = "Execução interrompida inesperadamente.".into();
                            disconnected_exec = true;
                            finished_now = true;
                            log_summary = Some((exec.ok_count, exec.fail_count));
                        }
                        break;
                    }
                }
            }
        }
        if finished_now || disconnected_exec {
            self.applying = false;
            if let Some((ok, fail)) = log_summary {
                self.action_logs
                    .push(format!("Concluído: {ok} OK, {fail} avisos."));
            }
            self.refresh_states();
            self.snapshots = SnapshotEngine::list_snapshots();
        }

        if let Some(rx) = &self.junk_scan_rx {
            match rx.try_recv() {
                Ok(cats) => {
                    self.selected_junk = cats
                        .iter()
                        .filter(|c| c.size_bytes > 0)
                        .map(|c| c.id.clone())
                        .collect();
                    self.junk_categories = cats;
                    self.junk_scan_rx = None;
                    self.action_logs.push("Scan de limpeza concluído.".into());
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.junk_scan_rx = None;
                    self.action_logs.push("Scan de limpeza falhou.".into());
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.junk_clean_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.last_clean_result = Some(res);
                    self.junk_clean_rx = None;
                    self.action_logs.push(format!(
                        "Limpeza concluída: {} liberados.",
                        gg_opt_win32::cleaner::format_bytes(res.freed_bytes)
                    ));
                    let (tx, rx_scan) = mpsc::channel();
                    self.junk_scan_rx = Some(rx_scan);
                    std::thread::spawn(move || {
                        let _ = tx.send(gg_opt_win32::cleaner::scan_junk_categories());
                    });
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.junk_clean_rx = None;
                    self.action_logs.push("Limpeza falhou.".into());
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.appx_rx {
            match rx.try_recv() {
                Ok(items) => {
                    self.appx_items = items;
                    self.appx_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.appx_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.dns_rx {
            match rx.try_recv() {
                Ok(entries) => {
                    self.dns_results = entries;
                    self.dns_rx = None;
                    self.action_logs.push("Benchmark DNS concluído.".into());
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.dns_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.games_scan_rx {
            match rx.try_recv() {
                Ok(found) => {
                    let cnt = found.len();
                    if self.selected_game_id.is_none() {
                        self.selected_game_id = found.first().map(|g| g.id.clone());
                    }
                    self.games = found;
                    self.games_scan_rx = None;
                    self.action_logs
                        .push(format!("Biblioteca Gaming: {cnt} jogos detectados."));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.games_scan_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(wd) = &self.oc_watchdog {
            if Instant::now() >= wd.expires_at {
                let path = wd.device_params_path.clone();
                self.oc_watchdog = None;
                let _ = clear_edid_override(&path);
                let _ = hot_restart_gpu_driver();
                self.monitors = read_active_monitors_edid();
                self.action_logs
                    .push("Watchdog 15s expirou — EDID_OVERRIDE revertido.".into());
            }
        }

        if let Some(gwd) = &self.gpu_watchdog {
            if Instant::now() >= gwd.expires_at {
                let idx = gwd.gpu_idx;
                let prev = gwd.previous_profile.clone();
                self.gpu_watchdog = None;
                let _ = self.gpu_engine.apply_profile(idx, &prev).or_else(|_| self.gpu_engine.reset_stock(idx));
                self.telemetry
                    .controls
                    .set_gpu_fan_curve(prev.fan_curve.clone());
                self.telemetry.controls.gpu_fan_daemon_enabled.store(
                    prev.fan_curve.mode != FanControlMode::AutoDriver,
                    Ordering::Relaxed,
                );
                self.gpu_draft = prev;
                GpuProfilesStore::clear_oc_pending();
                self.action_logs
                    .push("Watchdog GPU 15s expirou — perfil revertido para segurança.".into());
            }
        }

        if let Some(st) = &mut self.gpu_stability_test {
            if !st.finished {
                let elapsed = st.started_at.elapsed().as_secs();
                if let Some(gpu) = self.telemetry.latest().gpu {
                    if gpu.core_clock_mhz > 0 {
                        if st.min_clock == 0 || gpu.core_clock_mhz < st.min_clock {
                            st.min_clock = gpu.core_clock_mhz;
                        }
                        if gpu.core_clock_mhz > st.max_clock {
                            st.max_clock = gpu.core_clock_mhz;
                        }
                    }
                    if gpu.temp_c > st.max_temp {
                        st.max_temp = gpu.temp_c;
                    }
                    if gpu.temp_c >= 88 {
                        st.throttle_events += 1;
                    }
                }
                if elapsed >= st.duration_secs {
                    st.finished = true;
                    let verdict = if st.throttle_events == 0 && st.max_temp < 88 {
                        "PASSOU"
                    } else {
                        "THROTTLE DETECTADO"
                    };
                    self.action_logs.push(format!(
                        "Teste de Estabilidade GPU concluído: {verdict} (máx {}°C, pico {} MHz).",
                        st.max_temp, st.max_clock
                    ));
                }
            }
        }

        if let Some(rx) = &self.update_rx {
            match rx.try_recv() {
                Ok(res) => {
                    let log_msg = match &res {
                        UpdateCheckResult::UpToDate { remote_version, .. } => {
                            format!("GG-OPT atualizado ({remote_version} no GitHub).")
                        }
                        UpdateCheckResult::UpdateAvailable {
                            local_version,
                            remote_version,
                            ..
                        } => format!(
                            "Nova versão no GitHub: {remote_version} (local: {local_version})."
                        ),
                        UpdateCheckResult::Error(e) => format!("Verificação GitHub: {e}"),
                    };
                    self.action_logs.push(log_msg);
                    self.update_status = UpdateUiStatus::Result(res);
                    self.update_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.update_status =
                        UpdateUiStatus::Result(UpdateCheckResult::Error("Thread interrompida".into()));
                    self.update_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    pub fn start_update_check(&mut self) {
        if matches!(self.update_status, UpdateUiStatus::Checking) || self.updating_now {
            return;
        }
        self.update_apply_error = None;
        self.update_status = UpdateUiStatus::Checking;
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            let res = check_github_update();
            let _ = tx.send(res);
        });
    }

    pub fn start_update_download(&mut self, download_url: String) {
        if self.updating_now {
            return;
        }
        self.updating_now = true;
        self.update_apply_error = None;
        let (tx, rx) = mpsc::channel();
        self.update_apply_rx = Some(rx);
        std::thread::spawn(move || {
            let res = download_and_apply_update(&download_url);
            let _ = tx.send(res);
        });
    }
}

impl eframe::App for GgOptApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();

        // Poll 1-click self-updater result so app exits cleanly before updater swaps the exe
        if let Some(rx) = &self.update_apply_rx {
            match rx.try_recv() {
                Ok(Ok(())) => {
                    self.updating_now = false;
                    self.update_apply_rx = None;
                    self.force_quit = true;
                    self.speake.hangup_and_flush();
                    if self.overlay_viewport_open {
                        close_mangohud_viewport(ctx);
                        self.overlay_viewport_open = false;
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                Ok(Err(err)) => {
                    self.updating_now = false;
                    self.update_apply_rx = None;
                    self.action_logs.push(format!("Erro no auto-update: {err}"));
                    self.update_apply_error = Some(err);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.updating_now = false;
                    self.update_apply_rx = None;
                    self.update_apply_error = Some("Thread de atualização interrompida.".into());
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        // System Tray actions (Open, Toggle HUD, Exit)
        while let Some(act) = self.tray.try_recv() {
            match act {
                TrayAction::ShowWindow => {
                    self.window_hidden = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayAction::ToggleOverlay => {
                    self.overlay_cfg.enabled = !self.overlay_cfg.enabled;
                    let _ = self.overlay_cfg.save();
                }
                TrayAction::ExitApp => {
                    self.force_quit = true;
                    self.speake.hangup_and_flush();
                    if self.overlay_viewport_open {
                        close_mangohud_viewport(ctx);
                        self.overlay_viewport_open = false;
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
        }

        // Intercept OS close (Alt+F4 / taskbar close) to minimize to System Tray unless exiting cleanly
        if ctx.input(|i| i.viewport().close_requested())
            && !self.force_quit
            && !self.tray.is_force_quit()
        {
            self.window_hidden = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        // Global hotkey listener (works even in-game)
        if poll_hotkey_edge(self.overlay_cfg.hotkey, &mut self.hotkey_was_down) {
            self.overlay_cfg.enabled = !self.overlay_cfg.enabled;
            let _ = self.overlay_cfg.save();
            let state_str = if self.overlay_cfg.enabled {
                "ativado"
            } else {
                "desativado"
            };
            self.action_logs.push(format!(
                "Overlay FPS {} via atalho ({}).",
                state_str,
                self.overlay_cfg.hotkey.label()
            ));
        }

        // Foreground game check (~350ms cadence) + per-game ETW PID binding
        let fg_due = self
            .last_fg_check
            .map(|t| t.elapsed() >= Duration::from_millis(350))
            .unwrap_or(true);
        if self.overlay_cfg.enabled && fg_due {
            self.last_fg_check = Some(Instant::now());
            let mut known_exes = self.telemetry.controls.get_watchlist();
            for g in &self.games {
                if let Some(ref exe) = g.exe_name {
                    known_exes.push(exe.clone());
                }
            }
            if let Some((exe, pid)) = foreground_window_game_with_pid(&known_exes) {
                self.cached_fg_game = Some(exe);
                self.fps_tracker.set_target_pid(pid);
            } else {
                self.cached_fg_game = None;
                if !self.overlay_cfg.only_in_games {
                    if let Some((_exe, pid)) = foreground_any_app_pid() {
                        self.fps_tracker.set_target_pid(pid);
                    } else {
                        self.fps_tracker.set_target_pid(0);
                    }
                } else {
                    self.fps_tracker.set_target_pid(0);
                }
            }
        }

        let should_show_hud = self.overlay_cfg.enabled
            && !is_screen_capture_or_lock_foreground()
            && (!self.overlay_cfg.only_in_games || self.cached_fg_game.is_some());
        self.overlay_visible_flag
            .store(should_show_hud, Ordering::Relaxed);
        self.background_active_flag
            .store(self.window_hidden || self.overlay_cfg.enabled, Ordering::Relaxed);

        let speake_snap = self.speake.snapshot();
        let speake_live = self.app_mode == AppMode::Speake
            || speake_snap.mic_test_active
            || !matches!(speake_snap.call_state, CallState::Idle);
        let voice_studio_visible = !self.window_hidden
            && self.app_mode == AppMode::Speake
            && self.speake_ui.show_voice_settings;
        self.speake.set_meter_active(voice_studio_visible);
        if !voice_studio_visible && speake_snap.mic_test_active {
            self.speake.set_mic_test_active(false);
        }

        let shield_scanning = self.app_mode == AppMode::Shield
            && self.shield.snapshot().scan_progress.running;
        let green_downloading = self.app_mode == AppMode::GreenGames
            && self.green_games.snapshot().downloads.values().any(|d| {
                matches!(
                    d.state,
                    DownloadState::Downloading | DownloadState::FetchingMetadata
                )
            });
        if should_show_hud || speake_live {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.applying
            || shield_scanning
            || green_downloading
            || self.gpu_watchdog.is_some()
            || matches!(self.update_status, UpdateUiStatus::Checking)
            || self.updating_now
            || self
                .gpu_stability_test
                .as_ref()
                .map(|s| !s.finished)
                .unwrap_or(false)
            || (self.app_mode == AppMode::Gaming && self.gaming_subtab == GamingSubTab::Overlay)
        {
            ctx.request_repaint_after(Duration::from_millis(60));
        } else {
            ctx.request_repaint_after(Duration::from_millis(160));
        }

        // Clean Top Mode Bar (`OTIMIZAÇÃO` | `GAMING` | `SPEAKE` | `SHIELD` | `GREEN GAMES`)
        let mut mode_idx = match self.app_mode {
            AppMode::Optimization => 0,
            AppMode::Gaming => 1,
            AppMode::Speake => 2,
            AppMode::Shield => 3,
            AppMode::GreenGames => 4,
        };
        let (upd_visual, upd_tooltip) = if self.updating_now {
            (
                TitlebarUpdateVisual::Checking,
                "Baixando e aplicando atualização...".to_string(),
            )
        } else {
            match &self.update_status {
                UpdateUiStatus::Idle => (
                    TitlebarUpdateVisual::Idle,
                    format!("Verificar atualizações no GitHub (v{LOCAL_VERSION} · {LOCAL_GIT_SHA})"),
                ),
                UpdateUiStatus::Checking => (
                    TitlebarUpdateVisual::Checking,
                    "Verificando atualizações no GitHub...".to_string(),
                ),
                UpdateUiStatus::Result(UpdateCheckResult::UpToDate { remote_version, .. }) => (
                    TitlebarUpdateVisual::UpToDate,
                    format!("Atualizado com o GitHub ({remote_version})"),
                ),
                UpdateUiStatus::Result(UpdateCheckResult::UpdateAvailable {
                    remote_version,
                    ..
                }) => (
                    TitlebarUpdateVisual::UpdateAvailable,
                    format!("Nova versão disponível no GitHub ({remote_version}) — clique para atualizar"),
                ),
                UpdateUiStatus::Result(UpdateCheckResult::Error(err)) => {
                    (TitlebarUpdateVisual::Error, format!("Erro ao verificar: {err}"))
                }
            }
        };
        let tb = steam_mode_titlebar(
            ctx,
            &mut mode_idx,
            &["OTIMIZAÇÃO", "GAMING", "SPEAKE", "SHIELD", "GREEN GAMES"],
            upd_visual,
            &upd_tooltip,
        );
        if tb.update_clicked {
            let needs_check = matches!(
                self.update_status,
                UpdateUiStatus::Idle | UpdateUiStatus::Result(UpdateCheckResult::Error(_))
            );
            if needs_check {
                self.show_update_popup = true;
                self.start_update_check();
            } else {
                self.show_update_popup = !self.show_update_popup;
            }
        }
        if tb.close_clicked {
            self.window_hidden = true;
            self.speake.set_meter_active(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            let msg = if self.speake.is_in_call() {
                "GG-OPT minimizado para a Bandeja — chamada Speake continua ativa em segundo plano."
            } else {
                "GG-OPT minimizado para a Bandeja do Sistema."
            };
            self.action_logs.push(msg.into());
        }
        self.app_mode = match mode_idx {
            1 => AppMode::Gaming,
            2 => AppMode::Speake,
            3 => AppMode::Shield,
            4 => AppMode::GreenGames,
            _ => AppMode::Optimization,
        };

        // Render Floating MangoHud Overlay only when enabled AND (not restricted OR foreground game active)
        if should_show_hud {
            let mut snap_now = self.telemetry.latest();
            if self.cached_fg_game.is_some() {
                snap_now.active_game = self.cached_fg_game.clone();
            }
            let fps_now = self.fps_tracker.latest();
            show_mangohud_viewport(ctx, &self.overlay_cfg, &snap_now, &fps_now);
            self.overlay_viewport_open = true;
        } else if self.overlay_viewport_open {
            close_mangohud_viewport(ctx);
            self.overlay_viewport_open = false;
        }

        if self.window_hidden {
            return;
        }

        // Compact Bottom Status Bar + Collapsible Activity Drawer
        let latest_log = self
            .action_logs
            .last()
            .map(String::as_str)
            .unwrap_or("Pronto.");
        let log_count = self.action_logs.len();
        let form_str = if self.sys.is_laptop {
            "Notebook"
        } else {
            "Desktop"
        };
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(30.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_TITLEBAR)
                    .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                    .inner_margin(Margin::symmetric(16.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                    if ui.is_rect_visible(dot_rect) {
                        ui.painter()
                            .circle_filled(dot_rect.center(), 3.0_f32, STATUS_OK);
                    }
                    ui.label(
                        RichText::new(latest_log)
                            .size(11.0)
                            .monospace()
                            .color(TEXT_SECONDARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let toggle_txt = if self.show_logs_drawer {
                            format!("Ocultar Logs ({log_count})")
                        } else {
                            format!("Logs ({log_count})")
                        };
                        if subtle_button(ui, &toggle_txt).clicked() {
                            self.show_logs_drawer = !self.show_logs_drawer;
                        }
                        ui.label(
                            RichText::new(format!("v{LOCAL_VERSION}  ·  {form_str}"))
                                .size(10.5)
                                .color(TEXT_MUTED),
                        );
                    });
                });
            });

        if self.show_logs_drawer {
            egui::TopBottomPanel::bottom("logs_drawer")
                .exact_height(138.0)
                .frame(
                    egui::Frame::none()
                        .fill(BG_SIDEBAR)
                        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                        .inner_margin(Margin::symmetric(14.0, 8.0)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("REGISTRO DE ATIVIDADE")
                                .size(10.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if subtle_button(ui, "Limpar").clicked() {
                                self.action_logs.clear();
                            }
                        });
                    });
                    ui.add_space(4.0);
                    inset_box(ui, |ui| {
                        ScrollArea::vertical().max_height(88.0).show(ui, |ui| {
                            for line in self.action_logs.iter().rev().take(40) {
                                ui.label(
                                    RichText::new(line)
                                        .size(11.0)
                                        .monospace()
                                        .color(TEXT_SECONDARY),
                                );
                            }
                        });
                    });
                });
        }

        match self.app_mode {
            AppMode::Gaming => {
                self.render_gaming_workspace(ctx);
            }
            AppMode::Speake => {
                render_speake_workspace(ctx, &self.speake, &mut self.speake_ui);
            }
            AppMode::Shield => {
                render_shield_workspace(ctx, &self.shield, &mut self.shield_ui);
            }
            AppMode::GreenGames => {
                render_green_games_workspace(ctx, &self.green_games, &mut self.green_ui);
            }
            AppMode::Optimization => {
                // Cinema Obsidian Left Sidebar (228px)
                egui::SidePanel::left("sidebar")
                    .exact_width(228.0)
                    .frame(
                        egui::Frame::none()
                            .fill(BG_SIDEBAR)
                            .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                            .inner_margin(Margin::symmetric(12.0, 14.0)),
                    )
                    .show(ctx, |ui| {
                        let (score_pct, applied, total) = self.optimization_score_pct();
                        inset_box(ui, |ui| {
                            score_bar(ui, score_pct, &format!("Otimização ({applied}/{total})"));
                        });

                        ScrollArea::vertical().show(ui, |ui| {
                            sidebar_group_label(ui, "VISÃO GERAL");
                            if sidebar_nav_item(
                                ui,
                                IconKind::Dashboard,
                                "Dashboard",
                                None,
                                self.active_tab == NavTab::Dashboard,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::Dashboard;
                            }

                            sidebar_group_label(ui, "LIMPEZA & PROCESSOS");
                            if sidebar_nav_item(
                                ui,
                                IconKind::Exterminator,
                                "Exterminador IFEO",
                                Some("18"),
                                self.active_tab == NavTab::Exterminator,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::Exterminator;
                            }
                            let proc_cnt = format!("{}", self.processes.len());
                            if sidebar_nav_item(
                                ui,
                                IconKind::Processes,
                                "Processos Ao Vivo",
                                Some(&proc_cnt),
                                self.active_tab == NavTab::Processes,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::Processes;
                            }
                            if sidebar_nav_item(
                                ui,
                                IconKind::Cleaner,
                                "Limpeza Profunda",
                                None,
                                self.active_tab == NavTab::Cleaner,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::Cleaner;
                            }

                            sidebar_group_label(ui, "SISTEMA & HARDWARE");
                            if sidebar_nav_item(
                                ui,
                                IconKind::Regedit,
                                "Regedit Profundo",
                                Some("44"),
                                self.active_tab == NavTab::DeepRegedit,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::DeepRegedit;
                            }
                            if sidebar_nav_item(
                                ui,
                                IconKind::Managers,
                                "AppX, Serviços & Boot",
                                None,
                                self.active_tab == NavTab::Managers,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::Managers;
                            }
                            if sidebar_nav_item(
                                ui,
                                IconKind::GpuTuner,
                                "GPU Tuner & OC",
                                Some("OC"),
                                self.active_tab == NavTab::GpuTuner,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::GpuTuner;
                            }
                            if sidebar_nav_item(
                                ui,
                                IconKind::Display,
                                "Monitor OC & VRR",
                                None,
                                self.active_tab == NavTab::DisplayOc,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::DisplayOc;
                            }
                            if sidebar_nav_item(
                                ui,
                                IconKind::Network,
                                "PCIe MSI & DNS",
                                None,
                                self.active_tab == NavTab::PciNetwork,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::PciNetwork;
                            }

                            sidebar_group_label(ui, "CONTROLE");
                            if sidebar_nav_item(
                                ui,
                                IconKind::Catalog,
                                "Catálogo Completo",
                                Some("100"),
                                self.active_tab == NavTab::Catalog,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::Catalog;
                            }
                            let snap_n = format!("{}", self.snapshots.len());
                            if sidebar_nav_item(
                                ui,
                                IconKind::Snapshots,
                                "Snapshots & Rollback",
                                Some(&snap_n),
                                self.active_tab == NavTab::Snapshots,
                            )
                            .clicked()
                            {
                                self.active_tab = NavTab::Snapshots;
                            }
                        });
                    });

                // Main Workspace Canvas
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::none()
                            .fill(BG_CANVAS)
                            .inner_margin(Margin::symmetric(24.0, 20.0)),
                    )
                    .show(ctx, |ui| match self.active_tab {
                        NavTab::Dashboard => self.render_dashboard(ui),
                        NavTab::Exterminator => self.render_exterminator_tab(ui),
                        NavTab::DeepRegedit => self.render_deep_regedit_tab(ui),
                        NavTab::Processes => self.render_processes_tab(ui),
                        NavTab::Cleaner => self.render_cleaner_tab(ui),
                        NavTab::Managers => self.render_managers_tab(ui),
                        NavTab::GpuTuner => self.render_gpu_tuner_tab(ui),
                        NavTab::DisplayOc => self.render_display_oc_tab(ui),
                        NavTab::PciNetwork => self.render_pci_network_tab(ui),
                        NavTab::Catalog => self.render_catalog_tab(ui),
                        NavTab::Snapshots => self.render_snapshots_tab(ui),
                    });
            }
        }

        // Backdrop scrim whenever any modal is active
        let has_modal = self.oc_watchdog.is_some()
            || self.gpu_watchdog.is_some()
            || self.pending_modal.is_some()
            || self.active_execution.is_some();
        if has_modal {
            modal_scrim(ctx);
        }

        // Floating GitHub Update Checker Popup
        if self.show_update_popup {
            egui::Area::new(egui::Id::new("github_update_popup"))
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-14.0, 52.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::same(14.0))
                        .show(ui, |ui| {
                            ui.set_width(330.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Atualização · GitHub")
                                        .size(13.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    badge(
                                        ui,
                                        &format!("v{LOCAL_VERSION} · {LOCAL_GIT_SHA}"),
                                        TEXT_MUTED,
                                    );
                                });
                            });
                            ui.add_space(8.0);

                            let mut target_url = GITHUB_REPO_URL.to_string();
                            let mut available_dl: Option<String> = None;
                            inset_box(ui, |ui| match &self.update_status {
                                UpdateUiStatus::Idle => {
                                    ui.label(
                                        RichText::new(
                                            "Clique em \"Verificar agora\" para consultar a última Release no GitHub.",
                                        )
                                        .size(12.0)
                                        .color(TEXT_SECONDARY),
                                    );
                                }
                                UpdateUiStatus::Checking => {
                                    ui.label(
                                        RichText::new("Consultando última Release no GitHub...")
                                            .size(12.0)
                                            .color(ACCENT_PRIMARY),
                                    );
                                }
                                UpdateUiStatus::Result(UpdateCheckResult::UpToDate {
                                    remote_version,
                                    summary,
                                    ..
                                }) => {
                                    ui.label(
                                        RichText::new("Você já está na versão mais recente!")
                                            .size(12.5)
                                            .strong()
                                            .color(STATUS_OK),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!("{remote_version} · {summary}"))
                                            .size(11.0)
                                            .monospace()
                                            .color(TEXT_SECONDARY),
                                    );
                                }
                                UpdateUiStatus::Result(UpdateCheckResult::UpdateAvailable {
                                    remote_version,
                                    summary,
                                    html_url,
                                    download_url,
                                    ..
                                }) => {
                                    target_url = html_url.clone();
                                    available_dl = download_url.clone();
                                    ui.label(
                                        RichText::new(format!(
                                            "Nova versão disponível: {remote_version}"
                                        ))
                                        .size(12.5)
                                        .strong()
                                        .color(STATUS_WARN),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(summary)
                                            .size(11.0)
                                            .monospace()
                                            .color(TEXT_SECONDARY),
                                    );
                                }
                                UpdateUiStatus::Result(UpdateCheckResult::Error(err)) => {
                                    ui.label(
                                        RichText::new(err)
                                            .size(11.5)
                                            .color(STATUS_DANGER),
                                    );
                                }
                            });

                            if self.updating_now {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Baixando gg-opt.exe da Release e reiniciando...")
                                        .size(11.5)
                                        .color(ACCENT_PRIMARY),
                                );
                            }
                            if let Some(ref err) = self.update_apply_error {
                                ui.add_space(6.0);
                                ui.label(RichText::new(err).size(11.0).color(STATUS_DANGER));
                            }

                            ui.add_space(10.0);
                            if let Some(dl_url) = available_dl {
                                ui.add_enabled_ui(!self.updating_now, |ui| {
                                    let btn_lbl = if self.updating_now {
                                        "Baixando atualização..."
                                    } else {
                                        "Baixar & Atualizar Agora"
                                    };
                                    if primary_button(ui, btn_lbl).clicked() {
                                        self.start_update_download(dl_url);
                                    }
                                });
                                ui.add_space(6.0);
                            }
                            ui.horizontal(|ui| {
                                let busy = matches!(self.update_status, UpdateUiStatus::Checking)
                                    || self.updating_now;
                                ui.add_enabled_ui(!busy, |ui| {
                                    if subtle_button(ui, "Verificar agora").clicked() {
                                        self.start_update_check();
                                    }
                                });
                                if subtle_button(ui, "Abrir GitHub").clicked() {
                                    open_url_in_browser(&target_url);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if subtle_button(ui, "Fechar").clicked() {
                                        self.show_update_popup = false;
                                    }
                                });
                            });
                        });
                });
        }

        // 15s GPU Overclock Watchdog Modal
        if let Some((gpu_idx, expires_at, prev_prof)) = self
            .gpu_watchdog
            .as_ref()
            .map(|w| (w.gpu_idx, w.expires_at, w.previous_profile.clone()))
        {
            let secs = expires_at
                .saturating_duration_since(Instant::now())
                .as_secs();
            egui::Window::new("Confirmar Overclock da GPU")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "A GPU está estável sem artefatos? Revertendo em {secs}s..."
                        ))
                        .size(15.0)
                        .strong()
                        .color(STATUS_WARN),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Perfil: Core {:+} MHz · Mem {:+} MHz · Power {}%",
                            self.gpu_draft.core_offset_mhz,
                            self.gpu_draft.mem_offset_mhz,
                            self.gpu_draft.power_limit_pct
                        ))
                        .size(12.0)
                        .monospace()
                        .color(TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "Manter Overclock").clicked() {
                            self.gpu_watchdog = None;
                            GpuProfilesStore::clear_oc_pending();
                            let slot = self.gpu_profiles.active_slot.min(4);
                            self.gpu_profiles.slots[slot] = self.gpu_draft.clone();
                            let _ = self.gpu_profiles.save();
                            self.telemetry
                                .controls
                                .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                            self.action_logs.push("Overclock GPU confirmado e salvo.".into());
                        }
                        if danger_button(ui, "Reverter Agora").clicked() {
                            self.gpu_watchdog = None;
                            let _ = self
                                .gpu_engine
                                .apply_profile(gpu_idx, &prev_prof)
                                .or_else(|_| self.gpu_engine.reset_stock(gpu_idx));
                            self.telemetry
                                .controls
                                .set_gpu_fan_curve(prev_prof.fan_curve.clone());
                            self.telemetry.controls.gpu_fan_daemon_enabled.store(
                                prev_prof.fan_curve.mode != FanControlMode::AutoDriver,
                                Ordering::Relaxed,
                            );
                            GpuProfilesStore::clear_oc_pending();
                            self.gpu_draft = prev_prof;
                            self.action_logs
                                .push("Overclock GPU revertido manualmente.".into());
                        }
                    });
                });
        }

        // 15s Monitor OC Watchdog Modal
        if let Some((expires_at, dev_path)) = self
            .oc_watchdog
            .as_ref()
            .map(|w| (w.expires_at, w.device_params_path.clone()))
        {
            let secs = expires_at
                .saturating_duration_since(Instant::now())
                .as_secs();
            egui::Window::new("Confirmar Overclock / VRR do Monitor")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "A imagem está nítida? Revertendo automaticamente em {secs}s..."
                        ))
                        .size(15.0)
                        .strong()
                        .color(STATUS_WARN),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "Manter Timing Atual").clicked() {
                            self.oc_watchdog = None;
                            self.action_logs.push("Timing do monitor confirmado.".into());
                        }
                        if danger_button(ui, "Reverter Agora").clicked() {
                            self.oc_watchdog = None;
                            let _ = clear_edid_override(&dev_path);
                            let _ = hot_restart_gpu_driver();
                            self.monitors = read_active_monitors_edid();
                        }
                    });
                });
        }

        // Dry-Run Diff Preview Modal
        let mut trigger_apply: Option<PendingModal> = None;
        let mut close_modal = false;
        if let Some(modal) = &mut self.pending_modal {
            egui::Window::new(&modal.title)
                .collapsible(false)
                .default_width(800.0)
                .default_height(500.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Prévia Dry-Run ({} operações). Confira as alterações exatas antes de gravar:",
                            modal.items.len()
                        ))
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                    );
                    ui.add_space(6.0);
                    inset_box(ui, |ui| {
                        ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                            for item in &modal.items {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 4.0;
                                    ui.label(
                                        RichText::new(&item.target)
                                            .size(11.5)
                                            .strong()
                                            .monospace()
                                            .color(TEXT_PRIMARY),
                                    );
                                    diff_highlight_row(ui, false, &item.before);
                                    diff_highlight_row(ui, true, &item.after);
                                });
                                ui.add_space(6.0);
                            }
                        });
                    });
                    ui.add_space(6.0);
                    if !modal.is_revert {
                        ui.checkbox(
                            &mut modal.create_restore_point,
                            "Criar Ponto de Restauração do Windows + Snapshot JSON/.reg antes de aplicar",
                        );
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!self.applying, egui::Button::new(RichText::new("Confirmar e Executar").strong().color(Color32::WHITE)).fill(ACCENT_PRIMARY).rounding(Rounding::same(7.0))).clicked() {
                            trigger_apply = Some(PendingModal {
                                title: modal.title.clone(),
                                is_revert: modal.is_revert,
                                items: modal.items.clone(),
                                create_restore_point: modal.create_restore_point,
                            });
                            close_modal = true;
                        }
                        if subtle_button(ui, "Cancelar").clicked() {
                            close_modal = true;
                        }
                    });
                });
        }
        if close_modal {
            self.pending_modal = None;
        }
        if let Some(m) = trigger_apply {
            self.execute_modal(m);
        }

        // Live Progress Bar & Completion Report Modal
        let mut close_exec = false;
        if let Some(exec) = &mut self.active_execution {
            let win_title = format!("Execução: {}", exec.title);
            egui::Window::new(win_title)
                .collapsible(false)
                .default_width(780.0)
                .default_height(480.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    let denom = exec.total.max(1) as f32;
                    let frac = (exec.completed as f32 / denom).clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .fill(if exec.finished { STATUS_OK } else { ACCENT_PRIMARY })
                            .text(format!(
                                "{} / {} operações ({:.0}%)",
                                exec.completed,
                                exec.total,
                                frac * 100.0
                            ))
                            .animate(!exec.finished),
                    );
                    ui.label(RichText::new(&exec.current_stage).size(12.0).monospace().color(ACCENT_PRIMARY));
                    ui.horizontal(|ui| {
                        if exec.finished {
                            badge(ui, "CONCLUÍDO", STATUS_OK);
                        } else {
                            badge(ui, "EM ANDAMENTO", ACCENT_PRIMARY);
                        }
                        badge(ui, &format!("OK: {}", exec.ok_count), STATUS_OK);
                        badge(
                            ui,
                            &format!("Avisos: {}", exec.fail_count),
                            if exec.fail_count > 0 { STATUS_WARN } else { TEXT_MUTED },
                        );
                        ui.checkbox(&mut exec.only_errors, "Mostrar apenas Avisos/Erros");
                    });
                    ui.add_space(4.0);

                    inset_box(ui, |ui| {
                        ScrollArea::vertical().max_height(265.0).show(ui, |ui| {
                            for r in &exec.results {
                                if exec.only_errors && r.success {
                                    continue;
                                }
                                let (tag, col) = if r.success {
                                    ("OK", STATUS_OK)
                                } else {
                                    ("AVISO", STATUS_WARN)
                                };
                                ui.horizontal_wrapped(|ui| {
                                    badge(ui, tag, col);
                                    ui.label(RichText::new(&r.target).strong().size(11.5).monospace());
                                    ui.label(RichText::new(&r.message).size(11.5).color(TEXT_MUTED));
                                });
                            }
                        });
                    });

                    ui.add_space(6.0);
                    if exec.finished {
                        ui.label(
                            RichText::new(
                                "Reinicie o Windows para consolidar alterações de Kernel, Registro e Serviços.",
                            )
                            .size(12.0)
                            .color(STATUS_WARN),
                        );
                    }
                    if ui
                        .add_enabled(
                            exec.finished,
                            egui::Button::new(RichText::new("Fechar Relatório").strong().color(Color32::WHITE))
                                .fill(ACCENT_PRIMARY)
                                .rounding(Rounding::same(7.0)),
                        )
                        .clicked()
                    {
                        close_exec = true;
                    }
                });
        }
        if close_exec {
            self.active_execution = None;
        }
    }
}

impl GgOptApp {
    fn render_dashboard(&mut self, ui: &mut Ui) {
        let snap = self.telemetry.latest();
        let (score_pct, applied, total) = self.optimization_score_pct();

        ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal(|ui| {
                hero_header(
                    ui,
                    IconKind::Dashboard,
                    "Performance & Telemetria",
                    &self.sys.cpu_name,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(game) = &snap.active_game {
                        badge(ui, &format!("GAME BOOST ATIVO: {game}"), STATUS_OK);
                    } else {
                        badge(ui, "Game Boost em espera", TEXT_MUTED);
                    }
                    badge(
                        ui,
                        &format!("Timer {:.3} ms", snap.timer_res_ms),
                        STATUS_WARN,
                    );
                });
            });

            ui.add_space(12.0);

            // Row 1: 3 Glowing 250° Precision Radial Gauges
            ui.columns(3, |cols| {
                glow_radial_gauge(
                    &mut cols[0],
                    "PROCESSADOR (CPU)",
                    snap.cpu_usage_pct,
                    &format!("{:.0}%", snap.cpu_usage_pct),
                    "UTILIZAÇÃO",
                    &format!(
                        "{} núcleos lógicos · {}",
                        self.sys.cpu_logical_cores,
                        self.sys.gpu_vendor.label()
                    ),
                    ACCENT_PRIMARY,
                );

                let score_col = if score_pct >= 65 {
                    STATUS_OK
                } else if score_pct >= 30 {
                    STATUS_OK
                } else {
                    STATUS_WARN
                };
                glow_radial_gauge(
                    &mut cols[1],
                    "SCORE DO SISTEMA",
                    score_pct as f32,
                    &format!("{score_pct}%"),
                    "OTIMIZADO",
                    &format!("{applied} de {total} ferramentas ativas"),
                    score_col,
                );

                glow_radial_gauge(
                    &mut cols[2],
                    "MEMÓRIA RAM",
                    snap.ram_load_pct as f32,
                    &format!("{}%", snap.ram_load_pct),
                    "EM USO",
                    &format!(
                        "{:.1} / {:.1} GB ({:.1} GB livre)",
                        snap.ram_used_gb, snap.ram_total_gb, snap.ram_avail_gb
                    ),
                    ACCENT_PRIMARY,
                );
            });

            ui.add_space(12.0);

            // Row 2: 2 Custom-Painted Glowing Area Sparkline Charts
            ui.columns(2, |cols| {
                let cpu_vals: Vec<f64> = snap.history_cpu.iter().copied().collect();
                let cpu_now = format!("{:.0}% ATUAL", snap.cpu_usage_pct);
                let proc_lbl = format!("{} PROCESSOS", snap.process_count);
                glow_area_chart(
                    &mut cols[0],
                    "Carga de CPU (%)",
                    &[(&cpu_now, ACCENT_PRIMARY), (&proc_lbl, TEXT_SECONDARY)],
                    &cpu_vals,
                    100.0,
                    ACCENT_PRIMARY,
                    148.0,
                );

                let ram_vals: Vec<f64> = snap.history_ram.iter().copied().collect();
                let ram_now = format!("{}% USO", snap.ram_load_pct);
                let tmr_lbl = format!("{:.3} ms TIMER", snap.timer_res_ms);
                glow_area_chart(
                    &mut cols[1],
                    "Pressão de Memória (%)",
                    &[(&ram_now, STATUS_OK), (&tmr_lbl, STATUS_WARN)],
                    &ram_vals,
                    100.0,
                    STATUS_OK,
                    148.0,
                );
            });

            ui.add_space(12.0);

            // Profile Cards (4 Clean Columns)
            ui.label(RichText::new("Perfis de Otimização 1-Clique").size(14.0).strong().color(TEXT_PRIMARY));
            ui.add_space(4.0);
            let mut chosen_profile: Option<ProfileTier> = None;
            ui.columns(4, |cols| {
                let specs = [
                    (ProfileTier::Safe, "Seguro", "Zero impacto em apps ou drivers.", STATUS_OK),
                    (ProfileTier::Gamer, "Gamer", "Baixa latência, GPU, rede e input.", ACCENT_PRIMARY),
                    (ProfileTier::ProLinuxMinimal, "Pro-Linux", "Debloat profundo e serviços enxutos.", STATUS_WARN),
                    (ProfileTier::Extreme, "Extremo", "Máxima redução + VBS/mitigações.", STATUS_DANGER),
                ];
                for (i, (tier, title, desc, col)) in specs.into_iter().enumerate() {
                    let count = self.profile_counts[i];
                    card_accent(&mut cols[i], col, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(title).size(14.0).strong().color(TEXT_PRIMARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                badge(ui, &format!("{count} itens"), col);
                            });
                        });
                        ui.label(RichText::new(desc).size(11.5).color(TEXT_MUTED));
                        ui.add_space(6.0);
                        if subtle_button(ui, "Visualizar & Aplicar").clicked() {
                            chosen_profile = Some(tier);
                        }
                    });
                }
            });
            if let Some(p) = chosen_profile {
                self.open_profile_modal(p);
            }

            ui.add_space(12.0);

            // Instant Actions & Resident Daemons
            ui.columns(2, |cols| {
                card(&mut cols[0], |ui| {
                    ui.label(RichText::new("Ações Nativas Instantâneas").size(14.0).strong().color(TEXT_PRIMARY));
                    ui.label(RichText::new("Comandos diretos via Win32 / ntdll sem alterar registro.").size(11.5).color(TEXT_MUTED));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if primary_button(ui, "Purgar Standby RAM").clicked() {
                            match purge_memory_list(MemoryCleanCommand::PurgeStandbyList) {
                                Ok(()) => self.action_logs.push("Standby List purgada.".into()),
                                Err(e) => self.action_logs.push(format!("Standby erro: {e}")),
                            }
                        }
                        if subtle_button(ui, "Trim Working Sets").clicked() {
                            match purge_memory_list(MemoryCleanCommand::EmptyWorkingSets) {
                                Ok(()) => self.action_logs.push("Working sets reduzidos.".into()),
                                Err(e) => self.action_logs.push(format!("Trim erro: {e}")),
                            }
                        }
                        if subtle_button(ui, "MeasureSleep").clicked() {
                            self.sleep_bench = Some(measure_sleep_jitter(25));
                        }
                        if subtle_button(ui, "Reiniciar GPU").clicked() {
                            match hot_restart_gpu_driver() {
                                Ok(n) => self.action_logs.push(format!("Reiniciado(s) {n} adaptador(es).")),
                                Err(e) => self.action_logs.push(format!("GPU restart erro: {e}")),
                            }
                        }
                        if danger_button(ui, "Modo Foco (Matar Explorer)").clicked() {
                            let _ = kill_explorer();
                            self.action_logs.push("explorer.exe encerrado.".into());
                        }
                        if subtle_button(ui, "Reviver Explorer").clicked() {
                            let _ = launch_explorer();
                            self.action_logs.push("explorer.exe restaurado.".into());
                        }
                    });
                    if let Some(b) = &self.sleep_bench {
                        ui.add_space(6.0);
                        inset_box(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Sleep(1) [{}x]: média {:.3} ms | min {:.3} ms | máx {:.3} ms | jitter {:.3} ms",
                                    b.samples, b.avg_ms, b.min_ms, b.max_ms, b.jitter_stdev_ms
                                ))
                                .size(11.5)
                                .monospace()
                                .color(STATUS_OK),
                            );
                        });
                    }
                });

                card(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Daemons & Auto-Game Boost").size(14.0).strong().color(TEXT_PRIMARY));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if subtle_button(ui, "Salvar Config").clicked() {
                                let list: Vec<String> = self
                                    .watchlist_input
                                    .split(',')
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                self.telemetry.controls.set_watchlist(list);
                                let cfg = self.telemetry.controls.export_config();
                                match cfg.save() {
                                    Ok(()) => self.action_logs.push("Config salva em config.json.".into()),
                                    Err(e) => self.action_logs.push(format!("Erro config: {e}")),
                                }
                            }
                        });
                    });

                    ui.add_space(4.0);
                    let mut islc = self.telemetry.controls.islc_enabled.load(Ordering::Relaxed);
                    ui.horizontal(|ui| {
                        if pill_toggle(ui, &mut islc).changed() {
                            self.telemetry.controls.islc_enabled.store(islc, Ordering::Relaxed);
                        }
                        ui.label(format!("ISLC Auto-Purge Standby RAM ({} purgas)", snap.islc_purges));
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Limite livre (MB):").size(12.0).color(TEXT_MUTED));
                        if ui.add(egui::Slider::new(&mut self.islc_threshold_mb, 512..=8192)).changed() {
                            self.telemetry
                                .controls
                                .islc_free_threshold_mb
                                .store(self.islc_threshold_mb, Ordering::Relaxed);
                        }
                    });

                    let mut pb = self.telemetry.controls.probalance_enabled.load(Ordering::Relaxed);
                    ui.horizontal(|ui| {
                        if pill_toggle(ui, &mut pb).changed() {
                            self.telemetry.controls.probalance_enabled.store(pb, Ordering::Relaxed);
                        }
                        ui.label(format!("ProBalance Anti-Travamento ({} ações)", snap.probalance_restraints));
                    });

                    let mut tmr = self.telemetry.controls.timer_lock_enabled.load(Ordering::Relaxed);
                    ui.horizontal(|ui| {
                        if pill_toggle(ui, &mut tmr).changed() {
                            self.telemetry.controls.timer_lock_enabled.store(tmr, Ordering::Relaxed);
                        }
                        ui.label("Travar Timer 0.5 ms Manualmente");
                    });

                    let mut gb = self.telemetry.controls.game_boost_enabled.load(Ordering::Relaxed);
                    ui.horizontal(|ui| {
                        if pill_toggle(ui, &mut gb).changed() {
                            self.telemetry.controls.game_boost_enabled.store(gb, Ordering::Relaxed);
                        }
                        ui.label(format!("Auto-Game Boost ({} ativações)", snap.game_boosts_triggered));
                    });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Jogo .exe:").size(12.0).color(TEXT_MUTED));
                        ui.text_edit_singleline(&mut self.new_game_exe);
                        if subtle_button(ui, "+").clicked() && !self.new_game_exe.trim().is_empty() {
                            if !self.watchlist_input.is_empty() {
                                self.watchlist_input.push_str(", ");
                            }
                            self.watchlist_input.push_str(self.new_game_exe.trim());
                            self.new_game_exe.clear();
                        }
                    });
                    ui.label(RichText::new(format!("Watchlist: {}", self.watchlist_input)).size(11.0).color(TEXT_MUTED));
                });
            });
        });
    }

    fn render_catalog_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::Catalog,
                "Catálogo Completo (100 Ferramentas)",
                "Selecione em lote ou aplique individualmente com prévia Dry-Run e Rollback.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Aplicar Selecionadas").clicked() {
                    self.open_selected_modal(false);
                }
                if subtle_button(ui, "Reverter Selecionadas").clicked() {
                    self.open_selected_modal(true);
                }
                if subtle_button(ui, "Atualizar").clicked() {
                    self.refresh_states();
                }
            });
        });
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            let all_btn = subtle_or_active(ui, "Todos (100)", self.catalog_cat.is_none());
            if all_btn {
                self.catalog_cat = None;
            }
            for cat in TweakCategory::all() {
                if subtle_or_active(ui, cat.title(), self.catalog_cat == Some(*cat)) {
                    self.catalog_cat = Some(*cat);
                }
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Buscar:").color(TEXT_MUTED));
            ui.text_edit_singleline(&mut self.search_query);
            segmented_bar(
                ui,
                &mut self.risk_filter,
                &[
                    (RiskFilter::All, "Todos"),
                    (RiskFilter::Safe, "Seguro"),
                    (RiskFilter::Advanced, "Avançado"),
                    (RiskFilter::Extreme, "Extremo"),
                ],
            );
            if subtle_button(ui, "Selecionar Visíveis").clicked() {
                let q_sel = self.search_query.to_lowercase();
                for t in &self.tweaks {
                    let m = t.meta();
                    if let Some(c) = self.catalog_cat {
                        if m.category != c {
                            continue;
                        }
                    }
                    let risk_ok = match self.risk_filter {
                        RiskFilter::All => true,
                        RiskFilter::Safe => m.risk == RiskLevel::Safe,
                        RiskFilter::Advanced => m.risk == RiskLevel::Advanced,
                        RiskFilter::Extreme => m.risk == RiskLevel::Extreme,
                    };
                    let search_ok = q_sel.is_empty()
                        || m.name.to_lowercase().contains(&q_sel)
                        || m.summary.to_lowercase().contains(&q_sel);
                    if risk_ok && search_ok {
                        self.selected.insert(m.id);
                    }
                }
            }
            if subtle_button(ui, "Limpar").clicked() {
                self.selected.clear();
            }
        });
        ui.add_space(8.0);

        let q = self.search_query.to_lowercase();
        let metas: Vec<_> = self
            .tweaks
            .iter()
            .filter_map(|t| {
                let m = t.meta();
                if let Some(c) = self.catalog_cat {
                    if m.category != c {
                        return None;
                    }
                }
                let risk_ok = match self.risk_filter {
                    RiskFilter::All => true,
                    RiskFilter::Safe => m.risk == RiskLevel::Safe,
                    RiskFilter::Advanced => m.risk == RiskLevel::Advanced,
                    RiskFilter::Extreme => m.risk == RiskLevel::Extreme,
                };
                let search_ok = q.is_empty()
                    || m.name.to_lowercase().contains(&q)
                    || m.summary.to_lowercase().contains(&q);
                if risk_ok && search_ok {
                    Some((m, t.check_hardware_guard(&self.sys)))
                } else {
                    None
                }
            })
            .collect();

        let mut single_action: Option<(&'static str, bool)> = None;
        ScrollArea::vertical().show(ui, |ui| {
            for (m, guard) in metas {
                let state = self.states.get(m.id).cloned().unwrap_or(TweakState::NotApplied);
                let mut is_sel = self.selected.contains(m.id);
                let impact = impact_tag(m.category);

                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        if pill_toggle(ui, &mut is_sel).changed() {
                            if is_sel {
                                self.selected.insert(m.id);
                            } else {
                                self.selected.remove(m.id);
                            }
                        }
                        ui.label(
                            RichText::new(format!("#{:02}  {}", m.number, m.name))
                                .strong()
                                .size(13.5)
                                .color(TEXT_PRIMARY),
                        );
                        badge(ui, m.risk.label(), risk_color(m.risk));
                        badge(ui, impact, ACCENT_PRIMARY);

                        let s_col = match state {
                            TweakState::Applied => STATUS_OK,
                            TweakState::Partial => STATUS_WARN,
                            TweakState::NotApplied => TEXT_MUTED,
                            TweakState::Unsupported(_) => STATUS_DANGER,
                        };
                        badge(ui, state.label(), s_col);
                        if m.requires_reboot {
                            badge(ui, "REINÍCIO", TEXT_MUTED);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if subtle_button(ui, "Detalhes").clicked() {
                                self.expanded_id = if self.expanded_id == Some(m.id) {
                                    None
                                } else {
                                    Some(m.id)
                                };
                            }
                            if subtle_button(ui, "Reverter").clicked() {
                                single_action = Some((m.id, true));
                            }
                            if primary_button(ui, "Aplicar").clicked() {
                                single_action = Some((m.id, false));
                            }
                        });
                    });

                    ui.label(RichText::new(m.summary).size(12.0).color(TEXT_MUTED));
                    if let Some(g) = guard {
                        ui.label(RichText::new(format!("Guarda de Hardware: {g}")).size(11.5).color(STATUS_WARN));
                    }
                    if self.expanded_id == Some(m.id) {
                        if let Some(w) = m.warning {
                            ui.label(RichText::new(format!("Aviso: {w}")).size(11.5).color(STATUS_DANGER));
                        }
                        if let Some(tw) = self.tweaks.iter().find(|t| t.meta().id == m.id) {
                            inset_box(ui, |ui| {
                                for d in tw.plan_apply(&self.sys) {
                                    ui.label(
                                        RichText::new(format!("{} : {} -> {}", d.target, d.before, d.after))
                                            .size(11.0)
                                            .monospace()
                                            .color(TEXT_SECONDARY),
                                    );
                                }
                            });
                        }
                    }
                });
                ui.add_space(4.0);
            }
        });
        if let Some((id, rev)) = single_action {
            self.open_single_tweak_modal(id, rev);
        }
    }
}

fn subtle_or_active(ui: &mut Ui, label: &str, active: bool) -> bool {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(11.5)
            .strong()
            .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
    )
    .fill(if active { ACCENT_PRIMARY } else { BG_SURFACE_ALT })
    .stroke(Stroke::new(
        1.0_f32,
        if active { ACCENT_PRIMARY } else { BORDER_HAIRLINE },
    ))
    .rounding(Rounding::same(6.0));
    ui.add(btn).clicked()
}

pub fn impact_tag(cat: TweakCategory) -> &'static str {
    match cat {
        TweakCategory::DebloatAi => "+RAM / PRIVACIDADE",
        TweakCategory::KernelRam => "+RAM / -LATÊNCIA",
        TweakCategory::GpuDisplay => "+FPS / DISPLAY",
        TweakCategory::Network => "-PING / REDE",
        TweakCategory::InputUsb => "-INPUT LAG",
        TweakCategory::StorageBoot => "+DISCO / BOOT",
        TweakCategory::SystemSafety => "SISTEMA / GUARD",
        TweakCategory::RegeditKernelUi => "REGEDIT KERNEL / UI",
        TweakCategory::RegeditNetStorage => "REGEDIT AFD / NVME",
        TweakCategory::LinuxLeanDeep => "LINUX-LEAN / ETW",
    }
}

#[allow(dead_code)]
fn _keep_imports(_: (Color32, fn(&mut Ui, &str) -> egui::Response)) {
    let _ = (BG_SURFACE, BORDER_STRONG);
}
