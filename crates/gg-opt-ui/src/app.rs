use crate::theme::{
    ACCENT_CYAN, BG_CARD, BG_SIDEBAR, BORDER_SUBTLE, STATUS_ADV, STATUS_EXTREME, STATUS_SAFE,
    TEXT_MUTED,
};
use egui::{Align, Color32, Layout, RichText, ScrollArea, Ui};
use egui_plot::{Line, Plot, PlotPoints};
use gg_opt_core::{
    ApplyResult, DiffItem, ProfileTier, RiskLevel, SnapshotEngine, SnapshotSummary, Tweak,
    TweakCategory, TweakState,
};
use gg_opt_sysinfo::{detect_system_context, SystemContext};
use gg_opt_telemetry::TelemetryService;
use gg_opt_tweaks::m4_network::{benchmark_dns_servers, DnsBenchmarkEntry};
use gg_opt_tweaks::m5_input_usb::{scan_pci_msi_devices, PciMsiDevice};
use gg_opt_tweaks::{all_tweaks, tweaks_for_profile};
use gg_opt_win32::display_edid::{
    build_edid_override_block, calculate_cvt_rb2, calculate_qft_lvt, clear_edid_override,
    hot_restart_gpu_driver, read_active_monitors_edid, write_edid_override, MonitorInfo,
};
use gg_opt_win32::memory_timer::{
    measure_sleep_jitter, purge_memory_list, MemoryCleanCommand, SleepBenchmarkResult,
};
use gg_opt_win32::restore::create_restore_point;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Dashboard,
    Category(TweakCategory),
    Snapshots,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RiskFilter {
    All,
    Safe,
    Advanced,
    Extreme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OcCalcMode {
    CvtRb2,
    QftLvt,
}

struct PendingModal {
    title: String,
    is_revert: bool,
    items: Vec<DiffItem>,
    create_restore_point: bool,
}

struct MonitorWatchdog {
    device_params_path: String,
    expires_at: Instant,
}

pub struct GgOptApp {
    sys: SystemContext,
    telemetry: TelemetryService,
    tweaks: Vec<Box<dyn Tweak>>,
    states: HashMap<&'static str, TweakState>,
    selected: HashSet<&'static str>,

    active_tab: NavTab,
    search_query: String,
    risk_filter: RiskFilter,
    expanded_id: Option<&'static str>,

    // Modal & background execution
    pending_modal: Option<PendingModal>,
    apply_rx: Option<Receiver<Vec<ApplyResult>>>,
    applying: bool,
    action_logs: Vec<String>,

    // Dashboard interactive states
    sleep_bench: Option<SleepBenchmarkResult>,
    islc_threshold_mb: u32,

    // Module 3 Monitor OC state
    monitors: Vec<MonitorInfo>,
    selected_monitor_idx: usize,
    oc_width: u32,
    oc_height: u32,
    oc_native_hz: f64,
    oc_target_hz: f64,
    oc_mode: OcCalcMode,
    oc_watchdog: Option<MonitorWatchdog>,

    // Module 4 DNS bench state
    dns_results: Vec<DnsBenchmarkEntry>,
    dns_rx: Option<Receiver<Vec<DnsBenchmarkEntry>>>,

    // Module 5 PCI MSI scan state
    pci_devices: Vec<PciMsiDevice>,

    // Module 7 Snapshots
    snapshots: Vec<SnapshotSummary>,
}

impl GgOptApp {
    pub fn new() -> Self {
        let sys = detect_system_context();
        let telemetry = TelemetryService::start();
        let tweaks = all_tweaks();
        let mut app = Self {
            sys,
            telemetry,
            tweaks,
            states: HashMap::new(),
            selected: HashSet::new(),
            active_tab: NavTab::Dashboard,
            search_query: String::new(),
            risk_filter: RiskFilter::All,
            expanded_id: None,
            pending_modal: None,
            apply_rx: None,
            applying: false,
            action_logs: vec!["GG-OPT ready. Zero changes made until you confirm.".into()],
            sleep_bench: None,
            islc_threshold_mb: 2048,
            monitors: read_active_monitors_edid(),
            selected_monitor_idx: 0,
            oc_width: 1920,
            oc_height: 1080,
            oc_native_hz: 144.0,
            oc_target_hz: 165.0,
            oc_mode: OcCalcMode::CvtRb2,
            oc_watchdog: None,
            dns_results: Vec::new(),
            dns_rx: None,
            pci_devices: Vec::new(),
            snapshots: SnapshotEngine::list_snapshots(),
        };
        app.refresh_states();
        app
    }

    fn refresh_states(&mut self) {
        self.states.clear();
        for t in &self.tweaks {
            let id = t.meta().id;
            let st = t.detect(&self.sys);
            self.states.insert(id, st);
        }
    }

    fn open_profile_modal(&mut self, profile: ProfileTier) {
        let matching = tweaks_for_profile(profile);
        let mut items = Vec::new();
        for t in &matching {
            items.extend(t.plan_apply(&self.sys));
        }
        self.pending_modal = Some(PendingModal {
            title: format!("Apply Profile: {}", profile.label()),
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
            self.action_logs
                .push("No tweaks selected for preview.".into());
            return;
        }
        self.pending_modal = Some(PendingModal {
            title: if is_revert {
                "Preview Revert Selected".into()
            } else {
                "Preview Apply Selected".into()
            },
            is_revert,
            items,
            create_restore_point: !is_revert,
        });
    }

    fn execute_modal(&mut self, modal: PendingModal) {
        self.applying = true;
        let (tx, rx) = mpsc::channel();
        self.apply_rx = Some(rx);
        self.action_logs
            .push(format!("Starting: {} ({} ops)...", modal.title, modal.items.len()));

        std::thread::spawn(move || {
            let mut results = Vec::new();
            if modal.create_restore_point {
                match create_restore_point(&format!("GG-OPT {}", modal.title)) {
                    Ok(()) => results.push(ApplyResult {
                        target: "System Restore Point".into(),
                        success: true,
                        message: "Created restore point".into(),
                    }),
                    Err(e) => results.push(ApplyResult {
                        target: "System Restore Point".into(),
                        success: false,
                        message: format!("Skipped/failed: {e}"),
                    }),
                }
            }
            if !modal.is_revert {
                match SnapshotEngine::create_snapshot(&modal.title, &modal.items) {
                    Ok(m) => results.push(ApplyResult {
                        target: "GG-OPT Snapshot".into(),
                        success: true,
                        message: format!("Saved {} ({} entries)", m.id, m.entries.len()),
                    }),
                    Err(e) => results.push(ApplyResult {
                        target: "GG-OPT Snapshot".into(),
                        success: false,
                        message: format!("Snapshot warning: {e}"),
                    }),
                }
            }
            results.extend(SnapshotEngine::apply_plan(&modal.items));
            let _ = tx.send(results);
        });
    }

    fn poll_background(&mut self) {
        if let Some(rx) = &self.apply_rx {
            if let Ok(results) = rx.try_recv() {
                let ok_count = results.iter().filter(|r| r.success).count();
                let fail_count = results.len() - ok_count;
                self.action_logs.push(format!(
                    "Finished batch: {ok_count} succeeded, {fail_count} failed/warnings."
                ));
                for r in results.into_iter().take(12) {
                    let prefix = if r.success { "[OK]" } else { "[WARN]" };
                    self.action_logs
                        .push(format!("  {prefix} {}: {}", r.target, r.message));
                }
                self.applying = false;
                self.apply_rx = None;
                self.refresh_states();
                self.snapshots = SnapshotEngine::list_snapshots();
            }
        }

        if let Some(rx) = &self.dns_rx {
            if let Ok(entries) = rx.try_recv() {
                self.dns_results = entries;
                self.dns_rx = None;
                self.action_logs.push("DNS latency benchmark complete.".into());
            }
        }

        // 15-second Monitor OC auto-revert watchdog
        if let Some(wd) = &self.oc_watchdog {
            if Instant::now() >= wd.expires_at {
                let path = wd.device_params_path.clone();
                self.oc_watchdog = None;
                let _ = clear_edid_override(&path);
                let _ = hot_restart_gpu_driver();
                self.monitors = read_active_monitors_edid();
                self.action_logs
                    .push("Monitor OC watchdog expired (15s) — reverted EDID_OVERRIDE safely.".into());
            }
        }
    }
}

impl eframe::App for GgOptApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();
        ctx.request_repaint_after(Duration::from_millis(500));

        // Top Header Bar
        egui::TopBottomPanel::top("top_bar")
            .exact_height(46.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("GG-OPT")
                            .size(20.0)
                            .strong()
                            .color(ACCENT_CYAN),
                    );
                    ui.label(
                        RichText::new("v1.0  |  Linux-Lean Windows Optimizer")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let admin_badge = if self.sys.is_admin {
                            RichText::new("ADMIN").color(STATUS_SAFE).strong()
                        } else {
                            RichText::new("READ-ONLY (NO ADMIN)").color(STATUS_ADV).strong()
                        };
                        ui.label(admin_badge);
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "Win{} Build {} | {} GB RAM | {} | {}",
                                if self.sys.is_win11 { "11" } else { "10" },
                                self.sys.os_build,
                                self.sys.total_ram_gb,
                                self.sys.gpu_vendor.label(),
                                if self.sys.is_laptop { "Laptop" } else { "Desktop" }
                            ))
                            .size(12.0)
                            .color(TEXT_MUTED),
                        );
                    });
                });
            });

        // Left Sidebar
        egui::SidePanel::left("sidebar")
            .exact_width(220.0)
            .show(ctx, |ui| {
                egui::Frame::none().fill(BG_SIDEBAR).show(ui, |ui| {
                    ui.add_space(8.0);
                    nav_button(ui, &mut self.active_tab, NavTab::Dashboard, "Dashboard & Daemons");
                    ui.separator();
                    ui.label(RichText::new("7 MODULES (56 TOOLS)").size(11.0).color(TEXT_MUTED));
                    for cat in TweakCategory::all() {
                        let count = self
                            .tweaks
                            .iter()
                            .filter(|t| t.meta().category == *cat)
                            .count();
                        nav_button(
                            ui,
                            &mut self.active_tab,
                            NavTab::Category(*cat),
                            &format!("{} ({count})", cat.title()),
                        );
                    }
                    ui.separator();
                    let snap_count = self.snapshots.len();
                    nav_button(
                        ui,
                        &mut self.active_tab,
                        NavTab::Snapshots,
                        &format!("Snapshots & Rollback ({snap_count})"),
                    );

                    ui.add_space(16.0);
                    ui.separator();
                    ui.label(RichText::new("Activity Log").size(11.0).color(TEXT_MUTED));
                    ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        for line in self.action_logs.iter().rev().take(15) {
                            ui.label(RichText::new(line).size(11.0).color(TEXT_MUTED));
                        }
                    });
                });
            });

        // Main Panel
        egui::CentralPanel::default().show(ctx, |ui| {
            match self.active_tab {
                NavTab::Dashboard => self.render_dashboard(ui),
                NavTab::Category(cat) => self.render_category(ui, cat),
                NavTab::Snapshots => self.render_snapshots(ui),
            }
        });

        // 15s Monitor OC Watchdog Banner Modal
        if let Some((expires_at, dev_path)) = self
            .oc_watchdog
            .as_ref()
            .map(|w| (w.expires_at, w.device_params_path.clone()))
        {
            let secs = expires_at
                .saturating_duration_since(Instant::now())
                .as_secs();
            egui::Window::new("Confirm Monitor Overclock")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Keep new display timing? Auto-reverting in {secs}s..."
                        ))
                        .size(16.0)
                        .color(STATUS_ADV),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Keep Display Timing").clicked() {
                            self.oc_watchdog = None;
                            self.action_logs.push("Monitor OC timing confirmed.".into());
                        }
                        if ui.button("Revert Now").clicked() {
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
                .default_width(760.0)
                .default_height(460.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Dry-Run Diff Preview ({} operations). Review before applying:",
                            modal.items.len()
                        ))
                        .color(TEXT_MUTED),
                    );
                    ui.separator();
                    ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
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
                            "Create Windows System Restore Point + JSON/.reg Snapshot before applying",
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!self.applying, egui::Button::new("Confirm & Execute")).clicked() {
                            trigger_apply = Some(PendingModal {
                                title: modal.title.clone(),
                                is_revert: modal.is_revert,
                                items: modal.items.clone(),
                                create_restore_point: modal.create_restore_point,
                            });
                            close_modal = true;
                        }
                        if ui.button("Cancel").clicked() {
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
    }
}

