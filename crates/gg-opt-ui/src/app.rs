use crate::panels::risk_color;
use crate::theme::{
    ACCENT_CYAN, BG_CARD, BG_SIDEBAR, BORDER_SUBTLE, STATUS_ADV, STATUS_EXTREME, STATUS_SAFE,
    TEXT_MUTED,
};
use crate::widgets::{badge, pill_toggle, score_bar};
use egui::{Align, Color32, Layout, RichText, ScrollArea, Ui};
use egui_plot::{Line, Plot, PlotPoints};
use gg_opt_core::{
    ApplyResult, DiffItem, ProfileTier, RiskLevel, SnapshotEngine, SnapshotSummary, Tweak,
    TweakCategory, TweakState,
};
use gg_opt_sysinfo::{detect_system_context, SystemContext};
use gg_opt_telemetry::TelemetryService;
use gg_opt_tweaks::m4_network::DnsBenchmarkEntry;
use gg_opt_tweaks::{all_tweaks, tweaks_for_profile};
use gg_opt_win32::cleaner::{CleanResult, JunkCategory};
use gg_opt_win32::ddcci::PhysicalMonitorControl;
use gg_opt_win32::display_edid::{
    clear_edid_override, hot_restart_gpu_driver, read_active_monitors_edid, MonitorInfo,
};
use gg_opt_win32::exterminator::{bad_process_catalog, BadProcessTarget};
use gg_opt_win32::managers::{AppxItem, ServiceItem, StartupItem};
use gg_opt_win32::memory_timer::{
    measure_sleep_jitter, purge_memory_list, MemoryCleanCommand, SleepBenchmarkResult,
};
use gg_opt_win32::pci_msi::PciDeviceMsiInfo;
use gg_opt_win32::process::{
    kill_explorer, launch_explorer, list_processes_detailed, DetailedProcess,
};
use gg_opt_win32::restore::create_restore_point;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Exterminator,
    DeepRegedit,
    Processes,
    Cleaner,
    Managers,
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

pub struct GgOptApp {
    pub sys: SystemContext,
    pub telemetry: TelemetryService,
    pub tweaks: Vec<Box<dyn Tweak>>,
    pub states: HashMap<&'static str, TweakState>,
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
    pub regedit_filter_cat: Option<TweakCategory>,

    // Snapshots
    pub snapshots: Vec<SnapshotSummary>,
}

