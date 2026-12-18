use crate::app::{impact_tag, GgOptApp, ManagerSubTab, OcCalcMode, ProcSortBy};
use crate::theme::{
    ACCENT_CYAN, BG_CARD, BG_CARD_ALT, BORDER_SUBTLE, STATUS_ADV, STATUS_EXTREME, STATUS_SAFE,
    TEXT_MUTED,
};
use crate::widgets::{badge, pill_toggle};
use egui::{Color32, RichText, ScrollArea, Ui};
use gg_opt_core::{RiskLevel, SnapshotEngine, TweakCategory, TweakState};
use gg_opt_tweaks::m4_network::benchmark_dns_servers;
use gg_opt_win32::cleaner::{clean_junk_categories, format_bytes, scan_junk_categories};
use gg_opt_win32::commands::run_powershell;
use gg_opt_win32::ddcci::{list_ddcci_monitors, set_ddcci_vcp};
use gg_opt_win32::display_edid::{
    build_edid_override_block, calculate_cvt_rb2, calculate_qft_lvt, clear_edid_override,
    hot_restart_gpu_driver, patch_edid_vrr_range, read_active_monitors_edid, write_edid_override,
};
use gg_opt_win32::exterminator::{
    exterminate_target, is_ifeo_blocked, restore_target, ExterminateSafety,
};
use gg_opt_win32::managers::{
    list_installed_appx, list_startup_items, list_windows_services, remove_appx_package,
    toggle_startup_quarantine,
};
use gg_opt_win32::pci_msi::{
    enumerate_pci_msi_devices, set_pci_interrupt_affinity, set_pci_msi_supported,
};
use gg_opt_win32::process::{
    list_processes_detailed, set_process_affinity, set_process_priority,
    suspend_or_resume_process, terminate_process, trim_process_working_set, ProcessPriority,
};
use gg_opt_win32::services::{
    set_service_start_type, start_service, stop_service, ServiceStartType,
};
use std::sync::mpsc;
use std::time::{Duration, Instant};