impl GgOptApp {
    fn render_dashboard(&mut self, ui: &mut Ui) {
        let snap = self.telemetry.latest();
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("System Telemetry & Quick Actions");
            ui.label(
                RichText::new(format!("CPU: {}", self.sys.cpu_name))
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
            ui.add_space(8.0);

            // Live KPI row
            ui.columns(4, |cols| {
                self.kpi_card(&mut cols[0], "CPU Load", &format!("{:.1}%", snap.cpu_usage_pct), ACCENT_CYAN);
                self.kpi_card(
                    &mut cols[1],
                    "RAM Used",
                    &format!("{:.1} / {:.1} GB ({}%)", snap.ram_used_gb, snap.ram_total_gb, snap.ram_load_pct),
                    STATUS_SAFE,
                );
                self.kpi_card(
                    &mut cols[2],
                    "Timer Resolution",
                    &format!("{:.3} ms", snap.timer_res_ms),
                    STATUS_ADV,
                );
                self.kpi_card(
                    &mut cols[3],
                    "Active Processes",
                    &format!("{}", snap.process_count),
                    Color32::WHITE,
                );
            });

            ui.add_space(8.0);

            // Plots
            ui.columns(2, |cols| {
                egui::Frame::none().fill(BG_CARD).inner_margin(8.0).show(&mut cols[0], |ui| {
                    ui.label("CPU Usage History (%)");
                    let pts: PlotPoints = snap
                        .history_cpu
                        .iter()
                        .enumerate()
                        .map(|(i, v)| [i as f64, *v])
                        .collect();
                    Plot::new("cpu_plot")
                        .height(120.0)
                        .include_y(0.0)
                        .include_y(100.0)
                        .show_axes([false, true])
                        .show(ui, |plot_ui| {
                            plot_ui.line(Line::new(pts).color(ACCENT_CYAN));
                        });
                });

                egui::Frame::none().fill(BG_CARD).inner_margin(8.0).show(&mut cols[1], |ui| {
                    ui.label("RAM Load History (%)");
                    let pts: PlotPoints = snap
                        .history_ram
                        .iter()
                        .enumerate()
                        .map(|(i, v)| [i as f64, *v])
                        .collect();
                    Plot::new("ram_plot")
                        .height(120.0)
                        .include_y(0.0)
                        .include_y(100.0)
                        .show_axes([false, true])
                        .show(ui, |plot_ui| {
                            plot_ui.line(Line::new(pts).color(STATUS_SAFE));
                        });
                });
            });

            ui.add_space(12.0);

            // 1-Click Profiles
            egui::Frame::none().fill(BG_CARD).inner_margin(10.0).show(ui, |ui| {
                ui.label(RichText::new("1-Click Optimization Profiles (Dry-Run Preview First)").strong());
                ui.horizontal_wrapped(|ui| {
                    for p in ProfileTier::all() {
                        let count = tweaks_for_profile(*p).len();
                        let label = format!("{} ({count} tools)", p.label());
                        if ui.button(label).clicked() {
                            self.open_profile_modal(*p);
                        }
                    }
                });
            });

            ui.add_space(10.0);

            // Instant Native Actions & Daemons
            ui.columns(2, |cols| {
                egui::Frame::none().fill(BG_CARD).inner_margin(10.0).show(&mut cols[0], |ui| {
                    ui.label(RichText::new("Instant Native Actions").strong());
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Purge Standby RAM").clicked() {
                            match purge_memory_list(MemoryCleanCommand::PurgeStandbyList) {
                                Ok(()) => self.action_logs.push("Standby List purged!".into()),
                                Err(e) => self.action_logs.push(format!("Standby purge: {e}")),
                            }
                        }
                        if ui.button("Trim Working Sets").clicked() {
                            match purge_memory_list(MemoryCleanCommand::EmptyWorkingSets) {
                                Ok(()) => self.action_logs.push("Working sets trimmed!".into()),
                                Err(e) => self.action_logs.push(format!("Working set trim: {e}")),
                            }
                        }
                        if ui.button("MeasureSleep Jitter").clicked() {
                            self.sleep_bench = Some(measure_sleep_jitter(25));
                        }
                        if ui.button("Hot-Restart GPU Driver").clicked() {
                            match hot_restart_gpu_driver() {
                                Ok(n) => self.action_logs.push(format!("Restarted {n} GPU adapter(s).")),
                                Err(e) => self.action_logs.push(format!("GPU restart failed: {e}")),
                            }
                        }
                    });
                    if let Some(b) = &self.sleep_bench {
                        ui.label(
                            RichText::new(format!(
                                "Sleep(1) benchmark ({} samples): avg {:.3} ms | min {:.3} ms | max {:.3} ms | stdev {:.3} ms",
                                b.samples, b.avg_ms, b.min_ms, b.max_ms, b.jitter_stdev_ms
                            ))
                            .size(12.0)
                            .color(ACCENT_CYAN),
                        );
                    }
                });

                egui::Frame::none().fill(BG_CARD).inner_margin(10.0).show(&mut cols[1], |ui| {
                    ui.label(RichText::new("Lightweight Background Daemons").strong());

                    let mut islc = self.telemetry.controls.islc_enabled.load(Ordering::Relaxed);
                    if ui
                        .checkbox(
                            &mut islc,
                            format!(
                                "ISLC Auto-Purge Standby RAM (purges: {})",
                                snap.islc_purges
                            ),
                        )
                        .changed()
                    {
                        self.telemetry.controls.islc_enabled.store(islc, Ordering::Relaxed);
                    }
                    ui.horizontal(|ui| {
                        ui.label("Free RAM threshold (MB):");
                        if ui
                            .add(egui::Slider::new(&mut self.islc_threshold_mb, 512..=8192))
                            .changed()
                        {
                            self.telemetry
                                .controls
                                .islc_free_threshold_mb
                                .store(self.islc_threshold_mb, Ordering::Relaxed);
                        }
                    });

                    let mut pb = self.telemetry.controls.probalance_enabled.load(Ordering::Relaxed);
                    if ui
                        .checkbox(
                            &mut pb,
                            format!(
                                "ProBalance Background Restraint (restraints: {})",
                                snap.probalance_restraints
                            ),
                        )
                        .changed()
                    {
                        self.telemetry.controls.probalance_enabled.store(pb, Ordering::Relaxed);
                    }

                    let mut tmr = self.telemetry.controls.timer_lock_enabled.load(Ordering::Relaxed);
                    if ui.checkbox(&mut tmr, "Lock 0.5 ms High-Precision Timer").changed() {
                        self.telemetry.controls.timer_lock_enabled.store(tmr, Ordering::Relaxed);
                    }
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
                ui.label(RichText::new(value).size(17.0).strong().color(color));
            });
    }

