use crate::app::{impact_tag, GgOptApp, GpuStabilityState, GpuWatchdog, ManagerSubTab, OcCalcMode, ProcSortBy};
use crate::icons::IconKind;
use crate::theme::{
    ACCENT_PRIMARY, ACCENT_PRIMARY_HOVER, BG_INSET, BG_SURFACE, BORDER_HAIRLINE, BORDER_STRONG,
    STATUS_DANGER, STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::{
    badge, card, card_accent, danger_button, diff_highlight_row, display_wave_preview,
    fan_curve_editor, glow_area_chart, glow_radial_gauge, hero_header, inset_box, pill_toggle,
    primary_button, segmented_bar, segmented_led_bar, subtle_button,
};
use egui::{Align, Color32, FontId, Layout, RichText, Rounding, ScrollArea, Sense, Stroke, Ui, Vec2};
use gg_opt_core::{RiskLevel, SnapshotEngine, TweakCategory, TweakState};
use gg_opt_tweaks::m4_network::benchmark_dns_servers;
use gg_opt_win32::cleaner::{clean_junk_categories, format_bytes, scan_junk_categories};
use gg_opt_win32::commands::run_powershell;
use gg_opt_win32::ddcci::{list_ddcci_monitors, set_ddcci_vcp};
use gg_opt_win32::display_edid::{
    build_edid_override_block, calculate_cvt_rb2, calculate_qft_lvt, clear_edid_override,
    hot_restart_gpu_driver, patch_edid_vrr_range, read_active_monitors_edid, write_edid_override,
};
use gg_opt_win32::exterminator::{exterminate_target, restore_target, ExterminateSafety};
use gg_opt_win32::gpu_tuner::{
    FanControlMode, FanCurveConfig, GpuBackend, GpuCapabilities, GpuOcProfile, GpuProfilesStore,
};
use std::sync::atomic::Ordering;
use gg_opt_win32::managers::{
    list_installed_appx, list_startup_items, list_windows_services, remove_appx_package,
    toggle_startup_quarantine,
};
use gg_opt_win32::pci_msi::{
    enumerate_pci_msi_devices, set_pci_interrupt_affinity, set_pci_msi_supported,
};
use gg_opt_win32::process::{
    set_process_affinity, set_process_priority, suspend_or_resume_process, terminate_process,
    trim_process_working_set, ProcessPriority,
};
use gg_opt_win32::services::{
    set_service_start_type, start_service, stop_service, ServiceStartType,
};
use std::sync::mpsc;
use std::time::{Duration, Instant};

impl GgOptApp {
    pub fn render_processes_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::Processes,
                "Processos & Killer Ao Vivo",
                "Inspecione uso real de memória, pause processos ou encerre vilões de RAM.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Atualizar Lista").clicked() {
                    self.refresh_running_exes();
                }
            });
        });
        ui.add_space(6.0);

        let total_ws: f64 = self.processes.iter().map(|p| p.working_set_mb).sum();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Buscar:").color(TEXT_MUTED));
            ui.text_edit_singleline(&mut self.proc_search);
            segmented_bar(
                ui,
                &mut self.proc_sort,
                &[
                    (ProcSortBy::RamDesc, "RAM (MB)"),
                    (ProcSortBy::ThreadsDesc, "Threads"),
                    (ProcSortBy::NameAsc, "Nome A-Z"),
                ],
            );
            badge(
                ui,
                &format!("{} processos | {:.2} GB em uso", self.processes.len(), total_ws / 1024.0),
                ACCENT_PRIMARY,
            );
        });
        ui.add_space(8.0);

        let q = self.proc_search.to_lowercase();
        let mut list: Vec<_> = self
            .processes
            .iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
            .cloned()
            .collect();

        match self.proc_sort {
            ProcSortBy::RamDesc => list.sort_by(|a, b| b.working_set_mb.total_cmp(&a.working_set_mb)),
            ProcSortBy::ThreadsDesc => list.sort_by(|a, b| b.thread_count.cmp(&a.thread_count)),
            ProcSortBy::NameAsc => list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        }

        let max_ram = list
            .iter()
            .map(|p| p.working_set_mb)
            .fold(64.0_f64, f64::max);
        let logical_cores = self.sys.cpu_logical_cores.min(64).max(1);
        let all_mask: usize = if logical_cores >= usize::BITS as usize {
            usize::MAX
        } else {
            (1usize << logical_cores) - 1
        };
        let no_core0_mask = if logical_cores > 1 { all_mask & !1usize } else { all_mask };

        let mut refresh_needed = false;
        ScrollArea::vertical().show(ui, |ui| {
            for p in list.into_iter().take(150) {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&p.name).strong().size(13.5).color(TEXT_PRIMARY));
                        badge(ui, &format!("PID {}", p.pid), TEXT_MUTED);
                        badge(ui, &format!("{:.1} MB", p.working_set_mb), ACCENT_PRIMARY);
                        badge(ui, &format!("{} thr", p.thread_count), TEXT_SECONDARY);
                        badge(ui, &p.priority_label, STATUS_OK);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if danger_button(ui, "Matar").clicked() {
                                match terminate_process(p.pid) {
                                    Ok(()) => {
                                        self.action_logs.push(format!("Encerrado: {} ({})", p.name, p.pid));
                                        refresh_needed = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("Erro matar: {e}")),
                                }
                            }
                            if subtle_button(ui, "Resumir").clicked() {
                                let _ = suspend_or_resume_process(p.pid, false);
                            }
                            if subtle_button(ui, "Pausar").clicked() {
                                let _ = suspend_or_resume_process(p.pid, true);
                            }
                            if subtle_button(ui, "Sem C0").clicked() {
                                let _ = set_process_affinity(p.pid, no_core0_mask);
                            }
                            if subtle_button(ui, "Alta").clicked() {
                                let _ = set_process_priority(p.pid, ProcessPriority::High);
                                refresh_needed = true;
                            }
                            if subtle_button(ui, "Baixa").clicked() {
                                let _ = set_process_priority(p.pid, ProcessPriority::BelowNormal);
                                refresh_needed = true;
                            }
                            if subtle_button(ui, "Trim").clicked() {
                                let _ = trim_process_working_set(p.pid);
                                refresh_needed = true;
                            }
                        });
                    });

                    // Subtle visual RAM proportion bar
                    let frac = (p.working_set_mb / max_ram).clamp(0.01, 1.0) as f32;
                    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
                    if ui.is_rect_visible(bar_rect) {
                        ui.painter().rect_filled(bar_rect, Rounding::same(2.0), BG_INSET);
                        let fill = egui::Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * frac, 4.0));
                        ui.painter().rect_filled(fill, Rounding::same(2.0), ACCENT_PRIMARY);
                    }
                });
                ui.add_space(3.0);
            }
        });
        if refresh_needed {
            self.refresh_running_exes();
        }
    }

    pub fn render_cleaner_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::Cleaner,
                "Limpeza Profunda de Disco & Caches",
                "Calcula e remove lixo acumulado em Temp, Prefetch, Windows Update, Crash Dumps e Shader Caches.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cleaning = self.junk_clean_rx.is_some();
                if ui
                    .add_enabled(
                        !cleaning && !self.selected_junk.is_empty(),
                        egui::Button::new(RichText::new("Limpar Selecionados").strong().color(Color32::WHITE))
                            .fill(STATUS_OK)
                            .rounding(Rounding::same(7.0)),
                    )
                    .clicked()
                {
                    let ids: Vec<String> = self.selected_junk.iter().cloned().collect();
                    let (tx, rx) = mpsc::channel();
                    self.junk_clean_rx = Some(rx);
                    std::thread::spawn(move || {
                        let _ = tx.send(clean_junk_categories(&ids));
                    });
                }
                let scanning = self.junk_scan_rx.is_some();
                if ui
                    .add_enabled(
                        !scanning,
                        egui::Button::new(RichText::new("Escanear Sistema").strong().color(Color32::WHITE))
                            .fill(ACCENT_PRIMARY)
                            .rounding(Rounding::same(7.0)),
                    )
                    .clicked()
                {
                    let (tx, rx) = mpsc::channel();
                    self.junk_scan_rx = Some(rx);
                    std::thread::spawn(move || {
                        let _ = tx.send(scan_junk_categories());
                    });
                }
            });
        });
        ui.add_space(8.0);

        let total_found: u64 = self.junk_categories.iter().map(|c| c.size_bytes).sum();
        let selected_found: u64 = self
            .junk_categories
            .iter()
            .filter(|c| self.selected_junk.contains(&c.id))
            .map(|c| c.size_bytes)
            .sum();
        let total_files: usize = self.junk_categories.iter().map(|c| c.file_count).sum();
        let led_pct = if total_found > 0 {
            ((selected_found as f64 / total_found as f64) * 100.0) as f32
        } else {
            0.0_f32
        };
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                badge(
                    ui,
                    &format!("Total detectado: {} ({total_files} arquivos)", format_bytes(total_found)),
                    ACCENT_PRIMARY,
                );
                if let Some(res) = self.last_clean_result {
                    badge(
                        ui,
                        &format!(
                            "Liberado: {} ({} removidos, {} em uso)",
                            format_bytes(res.freed_bytes),
                            res.deleted_files,
                            res.skipped_locked
                        ),
                        STATUS_OK,
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if subtle_button(ui, "Selecionar Tudo").clicked() {
                        self.selected_junk = self.junk_categories.iter().map(|c| c.id.clone()).collect();
                    }
                });
            });
            ui.add_space(6.0);
            segmented_led_bar(
                ui,
                led_pct,
                26,
                STATUS_DANGER,
                &format_bytes(selected_found),
            );
        });
        ui.add_space(8.0);

        if self.junk_categories.is_empty() {
            inset_box(ui, |ui| {
                ui.label(
                    RichText::new("Clique em 'Escanear Sistema' para calcular o espaço recuperável em GB.")
                        .color(TEXT_MUTED),
                );
            });
            return;
        }

        ScrollArea::vertical().show(ui, |ui| {
            for cat in &self.junk_categories {
                let mut checked = self.selected_junk.contains(&cat.id);
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        if pill_toggle(ui, &mut checked).changed() {
                            if checked {
                                self.selected_junk.insert(cat.id.clone());
                            } else {
                                self.selected_junk.remove(&cat.id);
                            }
                        }
                        ui.label(RichText::new(&cat.name).strong().size(14.0).color(TEXT_PRIMARY));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            badge(ui, &format_bytes(cat.size_bytes), ACCENT_PRIMARY);
                            badge(ui, &format!("{} arquivos", cat.file_count), TEXT_MUTED);
                        });
                    });
                    ui.label(RichText::new(&cat.description).size(12.0).color(TEXT_MUTED));
                    ui.label(
                        RichText::new(cat.paths.join(" | "))
                            .size(10.5)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                });
                ui.add_space(4.0);
            }
        });
    }

    pub fn render_managers_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::Managers,
                "AppX, Serviços & Inicialização",
                "Controle granular de pacotes UWP instalados, serviços Win32 e quarentena estilo Autoruns.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                segmented_bar(
                    ui,
                    &mut self.manager_subtab,
                    &[
                        (ManagerSubTab::Appx, "Apps UWP / AppX"),
                        (ManagerSubTab::Services, "Serviços Win32"),
                        (ManagerSubTab::Startup, "Inicialização"),
                    ],
                );
            });
        });
        ui.add_space(8.0);

        match self.manager_subtab {
            ManagerSubTab::Appx => {
                ui.horizontal(|ui| {
                    let loading = self.appx_rx.is_some();
                    if ui
                        .add_enabled(
                            !loading,
                            egui::Button::new(RichText::new("Carregar Apps").strong().color(Color32::WHITE))
                                .fill(ACCENT_PRIMARY)
                                .rounding(Rounding::same(7.0)),
                        )
                        .clicked()
                    {
                        let (tx, rx) = mpsc::channel();
                        self.appx_rx = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(list_installed_appx());
                        });
                    }
                    ui.label(RichText::new("Filtrar:").color(TEXT_MUTED));
                    ui.text_edit_singleline(&mut self.manager_search);
                    if !self.selected_appx.is_empty()
                        && danger_button(ui, &format!("Remover {} App(s)", self.selected_appx.len())).clicked()
                    {
                        let targets: Vec<String> = self.selected_appx.drain().collect();
                        for full in targets {
                            match remove_appx_package(&full) {
                                Ok(()) => self.action_logs.push(format!("AppX removido: {full}")),
                                Err(e) => self.action_logs.push(format!("Erro AppX: {e}")),
                            }
                        }
                        let (tx, rx) = mpsc::channel();
                        self.appx_rx = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(list_installed_appx());
                        });
                    }
                });
                ui.add_space(6.0);
                let q = self.manager_search.to_lowercase();
                ScrollArea::vertical().show(ui, |ui| {
                    for app in &self.appx_items {
                        if !q.is_empty() && !app.name.to_lowercase().contains(&q) {
                            continue;
                        }
                        let mut sel = self.selected_appx.contains(&app.package_full_name);
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                if !app.is_protected {
                                    if pill_toggle(ui, &mut sel).changed() {
                                        if sel {
                                            self.selected_appx.insert(app.package_full_name.clone());
                                        } else {
                                            self.selected_appx.remove(&app.package_full_name);
                                        }
                                    }
                                } else {
                                    badge(ui, "PROTEGIDO", STATUS_OK);
                                }
                                ui.label(RichText::new(&app.name).strong().color(TEXT_PRIMARY));
                                ui.label(RichText::new(&app.package_full_name).size(11.0).monospace().color(TEXT_MUTED));
                            });
                        });
                        ui.add_space(3.0);
                    }
                });
            }
            ManagerSubTab::Services => {
                ui.horizontal(|ui| {
                    if primary_button(ui, "Carregar Serviços").clicked() {
                        self.service_items = list_windows_services();
                    }
                    ui.label(RichText::new("Filtrar:").color(TEXT_MUTED));
                    ui.text_edit_singleline(&mut self.manager_search);
                    badge(ui, &format!("{} serviços", self.service_items.len()), ACCENT_PRIMARY);
                });
                ui.add_space(6.0);
                let q = self.manager_search.to_lowercase();
                let mut reload = false;
                ScrollArea::vertical().show(ui, |ui| {
                    for svc in self
                        .service_items
                        .iter()
                        .filter(|s| {
                            q.is_empty()
                                || s.name.to_lowercase().contains(&q)
                                || s.display_name.to_lowercase().contains(&q)
                        })
                        .take(160)
                    {
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&svc.name).strong().color(TEXT_PRIMARY));
                                ui.label(RichText::new(&svc.display_name).size(12.0).color(TEXT_MUTED));
                                let st_col = match svc.start_type {
                                    ServiceStartType::Disabled => STATUS_DANGER,
                                    ServiceStartType::Demand => STATUS_WARN,
                                    ServiceStartType::Auto => STATUS_OK,
                                    _ => ACCENT_PRIMARY,
                                };
                                badge(ui, &svc.start_type.to_string(), st_col);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if subtle_button(ui, "Iniciar").clicked() {
                                        let _ = start_service(&svc.name);
                                    }
                                    if subtle_button(ui, "Parar").clicked() {
                                        let _ = stop_service(&svc.name);
                                    }
                                    if subtle_button(ui, "Auto").clicked() {
                                        let _ = set_service_start_type(&svc.name, ServiceStartType::Auto);
                                        reload = true;
                                    }
                                    if subtle_button(ui, "Manual").clicked() {
                                        let _ = set_service_start_type(&svc.name, ServiceStartType::Demand);
                                        reload = true;
                                    }
                                    if danger_button(ui, "Desativar").clicked() {
                                        let _ = stop_service(&svc.name);
                                        let _ = set_service_start_type(&svc.name, ServiceStartType::Disabled);
                                        reload = true;
                                    }
                                });
                            });
                        });
                        ui.add_space(3.0);
                    }
                });
                if reload {
                    self.service_items = list_windows_services();
                }
            }
            ManagerSubTab::Startup => {
                ui.horizontal(|ui| {
                    if primary_button(ui, "Escanear Inicialização").clicked() {
                        self.startup_items = list_startup_items();
                    }
                    ui.label(RichText::new("Filtrar:").color(TEXT_MUTED));
                    ui.text_edit_singleline(&mut self.manager_search);
                    badge(ui, &format!("{} entradas", self.startup_items.len()), ACCENT_PRIMARY);
                });
                ui.add_space(6.0);
                let q = self.manager_search.to_lowercase();
                let mut reload = false;
                ScrollArea::vertical().show(ui, |ui| {
                    for item in &self.startup_items {
                        if !q.is_empty()
                            && !item.name.to_lowercase().contains(&q)
                            && !item.command.to_lowercase().contains(&q)
                        {
                            continue;
                        }
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&item.name).strong().color(TEXT_PRIMARY));
                                badge(ui, item.hive.as_str(), TEXT_MUTED);
                                if item.quarantined {
                                    badge(ui, "QUARENTENA", STATUS_WARN);
                                } else {
                                    badge(ui, "ATIVO", STATUS_OK);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if item.quarantined {
                                        if primary_button(ui, "Restaurar").clicked() {
                                            let _ = toggle_startup_quarantine(item);
                                            reload = true;
                                        }
                                    } else if danger_button(ui, "Quarentenar").clicked() {
                                        let _ = toggle_startup_quarantine(item);
                                        reload = true;
                                    }
                                });
                            });
                            ui.label(RichText::new(&item.command).size(11.0).monospace().color(TEXT_MUTED));
                        });
                        ui.add_space(3.0);
                    }
                });
                if reload {
                    self.startup_items = list_startup_items();
                }
            }
        }
    }

    pub fn render_display_oc_tab(&mut self, ui: &mut Ui) {
        hero_header(
            ui,
            IconKind::Display,
            "GPU, Overclock de Monitor (CRU-Lite), VRR & DDC/CI",
            "Geração de timings CVT-RB2 / QFT, edição de faixa FreeSync/VRR com Watchdog 15s e controle DDC/CI.",
        );
        ui.add_space(10.0);

        ScrollArea::vertical().show(ui, |ui| {
            card_accent(ui, ACCENT_PRIMARY, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Overclock de Monitor & EDID Override").size(14.5).strong().color(TEXT_PRIMARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if subtle_button(ui, "Recarregar EDIDs").clicked() {
                            self.monitors = read_active_monitors_edid();
                            self.sync_selected_monitor_fields();
                        }
                    });
                });
                ui.add_space(6.0);
                display_wave_preview(ui, self.oc_target_hz, STATUS_OK);
                ui.add_space(8.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Monitor:").color(TEXT_MUTED));
                    if self.monitors.is_empty() {
                        ui.label(RichText::new("Nenhum EDID ativo encontrado.").color(TEXT_MUTED));
                    } else {
                        let idx = self.selected_monitor_idx.min(self.monitors.len() - 1);
                        let cur_label = format!(
                            "{} ({}x{} @ {:.0}Hz){}",
                            self.monitors[idx].monitor_id,
                            self.monitors[idx].native_width,
                            self.monitors[idx].native_height,
                            self.monitors[idx].native_hz,
                            if self.monitors[idx].has_override { " [OC ATIVO]" } else { "" }
                        );
                        let mut changed = false;
                        egui::ComboBox::from_id_salt("mon_combo_v3")
                            .selected_text(cur_label)
                            .show_ui(ui, |ui| {
                                for (i, m) in self.monitors.iter().enumerate() {
                                    if ui
                                        .selectable_value(
                                            &mut self.selected_monitor_idx,
                                            i,
                                            format!("{} ({}x{} @ {:.0}Hz)", m.monitor_id, m.native_width, m.native_height, m.native_hz),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                        if changed {
                            self.sync_selected_monitor_fields();
                        }
                    }
                    segmented_bar(
                        ui,
                        &mut self.oc_mode,
                        &[
                            (OcCalcMode::CvtRb2, "CVT-RB2 (Overclock)"),
                            (OcCalcMode::QftLvt, "QFT (Large V-Total)"),
                        ],
                    );
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label("Largura:");
                    ui.add(egui::DragValue::new(&mut self.oc_width).range(640..=7680));
                    ui.label("Altura:");
                    ui.add(egui::DragValue::new(&mut self.oc_height).range(480..=4320));
                    if self.oc_mode == OcCalcMode::QftLvt {
                        ui.label("Hz Nativo Máx:");
                        ui.add(egui::DragValue::new(&mut self.oc_native_hz).range(60.0..=540.0));
                    }
                    ui.label("Hz Alvo:");
                    ui.add(egui::DragValue::new(&mut self.oc_target_hz).range(24.0..=540.0));
                });

                let timing = match self.oc_mode {
                    OcCalcMode::CvtRb2 => calculate_cvt_rb2(self.oc_width, self.oc_height, self.oc_target_hz),
                    OcCalcMode::QftLvt => calculate_qft_lvt(self.oc_width, self.oc_height, self.oc_native_hz, self.oc_target_hz),
                };
                inset_box(ui, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}x{} @ {:.2} Hz  |  Pixel Clock: {:.3} MHz  |  HTotal: {}  |  VTotal: {} (VBlank: {})",
                            timing.width, timing.height, timing.refresh_hz, timing.pixel_clock_mhz, timing.h_total, timing.v_total, timing.v_blank
                        ))
                        .size(12.0)
                        .monospace()
                        .color(STATUS_OK),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Aplicar Overclock EDID (Watchdog 15s)").clicked() {
                        if let Some(mon) = self.monitors.get(self.selected_monitor_idx) {
                            match build_edid_override_block(&mon.base_edid, &timing)
                                .and_then(|blk| write_edid_override(&mon.reg_device_params_path, &blk))
                            {
                                Ok(()) => {
                                    let _ = hot_restart_gpu_driver();
                                    self.oc_watchdog = Some(crate::app::MonitorWatchdog {
                                        device_params_path: mon.reg_device_params_path.clone(),
                                        expires_at: Instant::now() + Duration::from_secs(15),
                                    });
                                    self.monitors = read_active_monitors_edid();
                                }
                                Err(e) => self.action_logs.push(format!("EDID OC erro: {e}")),
                            }
                        }
                    }
                    if danger_button(ui, "Remover EDID_OVERRIDE & Reiniciar GPU").clicked() {
                        if let Some(mon) = self.monitors.get(self.selected_monitor_idx) {
                            let _ = clear_edid_override(&mon.reg_device_params_path);
                            let _ = hot_restart_gpu_driver();
                            self.monitors = read_active_monitors_edid();
                            self.action_logs.push("EDID_OVERRIDE removido.".into());
                        }
                    }
                });
            });

            ui.add_space(10.0);

            ui.columns(2, |cols| {
                card(&mut cols[0], |ui| {
                    ui.label(RichText::new("Editor de Faixa VRR / FreeSync (0xFD)").size(14.0).strong().color(TEXT_PRIMARY));
                    ui.label(
                        RichText::new("Expanda LFC reduzindo o Hz mínimo ou elimine flicker em VA/OLED.")
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Mín (Hz):");
                        ui.add(egui::DragValue::new(&mut self.vrr_min_hz).range(20..=120));
                        ui.label("Máx (Hz):");
                        ui.add(egui::DragValue::new(&mut self.vrr_max_hz).range(48..=255));
                    });
                    ui.add_space(6.0);
                    if primary_button(ui, "Gravar Faixa VRR (Watchdog 15s)").clicked() {
                        if let Some(mon) = self.monitors.get(self.selected_monitor_idx) {
                            match patch_edid_vrr_range(&mon.base_edid, self.vrr_min_hz, self.vrr_max_hz)
                                .and_then(|blk| write_edid_override(&mon.reg_device_params_path, &blk))
                            {
                                Ok(()) => {
                                    let _ = hot_restart_gpu_driver();
                                    self.oc_watchdog = Some(crate::app::MonitorWatchdog {
                                        device_params_path: mon.reg_device_params_path.clone(),
                                        expires_at: Instant::now() + Duration::from_secs(15),
                                    });
                                    self.monitors = read_active_monitors_edid();
                                }
                                Err(e) => self.action_logs.push(format!("VRR erro: {e}")),
                            }
                        }
                    }
                });

                card(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Controle Hardware DDC/CI").size(14.0).strong().color(TEXT_PRIMARY));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if subtle_button(ui, "Detectar Monitores").clicked() {
                                self.ddcci_monitors = list_ddcci_monitors();
                            }
                        });
                    });
                    if self.ddcci_monitors.is_empty() {
                        ui.label(RichText::new("Clique em 'Detectar Monitores' para ajustar brilho/contraste no hardware via dxva2.dll.").size(11.5).color(TEXT_MUTED));
                    }
                    for mon in &mut self.ddcci_monitors {
                        inset_box(ui, |ui| {
                            ui.label(RichText::new(format!("#{} {}", mon.index, mon.description)).strong().size(12.5));
                            if let Some((cur, max)) = &mut mon.brightness {
                                ui.horizontal(|ui| {
                                    ui.label("Brilho:");
                                    if ui.add(egui::Slider::new(cur, 0..=*max)).drag_stopped() {
                                        let _ = set_ddcci_vcp(mon.index, 0x10, *cur);
                                    }
                                    if subtle_button(ui, "OK").clicked() {
                                        let _ = set_ddcci_vcp(mon.index, 0x10, *cur);
                                    }
                                });
                            }
                            if let Some((cur, max)) = &mut mon.contrast {
                                ui.horizontal(|ui| {
                                    ui.label("Contraste:");
                                    if ui.add(egui::Slider::new(cur, 0..=*max)).drag_stopped() {
                                        let _ = set_ddcci_vcp(mon.index, 0x12, *cur);
                                    }
                                    if subtle_button(ui, "OK").clicked() {
                                        let _ = set_ddcci_vcp(mon.index, 0x12, *cur);
                                    }
                                });
                            }
                        });
                    }
                });
            });
        });
    }

    pub fn render_pci_network_tab(&mut self, ui: &mut Ui) {
        hero_header(
            ui,
            IconKind::Network,
            "PCIe MSI Mode, Interrupt Affinity & Benchmark DNS",
            "Ative interrupções MSI/MSI-X, isole IRQs fora do Núcleo 0 e escolha o servidor DNS de menor latência.",
        );
        ui.add_space(10.0);

        ScrollArea::vertical().show(ui, |ui| {
            card_accent(ui, ACCENT_PRIMARY, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Dispositivos PCIe — MSI Mode & Afinidade IRQ").size(14.0).strong().color(TEXT_PRIMARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_button(ui, "Escanear PCIe").clicked() {
                            self.pci_devices = enumerate_pci_msi_devices();
                        }
                    });
                });
                ui.label(
                    RichText::new("Ative MSI e fixe GPU / USB xHCI / Rede em núcleos dedicados fora do Core 0 (requer reinício).")
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
                ui.add_space(6.0);

                let cores_to_show = self.sys.cpu_logical_cores.min(16).max(1);
                let mut reload = false;
                for dev in self.pci_devices.iter().take(18) {
                    inset_box(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            badge(ui, &dev.category, ACCENT_PRIMARY);
                            ui.label(RichText::new(&dev.description).strong().size(12.5).color(TEXT_PRIMARY));

                            let mut msi_on = dev.msi_supported == Some(true);
                            ui.label(RichText::new("MSI:").size(11.5).color(TEXT_MUTED));
                            if pill_toggle(ui, &mut msi_on).changed() {
                                match set_pci_msi_supported(&dev.device_path, msi_on) {
                                    Ok(()) => {
                                        self.action_logs.push(format!("MSI={} em {}", msi_on, dev.description));
                                        reload = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("MSI erro: {e}")),
                                }
                            }

                            let mask = self
                                .pci_affinity_drafts
                                .entry(dev.device_path.clone())
                                .or_insert_with(|| dev.affinity_mask.unwrap_or(0));

                            for c in 0..cores_to_show {
                                let bit = 1u64 << c;
                                let active = (*mask & bit) != 0;
                                let (tile_rect, tile_resp) =
                                    ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                if ui.is_rect_visible(tile_rect) {
                                    if active {
                                        let glow = Color32::from_rgba_unmultiplied(
                                            ACCENT_PRIMARY.r(),
                                            ACCENT_PRIMARY.g(),
                                            ACCENT_PRIMARY.b(),
                                            48,
                                        );
                                        ui.painter().rect_filled(
                                            tile_rect.expand(1.5_f32),
                                            Rounding::same(5.5),
                                            glow,
                                        );
                                    }
                                    let fill = if active {
                                        ACCENT_PRIMARY
                                    } else {
                                        BG_SURFACE
                                    };
                                    let stroke_col = if active {
                                        ACCENT_PRIMARY_HOVER
                                    } else if tile_resp.hovered() {
                                        BORDER_STRONG
                                    } else {
                                        BORDER_HAIRLINE
                                    };
                                    ui.painter().rect(
                                        tile_rect,
                                        Rounding::same(4.5),
                                        fill,
                                        Stroke::new(1.0_f32, stroke_col),
                                    );
                                    ui.painter().text(
                                        tile_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        format!("{c}"),
                                        FontId::monospace(10.0),
                                        if active { Color32::WHITE } else { TEXT_MUTED },
                                    );
                                }
                                if tile_resp.clicked() {
                                    *mask ^= bit;
                                }
                            }
                            if primary_button(ui, "Salvar IRQ").clicked() {
                                let arg = if *mask == 0 { None } else { Some(*mask) };
                                match set_pci_interrupt_affinity(&dev.device_path, arg) {
                                    Ok(()) => {
                                        self.action_logs.push(format!("Afinidade IRQ salva: {}", dev.description));
                                        reload = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("Afinidade erro: {e}")),
                                }
                            }
                            if subtle_button(ui, "Padrão").clicked() {
                                *mask = 0;
                                let _ = set_pci_interrupt_affinity(&dev.device_path, None);
                                reload = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
                if reload {
                    self.pci_devices = enumerate_pci_msi_devices();
                }
            });

            ui.add_space(10.0);

            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Benchmark DNS Paralelo (Aplicação 1-Clique)").size(14.0).strong().color(TEXT_PRIMARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let running = self.dns_rx.is_some();
                        if ui
                            .add_enabled(
                                !running,
                                egui::Button::new(RichText::new("Medir Latência DNS").strong().color(Color32::WHITE))
                                    .fill(ACCENT_PRIMARY)
                                    .rounding(Rounding::same(7.0)),
                            )
                            .clicked()
                        {
                            let (tx, rx) = mpsc::channel();
                            self.dns_rx = Some(rx);
                            std::thread::spawn(move || {
                                let _ = tx.send(benchmark_dns_servers());
                            });
                        }
                    });
                });
                ui.add_space(6.0);
                for d in &self.dns_results {
                    inset_box(ui, |ui| {
                        ui.horizontal(|ui| {
                            let lat = match (d.avg_ms, d.jitter_ms) {
                                (Some(a), Some(j)) => format!("{a:.1} ms (±{j:.1} ms)"),
                                _ => "Timeout".into(),
                            };
                            ui.label(RichText::new(&d.provider).strong());
                            ui.label(RichText::new(&d.ip).monospace().color(TEXT_MUTED));
                            badge(ui, &lat, STATUS_OK);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primary_button(ui, "Aplicar DNS").clicked() {
                                    let ip = d.ip.clone();
                                    let script = format!(
                                        "Get-NetAdapter | Where-Object Status -eq 'Up' | ForEach-Object {{ Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ServerAddresses ('{ip}') }}; Clear-DnsClientCache"
                                    );
                                    match run_powershell(&script) {
                                        Ok(_) => self.action_logs.push(format!("DNS aplicado: {} ({ip})", d.provider)),
                                        Err(e) => self.action_logs.push(format!("Erro DNS: {e}")),
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(3.0);
                }
            });
        });
    }

    pub fn render_snapshots_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::Snapshots,
                "Snapshots & Rollback 1-Clique",
                &format!(
                    "Armazenamento local com emergency_rollback.reg para WinRE/Modo de Segurança: {}",
                    SnapshotEngine::snapshots_root().display()
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if subtle_button(ui, "Abrir Pasta").clicked() {
                    let root = SnapshotEngine::snapshots_root();
                    let _ = std::fs::create_dir_all(&root);
                    let _ = std::process::Command::new("explorer.exe").arg(root).spawn();
                }
                if subtle_button(ui, "Atualizar").clicked() {
                    self.snapshots = SnapshotEngine::list_snapshots();
                }
            });
        });
        ui.add_space(10.0);

        ScrollArea::vertical().show(ui, |ui| {
            if self.snapshots.is_empty() {
                inset_box(ui, |ui| {
                    ui.label(RichText::new("Nenhum snapshot criado ainda. Snapshots são gerados automaticamente ao aplicar tweaks.").color(TEXT_MUTED));
                });
            }
            let snaps = self.snapshots.clone();
            for s in snaps {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&s.name).strong().size(14.0));
                        badge(ui, &format!("{} entradas", s.entry_count), ACCENT_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary_button(ui, "Rollback 1-Clique").clicked() {
                                let res = SnapshotEngine::rollback_snapshot(&s.dir);
                                let ok = res.iter().filter(|r| r.success).count();
                                self.action_logs.push(format!(
                                    "Rollback {}: {ok}/{} restaurados.",
                                    s.id,
                                    res.len()
                                ));
                                self.refresh_states();
                            }
                        });
                    });
                    ui.label(
                        RichText::new(format!("ID: {} | {}", s.id, s.dir.display()))
                            .size(11.0)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                });
                ui.add_space(4.0);
            }
        });
    }

    pub fn render_exterminator_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::Exterminator,
                "Exterminador de Processos Ruins & Bloqueio IFEO",
                "Encerra bloat/telemetria, desativa serviços/tarefas que ressuscitam e aplica trava IFEO (processos críticos são blindados).",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Exterminar Todos Seguros").clicked() {
                    let ifeo = self.exterminator_ifeo;
                    let targets: Vec<_> = self
                        .exterminator_targets
                        .iter()
                        .filter(|t| t.safety == ExterminateSafety::Safe)
                        .cloned()
                        .collect();
                    let mut ok = 0usize;
                    for t in &targets {
                        if let Ok(msg) = exterminate_target(t, ifeo) {
                            ok += 1;
                            self.action_logs.push(msg);
                        }
                    }
                    self.action_logs
                        .push(format!("Exterminador Safe: {ok}/{} alvos neutralizados.", targets.len()));
                    self.refresh_running_exes();
                }
                if subtle_button(ui, "Atualizar Status").clicked() {
                    self.refresh_running_exes();
                }
            });
        });
        ui.add_space(6.0);

        let total_est_mb: u32 = self.exterminator_targets.iter().map(|t| t.est_ram_mb).sum();
        let blocked_count = self
            .exterminator_targets
            .iter()
            .filter(|t| self.ifeo_blocked_exes.contains(&t.exe_name.to_lowercase()))
            .count();
        let blocked_pct = if self.exterminator_targets.is_empty() {
            0.0_f32
        } else {
            (blocked_count as f32 / self.exterminator_targets.len() as f32) * 100.0_f32
        };
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                badge(
                    ui,
                    &format!("{} alvos | Economia estimada: ~{} MB RAM", self.exterminator_targets.len(), total_est_mb),
                    ACCENT_PRIMARY,
                );
                ui.label(RichText::new("Escudo IFEO (Debugger=systray.exe):").color(TEXT_SECONDARY));
                pill_toggle(ui, &mut self.exterminator_ifeo);
            });
            ui.add_space(6.0);
            segmented_led_bar(
                ui,
                blocked_pct,
                24,
                STATUS_DANGER,
                &format!("{blocked_count}/{} IFEO", self.exterminator_targets.len()),
            );
        });
        ui.add_space(8.0);

        let targets = self.exterminator_targets.clone();
        let ifeo = self.exterminator_ifeo;
        let mut refresh = false;

        ScrollArea::vertical().show(ui, |ui| {
            for t in &targets {
                let running = self.running_exe_names.contains(&t.exe_name.to_lowercase());
                let blocked = self.ifeo_blocked_exes.contains(&t.exe_name.to_lowercase());
                let s_col = match t.safety {
                    ExterminateSafety::Safe => STATUS_OK,
                    ExterminateSafety::Advanced => STATUS_WARN,
                    ExterminateSafety::Extreme => STATUS_DANGER,
                };

                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t.display_name).strong().size(13.5).color(TEXT_PRIMARY));
                        badge(ui, t.exe_name, TEXT_MUTED);
                        badge(ui, &format!("~{} MB", t.est_ram_mb), STATUS_OK);
                        badge(
                            ui,
                            match t.safety {
                                ExterminateSafety::Safe => "SAFE",
                                ExterminateSafety::Advanced => "AVANÇADO",
                                ExterminateSafety::Extreme => "EXTREMO",
                            },
                            s_col,
                        );
                        if running {
                            badge(ui, "RODANDO", STATUS_WARN);
                        } else {
                            badge(ui, "INATIVO", TEXT_MUTED);
                        }
                        if blocked {
                            badge(ui, "IFEO ATIVO", STATUS_OK);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if subtle_button(ui, "Restaurar").clicked() {
                                match restore_target(t) {
                                    Ok(msg) => {
                                        self.action_logs.push(msg);
                                        refresh = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("Erro restaurar: {e}")),
                                }
                            }
                            if danger_button(ui, "Exterminar").clicked() {
                                match exterminate_target(t, ifeo) {
                                    Ok(msg) => {
                                        self.action_logs.push(msg);
                                        refresh = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("Erro {}: {e}", t.exe_name)),
                                }
                            }
                        });
                    });
                    ui.label(RichText::new(t.description).size(12.0).color(TEXT_MUTED));
                    if let Some(w) = t.warning {
                        ui.label(RichText::new(format!("Aviso: {w}")).size(11.5).color(STATUS_DANGER));
                    }
                });
                ui.add_space(4.0);
            }
        });
        if refresh {
            self.refresh_running_exes();
        }
    }

    pub fn render_deep_regedit_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::Regedit,
                "Regedit Profundo, AutoLoggers & Linux-Lean (#57–#100)",
                "Otimizações reais validadas em fóruns para Windows 10/11 (zero placebos da era XP).",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Pacote Linux-Lean Seguro").clicked() {
                    self.open_category_safe_modal(
                        &[TweakCategory::LinuxLeanDeep],
                        "Pacote Linux-Lean Seguro (AutoLoggers, Power GUIDs, Serviços Tier 1)",
                    );
                }
                if subtle_button(ui, "Pacote Regedit Seguro").clicked() {
                    self.open_category_safe_modal(
                        &[TweakCategory::RegeditKernelUi, TweakCategory::RegeditNetStorage],
                        "Pacote Regedit Seguro (Kernel, UI, AFD, NTFS, StorPort)",
                    );
                }
            });
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let mut sel = match self.regedit_filter_cat {
                None => 0u8,
                Some(TweakCategory::RegeditKernelUi) => 1,
                Some(TweakCategory::RegeditNetStorage) => 2,
                Some(TweakCategory::LinuxLeanDeep) => 3,
                _ => 0,
            };
            if segmented_bar(
                ui,
                &mut sel,
                &[
                    (0, "Todos (#57–#100)"),
                    (1, "Regedit Kernel & UI"),
                    (2, "Regedit Rede & Disco"),
                    (3, "Linux-Lean & AutoLoggers"),
                ],
            ) {
                self.regedit_filter_cat = match sel {
                    1 => Some(TweakCategory::RegeditKernelUi),
                    2 => Some(TweakCategory::RegeditNetStorage),
                    3 => Some(TweakCategory::LinuxLeanDeep),
                    _ => None,
                };
            }
        });
        ui.add_space(8.0);

        let items: Vec<_> = self
            .tweaks
            .iter()
            .filter_map(|t| {
                let m = t.meta();
                let in_scope = matches!(
                    m.category,
                    TweakCategory::RegeditKernelUi
                        | TweakCategory::RegeditNetStorage
                        | TweakCategory::LinuxLeanDeep
                );
                if !in_scope {
                    return None;
                }
                if let Some(f) = self.regedit_filter_cat {
                    if m.category != f {
                        return None;
                    }
                }
                let guard = t.check_hardware_guard(&self.sys);
                let diffs = self.cached_diffs.get(m.id).cloned().unwrap_or_default();
                Some((m, guard, diffs))
            })
            .collect();

        let mut action: Option<(&'static str, bool)> = None;
        ScrollArea::vertical().show(ui, |ui| {
            for (m, guard, diffs) in items {
                let state = self.states.get(m.id).cloned().unwrap_or(TweakState::NotApplied);
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("#{:02}  {}", m.number, m.name))
                                .strong()
                                .size(13.5)
                                .color(TEXT_PRIMARY),
                        );
                        badge(ui, m.risk.label(), risk_color(m.risk));
                        badge(ui, impact_tag(m.category), ACCENT_PRIMARY);
                        let s_col = match state {
                            TweakState::Applied => STATUS_OK,
                            TweakState::Partial => STATUS_WARN,
                            TweakState::NotApplied => TEXT_MUTED,
                            TweakState::Unsupported(_) => STATUS_DANGER,
                        };
                        badge(ui, state.label(), s_col);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if subtle_button(ui, "Reverter").clicked() {
                                action = Some((m.id, true));
                            }
                            if primary_button(ui, "Gravar").clicked() {
                                action = Some((m.id, false));
                            }
                        });
                    });
                    ui.label(RichText::new(m.summary).size(12.0).color(TEXT_MUTED));
                    if let Some(g) = guard {
                        ui.label(RichText::new(format!("Guarda: {g}")).size(11.5).color(STATUS_WARN));
                    }
                    if let Some(w) = m.warning {
                        ui.label(RichText::new(format!("Aviso: {w}")).size(11.5).color(STATUS_DANGER));
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for d in diffs.iter().take(2) {
                            diff_highlight_row(ui, false, &format!("{}: {}", d.target, d.before));
                            diff_highlight_row(ui, true, &format!("{}: {}", d.target, d.after));
                        }
                        if diffs.len() > 2 {
                            ui.label(
                                RichText::new(format!("... +{} chaves/entradas (clique em Gravar para ver todas)", diffs.len() - 2))
                                    .size(10.5)
                                    .monospace()
                                    .color(TEXT_MUTED),
                            );
                        }
                    });
                });
                ui.add_space(4.0);
            }
        });
        if let Some((id, rev)) = action {
            self.open_single_tweak_modal(id, rev);
        }
    }

    pub fn render_gpu_tuner_tab(&mut self, ui: &mut Ui) {
        let snap = self.telemetry.latest();
        let fallback_caps = GpuCapabilities {
            index: 0,
            name: self.sys.gpu_vendor.label().to_string(),
            backend: GpuBackend::None,
            min_power_w: 100,
            default_power_w: 200,
            max_power_w: 220,
            min_power_pct: 50,
            max_power_pct: 110,
            core_offset_min_mhz: -250,
            core_offset_max_mhz: 250,
            mem_offset_min_mhz: -400,
            mem_offset_max_mhz: 1200,
            supports_voltage_mv: false,
            voltage_min_mv: -100,
            voltage_max_mv: 25,
            supports_fan_control: false,
            fan_count: 1,
            supports_temp_limit: false,
            min_temp_c: 65,
            max_temp_c: 90,
        };
        let caps = self
            .gpu_caps
            .get(self.selected_gpu_idx)
            .cloned()
            .unwrap_or(fallback_caps);
        let gpu_idx = caps.index;
        let can_tune = caps.backend != GpuBackend::None;

        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::GpuTuner,
                "GPU Tuner, Overclock & Fan Curve",
                &format!("{} · Controle nativo anti-cheat safe sem drivers Ring0", caps.name),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_button(ui, "Reset Stock (0/0)").clicked() {
                    self.gpu_draft = GpuOcProfile::stock();
                    self.telemetry
                        .controls
                        .gpu_fan_daemon_enabled
                        .store(false, Ordering::Relaxed);
                    GpuProfilesStore::clear_oc_pending();
                    match self.gpu_engine.reset_stock(gpu_idx) {
                        Ok(msg) => self.action_logs.push(format!("GPU Reset Stock: {msg}")),
                        Err(e) => self.action_logs.push(format!("Reset Stock: {e}")),
                    }
                }
                let b_col = if can_tune { STATUS_OK } else { STATUS_WARN };
                badge(ui, caps.backend.label(), b_col);

                if self.gpu_caps.len() > 1 {
                    let cur_name = caps.name.clone();
                    egui::ComboBox::from_id_salt("gpu_select_combo")
                        .selected_text(cur_name)
                        .show_ui(ui, |ui| {
                            for (i, g) in self.gpu_caps.iter().enumerate() {
                                if ui
                                    .selectable_value(&mut self.selected_gpu_idx, i, &g.name)
                                    .changed()
                                {
                                    self.telemetry
                                        .controls
                                        .active_gpu_idx
                                        .store(g.index, Ordering::Relaxed);
                                    self.gpu_draft.clamp_to(g);
                                }
                            }
                        });
                }
            });
        });
        ui.add_space(8.0);

        if self.gpu_crash_guard_banner {
            card_accent(ui, STATUS_DANGER, |ui| {
                ui.horizontal(|ui| {
                    badge(ui, "CRASH-GUARD ATIVADO", STATUS_DANGER);
                    ui.label(
                        RichText::new(
                            "Detectamos encerramento inesperado durante overclock pendente. Clocks e Auto-Game OC foram restaurados para Stock por segurança.",
                        )
                        .size(12.0)
                        .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if subtle_button(ui, "Dispensar").clicked() {
                            self.gpu_crash_guard_banner = false;
                            self.gpu_profiles.last_crash_guard_triggered = false;
                            let _ = self.gpu_profiles.save();
                        }
                    });
                });
            });
            ui.add_space(8.0);
        }

        let live = snap.gpu.as_ref();
        let temp_c = live.map(|g| g.temp_c).unwrap_or(0);
        let hotspot = live.and_then(|g| g.hotspot_c);
        let gpu_load = live.map(|g| g.gpu_load_pct).unwrap_or(0);
        let mem_load = live.map(|g| g.mem_load_pct).unwrap_or(0);
        let core_clk = live.map(|g| g.core_clock_mhz).unwrap_or(0);
        let mem_clk = live.map(|g| g.mem_clock_mhz).unwrap_or(0);
        let power_w = live.map(|g| g.power_w).unwrap_or(0.0);
        let power_lim_w = live
            .map(|g| g.power_limit_w)
            .unwrap_or(caps.default_power_w as f32)
            .max(1.0);
        let fan_pct = live.map(|g| g.fan_pct).unwrap_or(0);
        let fan_rpm = live.map(|g| g.fan_rpm).unwrap_or(0);
        let vram_used = live.map(|g| g.vram_used_mb).unwrap_or(0);
        let vram_total = live.map(|g| g.vram_total_mb).unwrap_or(0);
        let volt_mv = live.and_then(|g| g.voltage_mv);

        ScrollArea::vertical().show(ui, |ui| {
            // Row 1: 3 Glowing Gauges + Clocks/Fan Card
            ui.columns(4, |cols| {
                let temp_pct = (temp_c as f32 / 95.0_f32 * 100.0_f32).clamp(0.0, 100.0);
                let temp_col = if temp_c >= 83 {
                    STATUS_DANGER
                } else if temp_c >= 72 {
                    STATUS_WARN
                } else {
                    STATUS_OK
                };
                let hs_txt = hotspot
                    .map(|h| format!("HOTSPOT {h}°C"))
                    .unwrap_or_else(|| "NÚCLEO GPU".to_string());
                glow_radial_gauge(
                    &mut cols[0],
                    "TEMPERATURA GPU",
                    temp_pct,
                    &format!("{temp_c}°C"),
                    &hs_txt,
                    &format!("Térmica máx: {}°C", caps.max_temp_c),
                    temp_col,
                );

                glow_radial_gauge(
                    &mut cols[1],
                    "CARGA GPU",
                    gpu_load as f32,
                    &format!("{gpu_load}%"),
                    "CORE LOAD",
                    &format!("Controlador Mem: {mem_load}%"),
                    ACCENT_PRIMARY,
                );

                let pwr_pct = (power_w / power_lim_w * 100.0_f32).clamp(0.0, 100.0);
                glow_radial_gauge(
                    &mut cols[2],
                    "ENERGIA (TDP)",
                    pwr_pct,
                    &format!("{:.0}W", power_w),
                    "CONSUMO",
                    &format!("Limite: {:.0}W ({}%)", power_lim_w, self.gpu_draft.power_limit_pct),
                    STATUS_OK,
                );

                card(&mut cols[3], |ui| {
                    ui.label(
                        RichText::new("CLOCKS, FAN & VRAM")
                            .size(11.0)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("{core_clk} MHz"))
                            .size(20.0)
                            .strong()
                            .color(ACCENT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Memória: {mem_clk} MHz  ·  Off {:+}/{:+} MHz",
                            self.gpu_draft.core_offset_mhz, self.gpu_draft.mem_offset_mhz
                        ))
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("Fan: {fan_pct}% · {fan_rpm} RPM"))
                            .size(12.5)
                            .strong()
                            .color(STATUS_OK),
                    );
                    let vram_line = if vram_total > 0 {
                        format!("VRAM: {vram_used} / {vram_total} MB")
                    } else {
                        "VRAM: driver n/d".to_string()
                    };
                    ui.label(RichText::new(vram_line).size(11.0).color(TEXT_MUTED));
                    if let Some(mv) = volt_mv {
                        ui.label(
                            RichText::new(format!("Tensão: {mv} mV"))
                                .size(11.0)
                                .monospace()
                                .color(TEXT_SECONDARY),
                        );
                    }
                });
            });

            ui.add_space(12.0);

            // Row 2: Overclock/Undervolt Controls (Left) + Interactive Fan Curve (Right)
            ui.columns(2, |cols| {
                card_accent(&mut cols[0], ACCENT_PRIMARY, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Overclock & Undervolt")
                                .size(14.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            badge(
                                ui,
                                if self.sys.is_admin { "PRONTO (ADMIN)" } else { "REQUER ADMIN" },
                                if self.sys.is_admin { STATUS_OK } else { STATUS_WARN },
                            );
                        });
                    });

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if subtle_button(ui, "Stock").clicked() {
                            self.gpu_draft = GpuOcProfile::stock();
                            self.gpu_draft.clamp_to(&caps);
                        }
                        if subtle_button(ui, "Undervolt Frio").clicked() {
                            self.gpu_draft = GpuOcProfile::undervolt_cool();
                            self.gpu_draft.clamp_to(&caps);
                        }
                        if subtle_button(ui, "Gamer Seguro").clicked() {
                            self.gpu_draft = GpuOcProfile::gamer_safe();
                            self.gpu_draft.clamp_to(&caps);
                        }
                        if subtle_button(ui, "Competitivo Max").clicked() {
                            self.gpu_draft = GpuOcProfile::competitive_max();
                            self.gpu_draft.clamp_to(&caps);
                        }
                    });

                    ui.add_space(8.0);
                    inset_box(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Core Clock Offset:").size(12.0).color(TEXT_SECONDARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:+} MHz", self.gpu_draft.core_offset_mhz))
                                        .monospace()
                                        .strong()
                                        .color(ACCENT_PRIMARY),
                                );
                            });
                        });
                        ui.add(
                            egui::Slider::new(
                                &mut self.gpu_draft.core_offset_mhz,
                                caps.core_offset_min_mhz..=caps.core_offset_max_mhz,
                            )
                            .show_value(false),
                        );

                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Memory Clock Offset:").size(12.0).color(TEXT_SECONDARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:+} MHz", self.gpu_draft.mem_offset_mhz))
                                        .monospace()
                                        .strong()
                                        .color(STATUS_OK),
                                );
                            });
                        });
                        ui.add(
                            egui::Slider::new(
                                &mut self.gpu_draft.mem_offset_mhz,
                                caps.mem_offset_min_mhz..=caps.mem_offset_max_mhz,
                            )
                            .show_value(false),
                        );

                        let est_w = ((caps.default_power_w as f32
                            * (self.gpu_draft.power_limit_pct as f32 / 100.0))
                            .round()) as u32;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Power Limit:").size(12.0).color(TEXT_SECONDARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{}% (~{}W)", self.gpu_draft.power_limit_pct, est_w))
                                        .monospace()
                                        .strong()
                                        .color(STATUS_WARN),
                                );
                            });
                        });
                        ui.add(
                            egui::Slider::new(
                                &mut self.gpu_draft.power_limit_pct,
                                caps.min_power_pct..=caps.max_power_pct,
                            )
                            .show_value(false),
                        );

                        if caps.supports_temp_limit {
                            let mut tl = self.gpu_draft.temp_limit_c.unwrap_or(83);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Temp Limit:").size(12.0).color(TEXT_SECONDARY));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{tl}°C"))
                                            .monospace()
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                });
                            });
                            if ui
                                .add(egui::Slider::new(&mut tl, caps.min_temp_c..=caps.max_temp_c).show_value(false))
                                .changed()
                            {
                                self.gpu_draft.temp_limit_c = Some(tl);
                            }
                        }

                        if caps.supports_voltage_mv {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Voltage Offset:").size(12.0).color(TEXT_SECONDARY));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{:+} mV", self.gpu_draft.voltage_offset_mv))
                                            .monospace()
                                            .strong()
                                            .color(STATUS_WARN),
                                    );
                                });
                            });
                            ui.add(
                                egui::Slider::new(
                                    &mut self.gpu_draft.voltage_offset_mv,
                                    caps.voltage_min_mv..=caps.voltage_max_mv,
                                )
                                .show_value(false),
                            );
                        }
                    });

                    ui.add_space(8.0);
                    // 5 Profile Slots (P1..P5) + Auto-Game OC
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Perfis:").size(11.5).color(TEXT_MUTED));
                        for slot in 0..5 {
                            let active = self.gpu_profiles.active_slot == slot;
                            let lbl = format!("P{}", slot + 1);
                            let btn = egui::Button::new(
                                RichText::new(lbl)
                                    .size(11.0)
                                    .strong()
                                    .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
                            )
                            .fill(if active { ACCENT_PRIMARY } else { BG_SURFACE })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if active { ACCENT_PRIMARY_HOVER } else { BORDER_HAIRLINE },
                            ))
                            .rounding(Rounding::same(5.0));
                            if ui.add(btn).clicked() {
                                self.gpu_profiles.active_slot = slot;
                                self.gpu_draft = self.gpu_profiles.slots[slot].clone();
                                self.gpu_draft.clamp_to(&caps);
                            }
                        }
                        if subtle_button(ui, "Salvar no Slot").clicked() {
                            let s = self.gpu_profiles.active_slot.min(4);
                            self.gpu_profiles.slots[s] = self.gpu_draft.clone();
                            let _ = self.gpu_profiles.save();
                            if self.gpu_profiles.auto_game_oc_slot == s {
                                self.telemetry
                                    .controls
                                    .set_auto_game_oc_profile(Some(self.gpu_draft.clone()));
                            }
                            self.action_logs.push(format!("Perfil GPU P{} salvo.", s + 1));
                        }
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let mut auto_oc = self.gpu_profiles.auto_game_oc_enabled;
                        if pill_toggle(ui, &mut auto_oc).changed() {
                            self.gpu_profiles.auto_game_oc_enabled = auto_oc;
                            self.gpu_profiles.auto_game_oc_slot = self.gpu_profiles.active_slot;
                            self.telemetry
                                .controls
                                .auto_game_oc_enabled
                                .store(auto_oc, Ordering::Relaxed);
                            self.telemetry
                                .controls
                                .set_auto_game_oc_profile(Some(self.gpu_draft.clone()));
                            let _ = self.gpu_profiles.save();
                        }
                        ui.label(
                            RichText::new(format!(
                                "Auto-Game OC (ativa P{} ao abrir jogo da Watchlist)",
                                self.gpu_profiles.active_slot + 1
                            ))
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                        );
                    });

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        let apply_btn = ui.add_enabled(
                            can_tune,
                            egui::Button::new(
                                RichText::new("Aplicar Overclock (Watchdog 15s)")
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(ACCENT_PRIMARY)
                            .rounding(Rounding::same(7.0)),
                        );
                        if apply_btn.clicked() {
                            let prev = self
                                .gpu_profiles
                                .slots
                                .get(self.gpu_profiles.active_slot)
                                .cloned()
                                .unwrap_or_else(GpuOcProfile::stock);
                            GpuProfilesStore::mark_oc_pending(gpu_idx);
                            match self.gpu_engine.apply_profile(gpu_idx, &self.gpu_draft) {
                                Ok(msg) => {
                                    self.telemetry
                                        .controls
                                        .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                                    self.telemetry.controls.gpu_fan_daemon_enabled.store(
                                        self.gpu_draft.fan_curve.mode != FanControlMode::AutoDriver,
                                        Ordering::Relaxed,
                                    );
                                    self.gpu_watchdog = Some(GpuWatchdog {
                                        gpu_idx,
                                        expires_at: Instant::now() + Duration::from_secs(15),
                                        previous_profile: prev,
                                    });
                                    self.action_logs.push(format!("GPU OC aplicado: {msg}"));
                                }
                                Err(e) => {
                                    GpuProfilesStore::clear_oc_pending();
                                    self.action_logs.push(format!("GPU OC erro: {e}"));
                                }
                            }
                        }

                        if subtle_button(ui, "Teste Estabilidade (10s)").clicked() {
                            self.gpu_stability_test = Some(GpuStabilityState {
                                started_at: Instant::now(),
                                duration_secs: 10,
                                min_clock: core_clk,
                                max_clock: core_clk,
                                max_temp: temp_c,
                                throttle_events: 0,
                                finished: false,
                            });
                        }
                    });

                    if let Some(st) = &self.gpu_stability_test {
                        ui.add_space(6.0);
                        let elapsed = st.started_at.elapsed().as_secs().min(st.duration_secs);
                        inset_box(ui, |ui| {
                            let status_txt = if !st.finished {
                                format!("TESTANDO ({elapsed}/{}s)...", st.duration_secs)
                            } else if st.throttle_events == 0 && st.max_temp < 88 {
                                "PASSOU · ESTÁVEL".to_string()
                            } else {
                                "THROTTLE TÉRMICO DETECTADO".to_string()
                            };
                            let col = if !st.finished {
                                ACCENT_PRIMARY
                            } else if st.throttle_events == 0 && st.max_temp < 88 {
                                STATUS_OK
                            } else {
                                STATUS_WARN
                            };
                            ui.horizontal_wrapped(|ui| {
                                badge(ui, &status_txt, col);
                                ui.label(
                                    RichText::new(format!(
                                        "Clock: {}–{} MHz · Pico: {}°C",
                                        st.min_clock, st.max_clock, st.max_temp
                                    ))
                                    .size(11.5)
                                    .monospace()
                                    .color(TEXT_SECONDARY),
                                );
                            });
                        });
                    }
                });

                card(&mut cols[1], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Curva de Fan Interativa")
                                .size(14.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            badge(
                                ui,
                                &format!("Live: {temp_c}°C → {fan_pct}% ({fan_rpm} RPM)"),
                                STATUS_OK,
                            );
                        });
                    });

                    ui.add_space(6.0);
                    let mode_changed = segmented_bar(
                        ui,
                        &mut self.gpu_draft.fan_curve.mode,
                        &[
                            (FanControlMode::AutoDriver, "Auto Driver"),
                            (FanControlMode::CustomCurve, "Curva Custom"),
                            (FanControlMode::FixedManual, "Manual Fixo"),
                        ],
                    );

                    ui.add_space(8.0);
                    let curve_edited = fan_curve_editor(
                        ui,
                        &mut self.gpu_draft.fan_curve,
                        temp_c as f32,
                        fan_pct,
                    );

                    if mode_changed || curve_edited {
                        self.telemetry
                            .controls
                            .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                    }

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if subtle_button(ui, "Silencioso").clicked() {
                            self.gpu_draft.fan_curve = FanCurveConfig::preset_silent();
                            self.telemetry
                                .controls
                                .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                        }
                        if subtle_button(ui, "Balanceado").clicked() {
                            self.gpu_draft.fan_curve = FanCurveConfig::preset_balanced();
                            self.telemetry
                                .controls
                                .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                        }
                        if subtle_button(ui, "Agressivo").clicked() {
                            self.gpu_draft.fan_curve = FanCurveConfig::preset_aggressive();
                            self.telemetry
                                .controls
                                .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                        }
                        if subtle_button(ui, "100% Max").clicked() {
                            self.gpu_draft.fan_curve = FanCurveConfig::preset_max();
                            self.telemetry
                                .controls
                                .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                        }
                    });

                    ui.add_space(6.0);
                    match self.gpu_draft.fan_curve.mode {
                        FanControlMode::FixedManual => {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Velocidade Fixa:").size(12.0).color(TEXT_SECONDARY));
                                if ui
                                    .add(
                                        egui::Slider::new(&mut self.gpu_draft.fan_curve.fixed_pct, 0..=100)
                                            .suffix("%"),
                                    )
                                    .changed()
                                {
                                    self.telemetry
                                        .controls
                                        .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                                }
                            });
                        }
                        FanControlMode::CustomCurve => {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Histerese:").size(12.0).color(TEXT_SECONDARY));
                                if ui
                                    .add(
                                        egui::Slider::new(&mut self.gpu_draft.fan_curve.hysteresis_c, 1.0..=8.0)
                                            .suffix("°C"),
                                    )
                                    .changed()
                                {
                                    self.telemetry
                                        .controls
                                        .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                                }
                                let mut zero_on = self.gpu_draft.fan_curve.zero_rpm_below_c.is_some();
                                if pill_toggle(ui, &mut zero_on).changed() {
                                    self.gpu_draft.fan_curve.zero_rpm_below_c =
                                        if zero_on { Some(45.0) } else { None };
                                    self.telemetry
                                        .controls
                                        .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                                }
                                ui.label(RichText::new("Zero-RPM (<45°C)").size(11.5).color(TEXT_SECONDARY));
                            });
                        }
                        FanControlMode::AutoDriver => {
                            ui.label(
                                RichText::new("Driver gerencia automaticamente a rotação padrão das ventoinhas.")
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        }
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let mut daemon_on = self
                            .telemetry
                            .controls
                            .gpu_fan_daemon_enabled
                            .load(Ordering::Relaxed);
                        if pill_toggle(ui, &mut daemon_on).changed() {
                            self.telemetry
                                .controls
                                .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                            self.telemetry
                                .controls
                                .gpu_fan_daemon_enabled
                                .store(daemon_on, Ordering::Relaxed);
                        }
                        ui.label(
                            RichText::new("Daemon Curva de Fan (1s)")
                                .size(12.0)
                                .color(TEXT_PRIMARY),
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary_button(ui, "Aplicar Fan Agora").clicked() {
                                let tgt = match self.gpu_draft.fan_curve.mode {
                                    FanControlMode::AutoDriver => 0,
                                    FanControlMode::FixedManual => self.gpu_draft.fan_curve.fixed_pct,
                                    FanControlMode::CustomCurve => {
                                        self.gpu_draft.fan_curve.evaluate_raw(temp_c as f32)
                                    }
                                };
                                self.telemetry
                                    .controls
                                    .set_gpu_fan_curve(self.gpu_draft.fan_curve.clone());
                                self.telemetry.controls.gpu_fan_daemon_enabled.store(
                                    self.gpu_draft.fan_curve.mode != FanControlMode::AutoDriver,
                                    Ordering::Relaxed,
                                );
                                match self.gpu_engine.apply_fan_target(
                                    gpu_idx,
                                    self.gpu_draft.fan_curve.mode,
                                    tgt,
                                ) {
                                    Ok(()) => self
                                        .action_logs
                                        .push(format!("Fan GPU aplicado: {tgt}%.")),
                                    Err(e) => self.action_logs.push(format!("Fan erro: {e}")),
                                }
                            }
                        });
                    });
                });
            });

            ui.add_space(12.0);

            // Row 3: Live GPU Telemetry History Charts
            ui.columns(2, |cols| {
                let temps: Vec<f64> = snap.history_gpu_temp.iter().copied().collect();
                let t_pill = format!("{temp_c}°C ATUAL");
                let f_pill = format!("{fan_pct}% FAN");
                glow_area_chart(
                    &mut cols[0],
                    "Histórico Térmico GPU (°C)",
                    &[(&t_pill, STATUS_OK), (&f_pill, TEXT_SECONDARY)],
                    &temps,
                    100.0,
                    STATUS_OK,
                    136.0,
                );

                let clocks: Vec<f64> = snap.history_gpu_clock.iter().copied().collect();
                let c_pill = format!("{core_clk} MHz");
                let p_pill = format!("{:.0}W", power_w);
                glow_area_chart(
                    &mut cols[1],
                    "Clock do Núcleo (MHz)",
                    &[(&c_pill, ACCENT_PRIMARY), (&p_pill, STATUS_WARN)],
                    &clocks,
                    3200.0,
                    ACCENT_PRIMARY,
                    136.0,
                );
            });
        });
    }
}

pub fn risk_color(risk: RiskLevel) -> Color32 {
    match risk {
        RiskLevel::Safe => STATUS_OK,
        RiskLevel::Advanced => STATUS_WARN,
        RiskLevel::Extreme => STATUS_DANGER,
    }
}