impl GgOptApp {
    pub fn render_processes_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Gerenciador de Processos & Killer Ao Vivo");
            if ui.button("Atualizar Agora").clicked() {
                self.processes = list_processes_detailed();
            }
            ui.label("Busca:");
            ui.text_edit_singleline(&mut self.proc_search);
            ui.label("Ordenar:");
            ui.selectable_value(&mut self.proc_sort, ProcSortBy::RamDesc, "RAM (MB)");
            ui.selectable_value(&mut self.proc_sort, ProcSortBy::ThreadsDesc, "Threads");
            ui.selectable_value(&mut self.proc_sort, ProcSortBy::NameAsc, "Nome");
        });

        let total_ws: f64 = self.processes.iter().map(|p| p.working_set_mb).sum();
        ui.label(
            RichText::new(format!(
                "{} processos ativos | Soma de Working Set: {:.1} MB ({:.2} GB) | Afinidade disponível em {} núcleos lógicos",
                self.processes.len(),
                total_ws,
                total_ws / 1024.0,
                self.sys.cpu_logical_cores
            ))
            .size(12.0)
            .color(TEXT_MUTED),
        );
        ui.separator();

        let q = self.proc_search.to_lowercase();
        let mut list: Vec<_> = self
            .processes
            .iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
            .cloned()
            .collect();

        match self.proc_sort {
            ProcSortBy::RamDesc => {
                list.sort_by(|a, b| b.working_set_mb.total_cmp(&a.working_set_mb));
            }
            ProcSortBy::ThreadsDesc => {
                list.sort_by(|a, b| b.thread_count.cmp(&a.thread_count));
            }
            ProcSortBy::NameAsc => {
                list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            }
        }

        let logical_cores = self.sys.cpu_logical_cores.min(64).max(1);
        let all_mask: usize = if logical_cores >= usize::BITS as usize {
            usize::MAX
        } else {
            (1usize << logical_cores) - 1
        };
        let no_core0_mask = if logical_cores > 1 { all_mask & !1usize } else { all_mask };
        let upper_half_mask = if logical_cores >= 4 {
            let half = logical_cores / 2;
            all_mask & !((1usize << half) - 1)
        } else {
            all_mask
        };

        let mut refresh_needed = false;
        ScrollArea::vertical().show(ui, |ui| {
            for p in list.into_iter().take(160) {
                egui::Frame::none()
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&p.name).strong().size(13.0));
                            badge(ui, &format!("PID {}", p.pid), TEXT_MUTED);
                            badge(ui, &format!("{:.1} MB", p.working_set_mb), ACCENT_CYAN);
                            badge(ui, &format!("{} thr", p.thread_count), Color32::LIGHT_GRAY);
                            badge(ui, &p.priority_label, STATUS_SAFE);

                            if ui.small_button("Trim RAM").clicked() {
                                match trim_process_working_set(p.pid) {
                                    Ok(()) => {
                                        self.action_logs.push(format!("Trimmed {} ({})", p.name, p.pid));
                                        refresh_needed = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("Trim erro: {e}")),
                                }
                            }
                            if ui.small_button("Suspender").clicked() {
                                match suspend_or_resume_process(p.pid, true) {
                                    Ok(()) => self.action_logs.push(format!("Suspenso: {} ({})", p.name, p.pid)),
                                    Err(e) => self.action_logs.push(format!("Suspender erro: {e}")),
                                }
                            }
                            if ui.small_button("Resumir").clicked() {
                                match suspend_or_resume_process(p.pid, false) {
                                    Ok(()) => self.action_logs.push(format!("Resumido: {} ({})", p.name, p.pid)),
                                    Err(e) => self.action_logs.push(format!("Resumir erro: {e}")),
                                }
                            }
                            if ui.small_button("Baixa").clicked() {
                                let _ = set_process_priority(p.pid, ProcessPriority::BelowNormal);
                                refresh_needed = true;
                            }
                            if ui.small_button("Normal").clicked() {
                                let _ = set_process_priority(p.pid, ProcessPriority::Normal);
                                refresh_needed = true;
                            }
                            if ui.small_button("Alta").clicked() {
                                let _ = set_process_priority(p.pid, ProcessPriority::High);
                                refresh_needed = true;
                            }
                            if ui.small_button("Sem Core 0").clicked() {
                                let _ = set_process_affinity(p.pid, no_core0_mask);
                                self.action_logs.push(format!("Afinidade sem Core 0 aplicada em {}", p.name));
                            }
                            if ui.small_button("Núcleos Sup.").clicked() {
                                let _ = set_process_affinity(p.pid, upper_half_mask);
                                self.action_logs.push(format!("Afinidade metade superior em {}", p.name));
                            }
                            if ui
                                .small_button(RichText::new("MATAR").color(STATUS_EXTREME).strong())
                                .clicked()
                            {
                                match terminate_process(p.pid) {
                                    Ok(()) => {
                                        self.action_logs.push(format!("Processo encerrado: {} ({})", p.name, p.pid));
                                        refresh_needed = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("Erro ao matar: {e}")),
                                }
                            }
                        });
                    });
            }
        });
        if refresh_needed {
            self.processes = list_processes_detailed();
        }
    }

    pub fn render_cleaner_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Limpeza Profunda de Disco & Caches (GB)");
            let scanning = self.junk_scan_rx.is_some();
            if ui
                .add_enabled(!scanning, egui::Button::new("Escanear Lixo do Sistema"))
                .clicked()
            {
                let (tx, rx) = mpsc::channel();
                self.junk_scan_rx = Some(rx);
                std::thread::spawn(move || {
                    let _ = tx.send(scan_junk_categories());
                });
            }
            if ui.button("Selecionar Tudo").clicked() {
                self.selected_junk = self.junk_categories.iter().map(|c| c.id.clone()).collect();
            }
            let cleaning = self.junk_clean_rx.is_some();
            if ui
                .add_enabled(
                    !cleaning && !self.selected_junk.is_empty(),
                    egui::Button::new(RichText::new("Limpar Selecionados").strong().color(STATUS_SAFE)),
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
        });

        let total_found: u64 = self.junk_categories.iter().map(|c| c.size_bytes).sum();
        let total_files: usize = self.junk_categories.iter().map(|c| c.file_count).sum();
        ui.horizontal(|ui| {
            badge(
                ui,
                &format!("Detectado: {} ({total_files} arquivos)", format_bytes(total_found)),
                ACCENT_CYAN,
            );
            if let Some(res) = self.last_clean_result {
                badge(
                    ui,
                    &format!(
                        "Liberado na última limpeza: {} ({} removidos, {} em uso)",
                        format_bytes(res.freed_bytes),
                        res.deleted_files,
                        res.skipped_locked
                    ),
                    STATUS_SAFE,
                );
            }
        });
        ui.separator();

        if self.junk_categories.is_empty() {
            ui.label(
                RichText::new("Clique em 'Escanear Lixo do Sistema' para calcular Temp, Prefetch, Cache do Windows Update, Crash Dumps e Shader Caches.")
                    .color(TEXT_MUTED),
            );
            return;
        }

        ScrollArea::vertical().show(ui, |ui| {
            for cat in &self.junk_categories {
                let mut checked = self.selected_junk.contains(&cat.id);
                egui::Frame::none()
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if pill_toggle(ui, &mut checked).changed() {
                                if checked {
                                    self.selected_junk.insert(cat.id.clone());
                                } else {
                                    self.selected_junk.remove(&cat.id);
                                }
                            }
                            ui.label(RichText::new(&cat.name).strong().size(14.0));
                            badge(ui, &format_bytes(cat.size_bytes), ACCENT_CYAN);
                            badge(ui, &format!("{} arquivos", cat.file_count), TEXT_MUTED);
                        });
                        ui.label(RichText::new(&cat.description).size(12.0).color(TEXT_MUTED));
                        ui.label(
                            RichText::new(format!("Caminhos: {}", cat.paths.join(" | ")))
                                .size(11.0)
                                .color(Color32::GRAY),
                        );
                    });
            }
        });
    }

    pub fn render_managers_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Gerenciadores Reais: AppX, Serviços & Startup");
            ui.selectable_value(&mut self.manager_subtab, ManagerSubTab::Appx, "Apps UWP/AppX");
            ui.selectable_value(&mut self.manager_subtab, ManagerSubTab::Services, "Serviços Win32");
            ui.selectable_value(&mut self.manager_subtab, ManagerSubTab::Startup, "Inicialização (Autoruns)");
        });
        ui.separator();

        match self.manager_subtab {
            ManagerSubTab::Appx => {
                ui.horizontal(|ui| {
                    let loading = self.appx_rx.is_some();
                    if ui
                        .add_enabled(!loading, egui::Button::new("Carregar Apps Instalados"))
                        .clicked()
                    {
                        let (tx, rx) = mpsc::channel();
                        self.appx_rx = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(list_installed_appx());
                        });
                    }
                    ui.label("Filtrar:");
                    ui.text_edit_singleline(&mut self.manager_search);
                    if ui
                        .add_enabled(
                            !self.selected_appx.is_empty(),
                            egui::Button::new(
                                RichText::new(format!("Remover {} App(s)", self.selected_appx.len()))
                                    .color(STATUS_EXTREME)
                                    .strong(),
                            ),
                        )
                        .clicked()
                    {
                        let targets: Vec<String> = self.selected_appx.drain().collect();
                        for full in targets {
                            match remove_appx_package(&full) {
                                Ok(()) => self.action_logs.push(format!("AppX removido: {full}")),
                                Err(e) => self.action_logs.push(format!("Erro ao remover {full}: {e}")),
                            }
                        }
                        let (tx, rx) = mpsc::channel();
                        self.appx_rx = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(list_installed_appx());
                        });
                    }
                });
                let q = self.manager_search.to_lowercase();
                ScrollArea::vertical().show(ui, |ui| {
                    for app in &self.appx_items {
                        if !q.is_empty() && !app.name.to_lowercase().contains(&q) {
                            continue;
                        }
                        let mut sel = self.selected_appx.contains(&app.package_full_name);
                        egui::Frame::none()
                            .fill(BG_CARD)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .inner_margin(6.0)
                            .show(ui, |ui| {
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
                                        badge(ui, "PROTEGIDO", STATUS_SAFE);
                                    }
                                    ui.label(RichText::new(&app.name).strong());
                                    ui.label(RichText::new(&app.package_full_name).size(11.0).color(TEXT_MUTED));
                                });
                            });
                    }
                });
            }
            ManagerSubTab::Services => {
                ui.horizontal(|ui| {
                    if ui.button("Carregar Serviços").clicked() {
                        self.service_items = list_windows_services();
                    }
                    ui.label("Filtrar:");
                    ui.text_edit_singleline(&mut self.manager_search);
                    badge(ui, &format!("{} serviços", self.service_items.len()), ACCENT_CYAN);
                });
                let q = self.manager_search.to_lowercase();
                let mut reload = false;
                ScrollArea::vertical().show(ui, |ui| {
                    for svc in self.service_items.iter().filter(|s| {
                        q.is_empty()
                            || s.name.to_lowercase().contains(&q)
                            || s.display_name.to_lowercase().contains(&q)
                    }).take(180) {
                        egui::Frame::none()
                            .fill(BG_CARD)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(&svc.name).strong());
                                    ui.label(RichText::new(&svc.display_name).size(12.0).color(TEXT_MUTED));
                                    let st_col = match svc.start_type {
                                        ServiceStartType::Disabled => STATUS_EXTREME,
                                        ServiceStartType::Demand => STATUS_ADV,
                                        ServiceStartType::Auto => STATUS_SAFE,
                                        _ => ACCENT_CYAN,
                                    };
                                    badge(ui, &svc.start_type.to_string(), st_col);
                                    if ui.small_button("Desativar").clicked() {
                                        let _ = stop_service(&svc.name);
                                        let _ = set_service_start_type(&svc.name, ServiceStartType::Disabled);
                                        reload = true;
                                    }
                                    if ui.small_button("Manual").clicked() {
                                        let _ = set_service_start_type(&svc.name, ServiceStartType::Demand);
                                        reload = true;
                                    }
                                    if ui.small_button("Auto").clicked() {
                                        let _ = set_service_start_type(&svc.name, ServiceStartType::Auto);
                                        reload = true;
                                    }
                                    if ui.small_button("Parar").clicked() {
                                        let _ = stop_service(&svc.name);
                                    }
                                    if ui.small_button("Iniciar").clicked() {
                                        let _ = start_service(&svc.name);
                                    }
                                });
                            });
                    }
                });
                if reload {
                    self.service_items = list_windows_services();
                }
            }
            ManagerSubTab::Startup => {
                ui.horizontal(|ui| {
                    if ui.button("Escanear Inicialização").clicked() {
                        self.startup_items = list_startup_items();
                    }
                    ui.label("Filtrar:");
                    ui.text_edit_singleline(&mut self.manager_search);
                    badge(ui, &format!("{} entradas", self.startup_items.len()), ACCENT_CYAN);
                });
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
                        egui::Frame::none()
                            .fill(BG_CARD)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .inner_margin(7.0)
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(&item.name).strong());
                                    badge(ui, item.hive.as_str(), TEXT_MUTED);
                                    if item.quarantined {
                                        badge(ui, "QUARENTENA", STATUS_ADV);
                                        if ui.small_button("Restaurar").clicked() {
                                            let _ = toggle_startup_quarantine(item);
                                            reload = true;
                                        }
                                    } else {
                                        badge(ui, "ATIVO", STATUS_SAFE);
                                        if ui.small_button("Quarentenar").clicked() {
                                            let _ = toggle_startup_quarantine(item);
                                            reload = true;
                                        }
                                    }
                                });
                                ui.label(RichText::new(&item.command).size(11.0).color(TEXT_MUTED));
                            });
                    }
                });
                if reload {
                    self.startup_items = list_startup_items();
                }
            }
        }
    }

    pub fn render_display_oc_tab(&mut self, ui: &mut Ui) {
        ui.heading("GPU, Overclock de Monitor (CRU-Lite), VRR & DDC/CI");
        ui.separator();

        ScrollArea::vertical().show(ui, |ui| {
            // Monitor OC + VRR panel
            egui::Frame::none()
                .fill(BG_CARD)
                .stroke(egui::Stroke::new(1.0_f32, ACCENT_CYAN))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Monitor Overclock & EDID Override (Watchdog 15s)").strong().color(ACCENT_CYAN));
                        if ui.small_button("Recarregar EDIDs").clicked() {
                            self.monitors = read_active_monitors_edid();
                            self.sync_selected_monitor_fields();
                        }
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.label("Monitor:");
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
                            egui::ComboBox::from_id_salt("mon_combo_v2")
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
                        ui.selectable_value(&mut self.oc_mode, OcCalcMode::CvtRb2, "CVT-RB2 (Overclock)");
                        ui.selectable_value(&mut self.oc_mode, OcCalcMode::QftLvt, "QFT (Large Vertical Total)");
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
                    ui.label(
                        RichText::new(format!(
                            "Timing Calculado: {}x{} @ {:.2} Hz | Pixel Clock: {:.3} MHz | HTotal: {} | VTotal: {} (VBlank: {})",
                            timing.width, timing.height, timing.refresh_hz, timing.pixel_clock_mhz, timing.h_total, timing.v_total, timing.v_blank
                        ))
                        .size(12.0)
                        .color(STATUS_SAFE),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Aplicar Overclock EDID (Watchdog 15s)").clicked() {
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
                        if ui.button("Remover EDID_OVERRIDE & Reiniciar GPU").clicked() {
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

            // VRR Range Editor
            egui::Frame::none()
                .fill(BG_CARD)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("Editor de Faixa FreeSync / VRR (Bloco EDID 0xFD)").strong().color(ACCENT_CYAN));
                    ui.label(
                        RichText::new("Expanda LFC reduzindo o Hz mínimo ou elimine flicker em painéis VA/OLED ajustando a janela VRR.")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.horizontal(|ui| {
                        ui.label("VRR Mín (Hz):");
                        ui.add(egui::DragValue::new(&mut self.vrr_min_hz).range(20..=120));
                        ui.label("VRR Máx (Hz):");
                        ui.add(egui::DragValue::new(&mut self.vrr_max_hz).range(48..=540));
                        if ui.button("Gravar Faixa VRR (Watchdog 15s)").clicked() {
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
                                        self.action_logs.push(format!(
                                            "Faixa VRR atualizada para {}-{} Hz.",
                                            self.vrr_min_hz, self.vrr_max_hz
                                        ));
                                    }
                                    Err(e) => self.action_logs.push(format!("VRR erro: {e}")),
                                }
                            }
                        }
                    });
                });

            ui.add_space(10.0);

            // DDC/CI Physical Monitor Controls
            egui::Frame::none()
                .fill(BG_CARD)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Controle Hardware DDC/CI (Brilho & Contraste direto no Monitor)").strong().color(ACCENT_CYAN));
                        if ui.button("Detectar Monitores DDC/CI").clicked() {
                            self.ddcci_monitors = list_ddcci_monitors();
                        }
                    });
                    if self.ddcci_monitors.is_empty() {
                        ui.label(RichText::new("Clique em 'Detectar Monitores DDC/CI' para controlar o OSD via dxva2.dll.").size(12.0).color(TEXT_MUTED));
                    }
                    for mon in &mut self.ddcci_monitors {
                        egui::Frame::none().fill(BG_CARD_ALT).inner_margin(8.0).show(ui, |ui| {
                            ui.label(RichText::new(format!("#{} {}", mon.index, mon.description)).strong());
                            if let Some((cur, max)) = &mut mon.brightness {
                                ui.horizontal(|ui| {
                                    ui.label("Brilho:");
                                    if ui.add(egui::Slider::new(cur, 0..=*max)).drag_stopped() {
                                        let _ = set_ddcci_vcp(mon.index, 0x10, *cur);
                                    }
                                    if ui.small_button("Aplicar").clicked() {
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
                                    if ui.small_button("Aplicar").clicked() {
                                        let _ = set_ddcci_vcp(mon.index, 0x12, *cur);
                                    }
                                });
                            }
                        });
                    }
                });
        });
    }

    pub fn render_pci_network_tab(&mut self, ui: &mut Ui) {
        ui.heading("PCIe MSI Mode, Interrupt Affinity & Benchmark DNS");
        ui.separator();

        ScrollArea::vertical().show(ui, |ui| {
            // PCIe MSI + Core Affinity Grid
            egui::Frame::none()
                .fill(BG_CARD)
                .stroke(egui::Stroke::new(1.0_f32, ACCENT_CYAN))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Tabela Interativa PCIe MSI & Afinidade de Interrupção (IRQ)").strong().color(ACCENT_CYAN));
                        if ui.button("Escanear Dispositivos PCIe").clicked() {
                            self.pci_devices = enumerate_pci_msi_devices();
                        }
                    });
                    ui.label(
                        RichText::new("Ative MSI Mode e tire GPU / USB xHCI / Rede do Núcleo 0 para eliminar picos de latência DPC (requer reinício).")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );

                    let cores_to_show = self.sys.cpu_logical_cores.min(16).max(1);
                    let mut reload = false;
                    for dev in self.pci_devices.iter().take(20) {
                        egui::Frame::none()
                            .fill(BG_CARD_ALT)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    badge(ui, &dev.category, ACCENT_CYAN);
                                    ui.label(RichText::new(&dev.description).strong().size(12.5));

                                    let mut msi_on = dev.msi_supported == Some(true);
                                    ui.label("MSI:");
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

                                    ui.label("Núcleos:");
                                    for c in 0..cores_to_show {
                                        let bit = 1u64 << c;
                                        let active = (*mask & bit) != 0;
                                        let lbl = if active {
                                            RichText::new(format!("C{c}")).color(STATUS_SAFE).strong()
                                        } else {
                                            RichText::new(format!("C{c}")).color(TEXT_MUTED)
                                        };
                                        if ui.selectable_label(active, lbl).clicked() {
                                            *mask ^= bit;
                                        }
                                    }
                                    if ui.small_button("Aplicar Afinidade").clicked() {
                                        let arg = if *mask == 0 { None } else { Some(*mask) };
                                        match set_pci_interrupt_affinity(&dev.device_path, arg) {
                                            Ok(()) => {
                                                self.action_logs.push(format!("Afinidade IRQ salva para {}", dev.description));
                                                reload = true;
                                            }
                                            Err(e) => self.action_logs.push(format!("Afinidade erro: {e}")),
                                        }
                                    }
                                    if ui.small_button("Padrão").clicked() {
                                        *mask = 0;
                                        let _ = set_pci_interrupt_affinity(&dev.device_path, None);
                                        reload = true;
                                    }
                                });
                            });
                    }
                    if reload {
                        self.pci_devices = enumerate_pci_msi_devices();
                    }
                });

            ui.add_space(10.0);

            // Live DNS Benchmark with 1-Click Apply
            egui::Frame::none()
                .fill(BG_CARD)
                .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Benchmark DNS Paralelo (Aplicação 1-Clique)").strong().color(ACCENT_CYAN));
                        let running = self.dns_rx.is_some();
                        if ui.add_enabled(!running, egui::Button::new("Medir Latência DNS")).clicked() {
                            let (tx, rx) = mpsc::channel();
                            self.dns_rx = Some(rx);
                            std::thread::spawn(move || {
                                let _ = tx.send(benchmark_dns_servers());
                            });
                        }
                    });
                    for d in &self.dns_results {
                        ui.horizontal(|ui| {
                            let lat = match (d.avg_ms, d.jitter_ms) {
                                (Some(a), Some(j)) => format!("{a:.1} ms (±{j:.1} ms)"),
                                _ => "Timeout".into(),
                            };
                            ui.label(format!("{} ({})", d.provider, d.ip));
                            badge(ui, &lat, STATUS_SAFE);
                            if ui.small_button("Aplicar Este DNS").clicked() {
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
                    }
                });
        });
    }

    pub fn render_snapshots_tab(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Snapshots & Rollback 1-Clique");
            if ui.button("Atualizar").clicked() {
                self.snapshots = SnapshotEngine::list_snapshots();
            }
            if ui.button("Abrir Pasta no Explorer").clicked() {
                let root = SnapshotEngine::snapshots_root();
                let _ = std::fs::create_dir_all(&root);
                let _ = std::process::Command::new("explorer.exe").arg(root).spawn();
            }
        });
        ui.label(
            RichText::new(format!(
                "Diretório: {} (contém emergency_rollback.reg para Modo de Segurança / WinRE)",
                SnapshotEngine::snapshots_root().display()
            ))
            .size(12.0)
            .color(TEXT_MUTED),
        );
        ui.separator();

        ScrollArea::vertical().show(ui, |ui| {
            if self.snapshots.is_empty() {
                ui.label(RichText::new("Nenhum snapshot criado ainda. Snapshots são gerados automaticamente ao aplicar tweaks.").color(TEXT_MUTED));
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
                            badge(ui, &format!("{} alterações", s.entry_count), ACCENT_CYAN);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Rollback 1-Clique").clicked() {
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
                        ui.label(RichText::new(format!("ID: {} | {}", s.id, s.dir.display())).size(11.0).color(TEXT_MUTED));
                    });
            }
        });
    }

    pub fn render_exterminator_tab(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Exterminador de Processos Ruins & Bloqueio IFEO Anti-Respawn");
            if ui.button("Atualizar Status").clicked() {
                self.refresh_running_exes();
            }
            ui.label("Ativar escudo IFEO (Debugger=systray.exe):");
            pill_toggle(ui, &mut self.exterminator_ifeo);
            if ui
                .button(
                    RichText::new("Exterminar Todos Seguros (Safe)")
                        .strong()
                        .color(STATUS_SAFE),
                )
                .clicked()
            {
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
        });
        ui.label(
            RichText::new(
                "Encerra processos inúteis, desativa serviços/tarefas que os ressuscitam e aplica bloqueio IFEO permanente (processos vitais como WmiPrvSE, TextInputHost e WebView2 são blindados).",
            )
            .size(12.0)
            .color(TEXT_MUTED),
        );
        ui.separator();

        let total_est_mb: u32 = self.exterminator_targets.iter().map(|t| t.est_ram_mb).sum();
        badge(
            ui,
            &format!(
                "{} alvos mapeados | Economia estimada total: ~{} MB RAM",
                self.exterminator_targets.len(),
                total_est_mb
            ),
            ACCENT_CYAN,
        );
        ui.add_space(6.0);

        let targets = self.exterminator_targets.clone();
        let ifeo = self.exterminator_ifeo;
        let mut refresh = false;

        ScrollArea::vertical().show(ui, |ui| {
            for t in &targets {
                let running = self.running_exe_names.contains(&t.exe_name.to_lowercase());
                let blocked = is_ifeo_blocked(t.exe_name);
                let s_col = match t.safety {
                    ExterminateSafety::Safe => STATUS_SAFE,
                    ExterminateSafety::Advanced => STATUS_ADV,
                    ExterminateSafety::Extreme => STATUS_EXTREME,
                };

                egui::Frame::none()
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(t.display_name).strong().size(13.5));
                            badge(ui, t.exe_name, TEXT_MUTED);
                            badge(ui, t.category, ACCENT_CYAN);
                            badge(ui, &format!("~{} MB", t.est_ram_mb), STATUS_SAFE);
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
                                badge(ui, "RODANDO", STATUS_ADV);
                            } else {
                                badge(ui, "INATIVO", TEXT_MUTED);
                            }
                            if blocked {
                                badge(ui, "IFEO BLOQUEADO", STATUS_SAFE);
                            }

                            if ui
                                .small_button(RichText::new("Exterminar").color(STATUS_EXTREME).strong())
                                .clicked()
                            {
                                match exterminate_target(t, ifeo) {
                                    Ok(msg) => {
                                        self.action_logs.push(msg);
                                        refresh = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("Erro {}: {e}", t.exe_name)),
                                }
                            }
                            if ui.small_button("Restaurar").clicked() {
                                match restore_target(t) {
                                    Ok(msg) => {
                                        self.action_logs.push(msg);
                                        refresh = true;
                                    }
                                    Err(e) => self.action_logs.push(format!("Erro restaurar: {e}")),
                                }
                            }
                        });
                        ui.label(RichText::new(t.description).size(12.0).color(TEXT_MUTED));
                        if let Some(w) = t.warning {
                            ui.label(RichText::new(format!("Aviso: {w}")).size(11.5).color(STATUS_EXTREME));
                        }
                    });
            }
        });
        if refresh {
            self.refresh_running_exes();
        }
    }

    pub fn render_deep_regedit_tab(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Regedit Profundo, AutoLoggers & Linux-Lean (#57–#100)");
            if ui
                .button(RichText::new("Aplicar Pacote Regedit Seguro").color(STATUS_SAFE).strong())
                .clicked()
            {
                self.open_category_safe_modal(
                    &[TweakCategory::RegeditKernelUi, TweakCategory::RegeditNetStorage],
                    "Pacote Regedit Seguro (Kernel, UI, AFD, NTFS, StorPort)",
                );
            }
            if ui
                .button(RichText::new("Aplicar Pacote Linux-Lean Seguro").color(ACCENT_CYAN).strong())
                .clicked()
            {
                self.open_category_safe_modal(
                    &[TweakCategory::LinuxLeanDeep],
                    "Pacote Linux-Lean Seguro (AutoLoggers, Power GUIDs, Serviços Tier 1)",
                );
            }
        });

        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.regedit_filter_cat.is_none(), "Todos (#57–#100)")
                .clicked()
            {
                self.regedit_filter_cat = None;
            }
            for c in [
                TweakCategory::RegeditKernelUi,
                TweakCategory::RegeditNetStorage,
                TweakCategory::LinuxLeanDeep,
            ] {
                if ui
                    .selectable_label(self.regedit_filter_cat == Some(c), c.title())
                    .clicked()
                {
                    self.regedit_filter_cat = Some(c);
                }
            }
        });
        ui.separator();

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
                Some((
                    m,
                    t.check_hardware_guard(&self.sys),
                    t.plan_apply(&self.sys),
                ))
            })
            .collect();

        let mut action: Option<(&'static str, bool)> = None;
        ScrollArea::vertical().show(ui, |ui| {
            for (m, guard, diffs) in items {
                let state = self.states.get(m.id).cloned().unwrap_or(TweakState::NotApplied);
                egui::Frame::none()
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("#{:02} {}", m.number, m.name)).strong().size(13.5));
                            badge(ui, m.risk.label(), risk_color(m.risk));
                            badge(ui, impact_tag(m.category), ACCENT_CYAN);
                            let s_col = match state {
                                TweakState::Applied => STATUS_SAFE,
                                TweakState::Partial => STATUS_ADV,
                                TweakState::NotApplied => TEXT_MUTED,
                                TweakState::Unsupported(_) => STATUS_EXTREME,
                            };
                            badge(ui, state.label(), s_col);
                            if ui.small_button("Gravar").clicked() {
                                action = Some((m.id, false));
                            }
                            if ui.small_button("Reverter").clicked() {
                                action = Some((m.id, true));
                            }
                        });
                        ui.label(RichText::new(m.summary).size(12.0).color(TEXT_MUTED));
                        if let Some(g) = guard {
                            ui.label(RichText::new(format!("Guarda: {g}")).size(11.5).color(STATUS_ADV));
                        }
                        if let Some(w) = m.warning {
                            ui.label(RichText::new(format!("Aviso: {w}")).size(11.5).color(STATUS_EXTREME));
                        }
                        for d in diffs.iter().take(4) {
                            ui.label(
                                RichText::new(format!("  {}  :  {}  ->  {}", d.target, d.before, d.after))
                                    .size(11.0)
                                    .color(ACCENT_CYAN),
                            );
                        }
                        if diffs.len() > 4 {
                            ui.label(
                                RichText::new(format!("  ... +{} entradas adicionais (clique em Gravar para ver todas)", diffs.len() - 4))
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                            );
                        }
                    });
            }
        });
        if let Some((id, rev)) = action {
            self.open_single_tweak_modal(id, rev);
        }
    }
}

pub fn risk_color(risk: RiskLevel) -> Color32 {
    match risk {
        RiskLevel::Safe => STATUS_SAFE,
        RiskLevel::Advanced => STATUS_ADV,
        RiskLevel::Extreme => STATUS_EXTREME,
    }
}