    fn render_category(&mut self, ui: &mut Ui, cat: TweakCategory) {
        ui.horizontal(|ui| {
            ui.heading(cat.title());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Preview & Apply Selected").clicked() {
                    self.open_selected_modal(false);
                }
                if ui.button("Revert Selected").clicked() {
                    self.open_selected_modal(true);
                }
                if ui.button("Refresh States").clicked() {
                    self.refresh_states();
                }
            });
        });

        ui.horizontal(|ui| {
            ui.label("Search:");
            ui.text_edit_singleline(&mut self.search_query);
            for (rf, lbl) in [
                (RiskFilter::All, "All"),
                (RiskFilter::Safe, "Safe"),
                (RiskFilter::Advanced, "Advanced"),
                (RiskFilter::Extreme, "Extreme"),
            ] {
                if ui.selectable_label(self.risk_filter == rf, lbl).clicked() {
                    self.risk_filter = rf;
                }
            }
            if ui.button("Select Visible").clicked() {
                for t in &self.tweaks {
                    let m = t.meta();
                    if m.category == cat {
                        self.selected.insert(m.id);
                    }
                }
            }
            if ui.button("Clear Selection").clicked() {
                self.selected.clear();
            }
        });
        ui.separator();

        ScrollArea::vertical().show(ui, |ui| {
            // Interactive sub-panels for specialized modules
            if cat == TweakCategory::GpuDisplay {
                self.render_monitor_oc_panel(ui);
                ui.add_space(8.0);
            } else if cat == TweakCategory::Network {
                self.render_dns_bench_panel(ui);
                ui.add_space(8.0);
            } else if cat == TweakCategory::InputUsb {
                self.render_pci_msi_panel(ui);
                ui.add_space(8.0);
            }

            let q = self.search_query.to_lowercase();
            let ids_and_metas: Vec<_> = self
                .tweaks
                .iter()
                .filter_map(|t| {
                    let m = t.meta();
                    if m.category != cat {
                        return None;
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

            for (m, guard) in ids_and_metas {
                let state = self
                    .states
                    .get(m.id)
                    .cloned()
                    .unwrap_or(TweakState::NotApplied);
                let mut is_sel = self.selected.contains(m.id);

                egui::Frame::none()
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut is_sel, "").changed() {
                                if is_sel {
                                    self.selected.insert(m.id);
                                } else {
                                    self.selected.remove(m.id);
                                }
                            }
                            ui.label(
                                RichText::new(format!("#{:02} {}", m.number, m.name))
                                    .strong()
                                    .size(14.0),
                            );
                            let r_col = match m.risk {
                                RiskLevel::Safe => STATUS_SAFE,
                                RiskLevel::Advanced => STATUS_ADV,
                                RiskLevel::Extreme => STATUS_EXTREME,
                            };
                            ui.label(RichText::new(format!("[{}]", m.risk.label())).size(11.0).color(r_col));

                            let s_col = match state {
                                TweakState::Applied => STATUS_SAFE,
                                TweakState::Partial => STATUS_ADV,
                                TweakState::NotApplied => TEXT_MUTED,
                                TweakState::Unsupported(_) => STATUS_EXTREME,
                            };
                            ui.label(RichText::new(format!("State: {}", state.label())).size(11.0).color(s_col));
                            if m.requires_reboot {
                                ui.label(RichText::new("[Reboot]").size(11.0).color(TEXT_MUTED));
                            }
                            if ui.small_button("Details").clicked() {
                                self.expanded_id = if self.expanded_id == Some(m.id) {
                                    None
                                } else {
                                    Some(m.id)
                                };
                            }
                        });

                        ui.label(RichText::new(m.summary).size(12.0).color(TEXT_MUTED));
                        if let Some(g) = guard {
                            ui.label(RichText::new(format!("Hardware Guard: {g}")).size(12.0).color(STATUS_ADV));
                        }
                        if self.expanded_id == Some(m.id) {
                            if let Some(w) = m.warning {
                                ui.label(RichText::new(format!("Warning: {w}")).size(12.0).color(STATUS_EXTREME));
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
    }

    fn render_monitor_oc_panel(&mut self, ui: &mut Ui) {
        egui::Frame::none()
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0_f32, ACCENT_CYAN))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Interactive Monitor Overclock & QFT Calculator (CRU-Lite Engine)").strong().color(ACCENT_CYAN));
                ui.horizontal_wrapped(|ui| {
                    ui.label("Monitor:");
                    if self.monitors.is_empty() {
                        ui.label(RichText::new("No active EDID detected in HKLM\\...\\DISPLAY").color(TEXT_MUTED));
                    } else {
                        let cur = &self.monitors[self.selected_monitor_idx.min(self.monitors.len() - 1)];
                        egui::ComboBox::from_id_salt("mon_combo")
                            .selected_text(format!("{} ({})", cur.monitor_id, if cur.has_override { "OC Active" } else { "Stock" }))
                            .show_ui(ui, |ui| {
                                for (idx, m) in self.monitors.iter().enumerate() {
                                    ui.selectable_value(&mut self.selected_monitor_idx, idx, format!("{} ({})", m.monitor_id, m.instance_id));
                                }
                            });
                    }
                    ui.selectable_value(&mut self.oc_mode, OcCalcMode::CvtRb2, "CVT-RB2 (Overclock)");
                    ui.selectable_value(&mut self.oc_mode, OcCalcMode::QftLvt, "QFT (Large Vertical Total)");
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("W:");
                    ui.add(egui::DragValue::new(&mut self.oc_width).range(640..=7680));
                    ui.label("H:");
                    ui.add(egui::DragValue::new(&mut self.oc_height).range(480..=4320));
                    if self.oc_mode == OcCalcMode::QftLvt {
                        ui.label("Native Max Hz:");
                        ui.add(egui::DragValue::new(&mut self.oc_native_hz).range(60.0..=540.0));
                    }
                    ui.label("Target Hz:");
                    ui.add(egui::DragValue::new(&mut self.oc_target_hz).range(24.0..=540.0));
                });

                let timing = match self.oc_mode {
                    OcCalcMode::CvtRb2 => calculate_cvt_rb2(self.oc_width, self.oc_height, self.oc_target_hz),
                    OcCalcMode::QftLvt => calculate_qft_lvt(self.oc_width, self.oc_height, self.oc_native_hz, self.oc_target_hz),
                };
                ui.label(
                    RichText::new(format!(
                        "Calculated Timing: {}x{} @ {:.2} Hz | Pixel Clock: {:.3} MHz | HTotal: {} | VTotal: {} (VBlank: {})",
                        timing.width, timing.height, timing.refresh_hz, timing.pixel_clock_mhz, timing.h_total, timing.v_total, timing.v_blank
                    ))
                    .size(12.0)
                    .color(STATUS_SAFE),
                );
                ui.horizontal(|ui| {
                    if ui.button("Apply EDID Override (15s Safe Watchdog)").clicked() {
                        if let Some(mon) = self.monitors.get(self.selected_monitor_idx) {
                            match build_edid_override_block(&mon.base_edid, &timing)
                                .and_then(|blk| write_edid_override(&mon.reg_device_params_path, &blk))
                            {
                                Ok(()) => {
                                    let _ = hot_restart_gpu_driver();
                                    self.oc_watchdog = Some(MonitorWatchdog {
                                        device_params_path: mon.reg_device_params_path.clone(),
                                        expires_at: Instant::now() + Duration::from_secs(15),
                                    });
                                    self.monitors = read_active_monitors_edid();
                                }
                                Err(e) => self.action_logs.push(format!("EDID Override failed: {e}")),
                            }
                        }
                    }
                    if ui.button("Clear EDID Override & Restart GPU").clicked() {
                        if let Some(mon) = self.monitors.get(self.selected_monitor_idx) {
                            let _ = clear_edid_override(&mon.reg_device_params_path);
                            let _ = hot_restart_gpu_driver();
                            self.monitors = read_active_monitors_edid();
                            self.action_logs.push("Cleared EDID_OVERRIDE.".into());
                        }
                    }
                });
            });
    }

    fn render_dns_bench_panel(&mut self, ui: &mut Ui) {
        egui::Frame::none()
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0_f32, ACCENT_CYAN))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Interactive DNS Latency Benchmarker").strong().color(ACCENT_CYAN));
                    let running = self.dns_rx.is_some();
                    if ui.add_enabled(!running, egui::Button::new("Run DNS Benchmark")).clicked() {
                        let (tx, rx) = mpsc::channel();
                        self.dns_rx = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(benchmark_dns_servers());
                        });
                    }
                });
                for d in &self.dns_results {
                    let lat = match (d.avg_ms, d.jitter_ms) {
                        (Some(a), Some(j)) => format!("{a:.1} ms avg (±{j:.1} ms)"),
                        _ => "Timeout".into(),
                    };
                    ui.label(format!("  {} ({}) -> {}", d.provider, d.ip, lat));
                }
            });
    }

    fn render_pci_msi_panel(&mut self, ui: &mut Ui) {
        egui::Frame::none()
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0_f32, ACCENT_CYAN))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("PCIe MSI Mode Device Auditor").strong().color(ACCENT_CYAN));
                    if ui.button("Scan PCIe Devices").clicked() {
                        self.pci_devices = scan_pci_msi_devices();
                    }
                });
                for dev in self.pci_devices.iter().take(12) {
                    let msi_str = match dev.msi_supported {
                        Some(true) => "MSI Enabled",
                        Some(false) => "Legacy IRQ (Disabled)",
                        None => "Unconfigured",
                    };
                    ui.label(RichText::new(format!("  {} -> {}", dev.description, msi_str)).size(12.0));
                }
            });
    }

    fn render_snapshots(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Snapshots & 1-Click Rollback");
            if ui.button("Refresh").clicked() {
                self.snapshots = SnapshotEngine::list_snapshots();
            }
        });
        ui.label(
            RichText::new(format!(
                "Snapshot store: {} (includes standalone emergency_rollback.reg for Safe Mode/WinRE)",
                SnapshotEngine::snapshots_root().display()
            ))
            .size(12.0)
            .color(TEXT_MUTED),
        );
        ui.separator();
        ScrollArea::vertical().show(ui, |ui| {
            if self.snapshots.is_empty() {
                ui.label(RichText::new("No snapshots created yet.").color(TEXT_MUTED));
            }
            let snaps = self.snapshots.clone();
            for s in snaps {
                egui::Frame::none()
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&s.name).strong());
                            ui.label(RichText::new(format!("({} entries)", s.entry_count)).color(TEXT_MUTED));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("1-Click Rollback").clicked() {
                                    let res = SnapshotEngine::rollback_snapshot(&s.dir);
                                    let ok = res.iter().filter(|r| r.success).count();
                                    self.action_logs.push(format!(
                                        "Rolled back snapshot {}: {ok}/{} restored.",
                                        s.id,
                                        res.len()
                                    ));
                                    self.refresh_states();
                                }
                            });
                        });
                        ui.label(RichText::new(format!("ID: {} | Path: {}", s.id, s.dir.display())).size(11.0).color(TEXT_MUTED));
                    });
            }
        });
    }
}

fn nav_button(ui: &mut Ui, active_tab: &mut NavTab, tab: NavTab, label: &str) {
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