impl GgOptApp {
    pub fn new() -> Self {
        let sys = detect_system_context();
        let telemetry = TelemetryService::start();
        let cfg = telemetry.controls.export_config();
        let tweaks = all_tweaks();
        let monitors = read_active_monitors_edid();
        let first_mon = monitors.first();

        let mut app = Self {
            sys,
            telemetry,
            tweaks,
            states: HashMap::new(),
            selected: HashSet::new(),
            active_tab: NavTab::Dashboard,
            catalog_cat: None,
            search_query: String::new(),
            risk_filter: RiskFilter::All,
            expanded_id: None,
            pending_modal: None,
            active_execution: None,
            applying: false,
            action_logs: vec!["GG-OPT v3.0 Mega Suite pronto. 100 ferramentas carregadas.".into()],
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
            regedit_filter_cat: None,
            snapshots: SnapshotEngine::list_snapshots(),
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
        for t in &self.tweaks {
            let id = t.meta().id;
            let st = t.detect(&self.sys);
            self.states.insert(id, st);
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
        if let Some(exec) = &mut self.active_execution {
            while let Ok(ev) = exec.rx.try_recv() {
                match ev {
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
                }
            }
        }
        if finished_now {
            self.applying = false;
            if let Some((ok, fail)) = log_summary {
                self.action_logs
                    .push(format!("Concluído: {ok} OK, {fail} avisos/erros."));
            }
            self.refresh_states();
            self.snapshots = SnapshotEngine::list_snapshots();
        }

        if let Some(rx) = &self.junk_scan_rx {
            if let Ok(cats) = rx.try_recv() {
                self.selected_junk = cats.iter().filter(|c| c.size_bytes > 0).map(|c| c.id.clone()).collect();
                self.junk_categories = cats;
                self.junk_scan_rx = None;
                self.action_logs.push("Scan de limpeza concluído.".into());
            }
        }

        if let Some(rx) = &self.junk_clean_rx {
            if let Ok(res) = rx.try_recv() {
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
        }

        if let Some(rx) = &self.appx_rx {
            if let Ok(items) = rx.try_recv() {
                self.appx_items = items;
                self.appx_rx = None;
            }
        }

        if let Some(rx) = &self.dns_rx {
            if let Ok(entries) = rx.try_recv() {
                self.dns_results = entries;
                self.dns_rx = None;
                self.action_logs.push("Benchmark DNS concluído.".into());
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
                    .push("Watchdog 15s expirou — EDID_OVERRIDE revertido com segurança.".into());
            }
        }
    }
}

impl eframe::App for GgOptApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();
        if self.applying {
            ctx.request_repaint_after(Duration::from_millis(80));
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        // Top Header
        egui::TopBottomPanel::top("top_bar")
            .exact_height(48.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("GG-OPT")
                            .size(21.0)
                            .strong()
                            .color(ACCENT_CYAN),
                    );
                    badge(ui, "v3.0 MEGA", ACCENT_CYAN);
                    ui.label(
                        RichText::new("Otimizador Nativo Windows (Leveza Linux)")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.sys.is_admin {
                            badge(ui, "ADMIN ATIVO", STATUS_SAFE);
                        } else {
                            badge(ui, "SOMENTE LEITURA (SEM ADMIN)", STATUS_ADV);
                        }
                        ui.label(
                            RichText::new(format!(
                                "Win{} {} | {} GB RAM | {} | {}",
                                if self.sys.is_win11 { "11" } else { "10" },
                                self.sys.os_build,
                                self.sys.total_ram_gb,
                                self.sys.gpu_vendor.label(),
                                if self.sys.is_laptop { "Notebook" } else { "Desktop" }
                            ))
                            .size(12.0)
                            .color(TEXT_MUTED),
                        );
                    });
                });
            });

        // Left Sidebar
        egui::SidePanel::left("sidebar")
            .exact_width(232.0)
            .show(ctx, |ui| {
                egui::Frame::none().fill(BG_SIDEBAR).show(ui, |ui| {
                    ui.add_space(6.0);
                    let (score_pct, applied, total) = self.optimization_score_pct();
                    score_bar(ui, score_pct, &format!("Score ({applied}/{total})"));
                    ui.separator();

                    nav_btn(ui, &mut self.active_tab, NavTab::Dashboard, "Dashboard & Game Boost");
                    nav_btn(ui, &mut self.active_tab, NavTab::Exterminator, "Exterminador IFEO (18)");
                    nav_btn(ui, &mut self.active_tab, NavTab::DeepRegedit, "Regedit Profundo (#57-#100)");
                    nav_btn(ui, &mut self.active_tab, NavTab::Processes, "Processos & Killer Ao Vivo");
                    nav_btn(ui, &mut self.active_tab, NavTab::Cleaner, "Limpeza Profunda (GB)");
                    nav_btn(ui, &mut self.active_tab, NavTab::Managers, "AppX, Serviços & Startup");
                    nav_btn(ui, &mut self.active_tab, NavTab::DisplayOc, "GPU, Monitor OC & DDC/CI");
                    nav_btn(ui, &mut self.active_tab, NavTab::PciNetwork, "PCIe MSI, Afinidade & DNS");
                    nav_btn(ui, &mut self.active_tab, NavTab::Catalog, "Catálogo 100 Ferramentas");
                    let snap_n = self.snapshots.len();
                    nav_btn(
                        ui,
                        &mut self.active_tab,
                        NavTab::Snapshots,
                        &format!("Snapshots & Rollback ({snap_n})"),
                    );

                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(RichText::new("Log de Atividade").size(11.0).color(TEXT_MUTED));
                    ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                        for line in self.action_logs.iter().rev().take(18) {
                            ui.label(RichText::new(line).size(11.0).color(TEXT_MUTED));
                        }
                    });
                });
            });

        // Main Workspace
        egui::CentralPanel::default().show(ctx, |ui| match self.active_tab {
            NavTab::Dashboard => self.render_dashboard(ui),
            NavTab::Exterminator => self.render_exterminator_tab(ui),
            NavTab::DeepRegedit => self.render_deep_regedit_tab(ui),
            NavTab::Processes => self.render_processes_tab(ui),
            NavTab::Cleaner => self.render_cleaner_tab(ui),
            NavTab::Managers => self.render_managers_tab(ui),
            NavTab::DisplayOc => self.render_display_oc_tab(ui),
            NavTab::PciNetwork => self.render_pci_network_tab(ui),
            NavTab::Catalog => self.render_catalog_tab(ui),
            NavTab::Snapshots => self.render_snapshots_tab(ui),
        });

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
                            "Manter novo timing? Revertendo automaticamente em {secs}s..."
                        ))
                        .size(16.0)
                        .color(STATUS_ADV),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Manter Timing Atual").clicked() {
                            self.oc_watchdog = None;
                            self.action_logs.push("Timing do monitor confirmado.".into());
                        }
                        if ui.button("Reverter Agora").clicked() {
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
                .default_width(780.0)
                .default_height(480.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Prévia Dry-Run ({} operações). Confira antes de executar:",
                            modal.items.len()
                        ))
                        .color(TEXT_MUTED),
                    );
                    ui.separator();
                    ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                        for item in &modal.items {
                            egui::Frame::none()
                                .fill(BG_CARD)
                                .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .inner_margin(6.0)
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&item.target).strong());
                                    ui.label(
                                        RichText::new(format!("  {}  ->  {}", item.before, item.after))
                                            .size(12.0)
                                            .color(ACCENT_CYAN),
                                    );
                                });
                        }
                    });
                    ui.separator();
                    if !modal.is_revert {
                        ui.checkbox(
                            &mut modal.create_restore_point,
                            "Criar Ponto de Restauração do Windows + Snapshot JSON/.reg antes de aplicar",
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!self.applying, egui::Button::new("Confirmar e Executar"))
                            .clicked()
                        {
                            trigger_apply = Some(PendingModal {
                                title: modal.title.clone(),
                                is_revert: modal.is_revert,
                                items: modal.items.clone(),
                                create_restore_point: modal.create_restore_point,
                            });
                            close_modal = true;
                        }
                        if ui.button("Cancelar").clicked() {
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
                .default_width(760.0)
                .default_height(460.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    let denom = exec.total.max(1) as f32;
                    let frac = (exec.completed as f32 / denom).clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(format!(
                                "{} / {} operações ({:.0}%)",
                                exec.completed,
                                exec.total,
                                frac * 100.0
                            ))
                            .animate(!exec.finished),
                    );
                    ui.label(RichText::new(&exec.current_stage).size(12.5).color(ACCENT_CYAN));
                    ui.horizontal(|ui| {
                        if exec.finished {
                            badge(ui, "CONCLUÍDO", STATUS_SAFE);
                        } else {
                            badge(ui, "EM ANDAMENTO...", STATUS_ADV);
                        }
                        badge(ui, &format!("OK: {}", exec.ok_count), STATUS_SAFE);
                        badge(
                            ui,
                            &format!("Avisos/Erros: {}", exec.fail_count),
                            if exec.fail_count > 0 { STATUS_ADV } else { TEXT_MUTED },
                        );
                        ui.checkbox(&mut exec.only_errors, "Mostrar apenas Avisos/Erros");
                    });
                    ui.separator();

                    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        for r in &exec.results {
                            if exec.only_errors && r.success {
                                continue;
                            }
                            let (tag, col) = if r.success {
                                ("[OK]", STATUS_SAFE)
                            } else {
                                ("[AVISO]", STATUS_ADV)
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(tag).strong().size(11.5).color(col));
                                ui.label(RichText::new(&r.target).strong().size(12.0));
                                ui.label(RichText::new(&r.message).size(11.5).color(TEXT_MUTED));
                            });
                        }
                    });

                    ui.separator();
                    if exec.finished {
                        ui.label(
                            RichText::new(
                                "Recomendado reiniciar o Windows para aplicar por completo as mudanças de Kernel, Registro e Serviços.",
                            )
                            .size(12.0)
                            .color(STATUS_ADV),
                        );
                    }
                    if ui
                        .add_enabled(exec.finished, egui::Button::new("Fechar Relatório"))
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
        ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Cockpit de Performance & Auto-Game Boost");
                if let Some(game) = &snap.active_game {
                    badge(ui, &format!("GAME BOOST ATIVO: {game}"), STATUS_SAFE);
                } else {
                    badge(ui, "Aguardando jogo", TEXT_MUTED);
                }
            });
            ui.label(
                RichText::new(format!("Processador: {}", self.sys.cpu_name))
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
            ui.add_space(6.0);

            ui.columns(4, |cols| {
                self.kpi_card(&mut cols[0], "Uso de CPU", &format!("{:.1}%", snap.cpu_usage_pct), ACCENT_CYAN);
                self.kpi_card(
                    &mut cols[1],
                    "RAM Usada / Livre",
                    &format!("{:.1} / {:.1} GB ({:.1} GB livre)", snap.ram_used_gb, snap.ram_total_gb, snap.ram_avail_gb),
                    STATUS_SAFE,
                );
                self.kpi_card(
                    &mut cols[2],
                    "Resolução do Timer",
                    &format!("{:.3} ms", snap.timer_res_ms),
                    STATUS_ADV,
                );
                self.kpi_card(
                    &mut cols[3],
                    "Processos Ativos",
                    &format!("{}", snap.process_count),
                    Color32::WHITE,
                );
            });

            ui.add_space(8.0);

            ui.columns(2, |cols| {
                egui::Frame::none().fill(BG_CARD).inner_margin(8.0).show(&mut cols[0], |ui| {
                    ui.label("Histórico de CPU (%)");
                    let pts: PlotPoints = snap.history_cpu.iter().enumerate().map(|(i, v)| [i as f64, *v]).collect();
                    Plot::new("cpu_plot_v2")
                        .height(115.0)
                        .include_y(0.0)
                        .include_y(100.0)
                        .show_axes([false, true])
                        .show(ui, |plot_ui| {
                            plot_ui.line(Line::new(pts).color(ACCENT_CYAN));
                        });
                });

                egui::Frame::none().fill(BG_CARD).inner_margin(8.0).show(&mut cols[1], |ui| {
                    ui.label("Histórico de RAM (%)");
                    let pts: PlotPoints = snap.history_ram.iter().enumerate().map(|(i, v)| [i as f64, *v]).collect();
                    Plot::new("ram_plot_v2")
                        .height(115.0)
                        .include_y(0.0)
                        .include_y(100.0)
                        .show_axes([false, true])
                        .show(ui, |plot_ui| {
                            plot_ui.line(Line::new(pts).color(STATUS_SAFE));
                        });
                });
            });

            ui.add_space(10.0);

            egui::Frame::none().fill(BG_CARD).inner_margin(10.0).show(ui, |ui| {
                ui.label(RichText::new("Perfis 1-Clique (Sempre com Prévia Dry-Run + Snapshot)").strong());
                ui.horizontal_wrapped(|ui| {
                    for p in ProfileTier::all() {
                        let count = tweaks_for_profile(*p).len();
                        let label = format!("Perfil {} ({count} ferramentas)", p.label());
                        if ui.button(label).clicked() {
                            self.open_profile_modal(*p);
                        }
                    }
                });
            });

            ui.add_space(8.0);

            ui.columns(2, |cols| {
                egui::Frame::none().fill(BG_CARD).inner_margin(10.0).show(&mut cols[0], |ui| {
                    ui.label(RichText::new("Ações Nativas Instantâneas").strong());
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Purgar Standby RAM").clicked() {
                            match purge_memory_list(MemoryCleanCommand::PurgeStandbyList) {
                                Ok(()) => self.action_logs.push("Standby List purgada!".into()),
                                Err(e) => self.action_logs.push(format!("Standby erro: {e}")),
                            }
                        }
                        if ui.button("Trim Working Sets").clicked() {
                            match purge_memory_list(MemoryCleanCommand::EmptyWorkingSets) {
                                Ok(()) => self.action_logs.push("Working sets reduzidos!".into()),
                                Err(e) => self.action_logs.push(format!("Trim erro: {e}")),
                            }
                        }
                        if ui.button("MeasureSleep Jitter").clicked() {
                            self.sleep_bench = Some(measure_sleep_jitter(25));
                        }
                        if ui.button("Reiniciar Driver GPU").clicked() {
                            match hot_restart_gpu_driver() {
                                Ok(n) => self.action_logs.push(format!("Reiniciado(s) {n} adaptador(es) GPU.")),
                                Err(e) => self.action_logs.push(format!("Erro GPU restart: {e}")),
                            }
                        }
                        if ui.button("Modo Foco: Matar explorer.exe").clicked() {
                            let _ = kill_explorer();
                            self.action_logs.push("explorer.exe encerrado (use Reviver Explorer quando sair do jogo).".into());
                        }
                        if ui.button("Reviver explorer.exe").clicked() {
                            let _ = launch_explorer();
                            self.action_logs.push("explorer.exe reiniciado.".into());
                        }
                    });
                    if let Some(b) = &self.sleep_bench {
                        ui.label(
                            RichText::new(format!(
                                "Sleep(1) ({} amostras): média {:.3} ms | min {:.3} ms | máx {:.3} ms | jitter {:.3} ms",
                                b.samples, b.avg_ms, b.min_ms, b.max_ms, b.jitter_stdev_ms
                            ))
                            .size(12.0)
                            .color(ACCENT_CYAN),
                        );
                    }
                });

                egui::Frame::none().fill(BG_CARD).inner_margin(10.0).show(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Daemons Residentes & Auto-Game Boost").strong());
                        if ui.small_button("Salvar Config").clicked() {
                            let list: Vec<String> = self
                                .watchlist_input
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            self.telemetry.controls.set_watchlist(list);
                            let cfg = self.telemetry.controls.export_config();
                            match cfg.save() {
                                Ok(()) => self.action_logs.push("Configuração salva em ProgramData\\GG-OPT\\config.json.".into()),
                                Err(e) => self.action_logs.push(format!("Erro ao salvar config: {e}")),
                            }
                        }
                    });

                    let mut islc = self.telemetry.controls.islc_enabled.load(Ordering::Relaxed);
                    ui.horizontal(|ui| {
                        if pill_toggle(ui, &mut islc).changed() {
                            self.telemetry.controls.islc_enabled.store(islc, Ordering::Relaxed);
                        }
                        ui.label(format!("ISLC Auto-Purge Standby RAM (purgas: {})", snap.islc_purges));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Limite RAM livre (MB):");
                        if ui.add(egui::Slider::new(&mut self.islc_threshold_mb, 512..=8192)).changed() {
                            self.telemetry.controls.islc_free_threshold_mb.store(self.islc_threshold_mb, Ordering::Relaxed);
                        }
                    });

                    let mut pb = self.telemetry.controls.probalance_enabled.load(Ordering::Relaxed);
                    ui.horizontal(|ui| {
                        if pill_toggle(ui, &mut pb).changed() {
                            self.telemetry.controls.probalance_enabled.store(pb, Ordering::Relaxed);
                        }
                        ui.label(format!("ProBalance Anti-Travamento CPU (ações: {})", snap.probalance_restraints));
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
                        ui.label(format!("Auto-Game Boost ao abrir jogo (ativados: {})", snap.game_boosts_triggered));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Adicionar .exe:");
                        ui.text_edit_singleline(&mut self.new_game_exe);
                        if ui.small_button("+").clicked() && !self.new_game_exe.trim().is_empty() {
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

    fn kpi_card(&self, ui: &mut Ui, title: &str, value: &str, color: Color32) {
        egui::Frame::none()
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.label(RichText::new(title).size(11.0).color(TEXT_MUTED));
                ui.label(RichText::new(value).size(16.0).strong().color(color));
            });
    }

    fn render_catalog_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Catálogo Mestre (100 Ferramentas Nativas)");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Prévia & Aplicar Selecionadas").clicked() {
                    self.open_selected_modal(false);
                }
                if ui.button("Reverter Selecionadas").clicked() {
                    self.open_selected_modal(true);
                }
                if ui.button("Atualizar Status").clicked() {
                    self.refresh_states();
                }
            });
        });

        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.catalog_cat.is_none(), "Todos (100)").clicked() {
                self.catalog_cat = None;
            }
            for cat in TweakCategory::all() {
                if ui
                    .selectable_label(self.catalog_cat == Some(*cat), cat.title())
                    .clicked()
                {
                    self.catalog_cat = Some(*cat);
                }
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Buscar:");
            ui.text_edit_singleline(&mut self.search_query);
            for (rf, lbl) in [
                (RiskFilter::All, "Todos"),
                (RiskFilter::Safe, "Seguro"),
                (RiskFilter::Advanced, "Avançado"),
                (RiskFilter::Extreme, "Extremo"),
            ] {
                if ui.selectable_label(self.risk_filter == rf, lbl).clicked() {
                    self.risk_filter = rf;
                }
            }
            if ui.button("Selecionar Visíveis").clicked() {
                for t in &self.tweaks {
                    let m = t.meta();
                    if self.catalog_cat.is_none() || self.catalog_cat == Some(m.category) {
                        self.selected.insert(m.id);
                    }
                }
            }
            if ui.button("Limpar Seleção").clicked() {
                self.selected.clear();
            }
        });
        ui.separator();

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

                egui::Frame::none()
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if pill_toggle(ui, &mut is_sel).changed() {
                                if is_sel {
                                    self.selected.insert(m.id);
                                } else {
                                    self.selected.remove(m.id);
                                }
                            }
                            ui.label(RichText::new(format!("#{:02} {}", m.number, m.name)).strong().size(13.5));
                            badge(ui, m.risk.label(), risk_color(m.risk));
                            badge(ui, impact, ACCENT_CYAN);

                            let s_col = match state {
                                TweakState::Applied => STATUS_SAFE,
                                TweakState::Partial => STATUS_ADV,
                                TweakState::NotApplied => TEXT_MUTED,
                                TweakState::Unsupported(_) => STATUS_EXTREME,
                            };
                            badge(ui, state.label(), s_col);
                            if m.requires_reboot {
                                badge(ui, "REINÍCIO", TEXT_MUTED);
                            }

                            if ui.small_button("Aplicar").clicked() {
                                single_action = Some((m.id, false));
                            }
                            if ui.small_button("Reverter").clicked() {
                                single_action = Some((m.id, true));
                            }
                            if ui.small_button("Detalhes").clicked() {
                                self.expanded_id = if self.expanded_id == Some(m.id) {
                                    None
                                } else {
                                    Some(m.id)
                                };
                            }
                        });

                        ui.label(RichText::new(m.summary).size(12.0).color(TEXT_MUTED));
                        if let Some(g) = guard {
                            ui.label(RichText::new(format!("Guarda de Hardware: {g}")).size(12.0).color(STATUS_ADV));
                        }
                        if self.expanded_id == Some(m.id) {
                            if let Some(w) = m.warning {
                                ui.label(RichText::new(format!("Aviso: {w}")).size(12.0).color(STATUS_EXTREME));
                            }
                            if let Some(tw) = self.tweaks.iter().find(|t| t.meta().id == m.id) {
                                for d in tw.plan_apply(&self.sys) {
                                    ui.label(
                                        RichText::new(format!("  {} : {} -> {}", d.target, d.before, d.after))
                                            .size(11.0)
                                            .color(ACCENT_CYAN),
                                    );
                                }
                            }
                        }
                    });
            }
        });
        if let Some((id, rev)) = single_action {
            self.open_single_tweak_modal(id, rev);
        }
    }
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

fn nav_btn(ui: &mut Ui, active_tab: &mut NavTab, tab: NavTab, label: &str) {
    let active = *active_tab == tab;
    let text = if active {
        RichText::new(label).strong().color(ACCENT_CYAN)
    } else {
        RichText::new(label).color(Color32::LIGHT_GRAY)
    };
    if ui.selectable_label(active, text).clicked() {
        *active_tab = tab;
    }
}
