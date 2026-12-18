use crate::icons::{draw_icon, IconKind};
use crate::theme::{
    ACCENT_PRIMARY, ACCENT_PRIMARY_HOVER, BG_CANVAS, BG_INSET, BG_SIDEBAR, BG_SURFACE_ALT,
    BORDER_HAIRLINE, STATUS_DANGER, STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::widgets::{
    badge, card, card_accent, danger_button, hero_header, inset_box, pill_toggle, primary_button,
    sidebar_group_label, sidebar_nav_item, subtle_button,
};
use egui::{
    Align, Color32, Layout, Margin, Pos2, Rect, RichText, Rounding, ScrollArea, Sense, Stroke, Ui,
    Vec2,
};
use gg_opt_shield::types::{
    AuthenticodeStatus, NetConnectionEntry, PersistenceEntry, QuarantineEntry, RealtimeAlert,
    ScanMode, ShieldConfig, ShieldSnapshot, ThreatFinding, ThreatSeverity,
};
use gg_opt_shield::ShieldService;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShieldSubTab {
    #[default]
    Overview,
    Realtime,
    Persistence,
    Network,
    Quarantine,
    Settings,
}

#[derive(Default)]
pub struct ShieldUiState {
    pub subtab: ShieldSubTab,
    pub custom_scan_path: String,
    pub new_exclusion: String,
    pub action_feedback: Option<(bool, String)>,
}

pub fn render_shield_workspace(
    ctx: &egui::Context,
    shield: &ShieldService,
    ui_state: &mut ShieldUiState,
) {
    let snap = shield.snapshot();

    if snap.scan_progress.running {
        ctx.request_repaint_after(Duration::from_millis(60));
    }

    render_shield_sidebar(ctx, shield, &snap, ui_state);

    egui::CentralPanel::default()
        .frame(
            egui::Frame::none()
                .fill(BG_CANVAS)
                .inner_margin(Margin::symmetric(24.0, 20.0)),
        )
        .show(ctx, |ui| {
            ScrollArea::vertical()
                .id_salt(("gg_shield_main_scroll", ui_state.subtab as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    render_feedback_banner(ui, ui_state);
                    render_active_alert_strip(ui, shield, &snap, ui_state);

                    match ui_state.subtab {
                        ShieldSubTab::Overview => {
                            render_overview_tab(ctx, ui, shield, &snap, ui_state);
                        }
                        ShieldSubTab::Realtime => {
                            render_realtime_tab(ui, shield, &snap, ui_state);
                        }
                        ShieldSubTab::Persistence => {
                            render_persistence_tab(ui, shield, &snap, ui_state);
                        }
                        ShieldSubTab::Network => {
                            render_network_tab(ui, shield, &snap, ui_state);
                        }
                        ShieldSubTab::Quarantine => {
                            render_quarantine_tab(ui, shield, &snap, ui_state);
                        }
                        ShieldSubTab::Settings => {
                            render_settings_tab(ctx, ui, shield, &snap, ui_state);
                        }
                    }
                });
        });
}

fn render_shield_sidebar(
    ctx: &egui::Context,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
    ui_state: &mut ShieldUiState,
) {
    let unhandled_alerts = snap.alerts.iter().filter(|a| !a.handled).count();
    let critical_findings = snap
        .findings
        .iter()
        .filter(|f| f.severity == ThreatSeverity::Critical)
        .count();
    let suspicious_findings = snap
        .findings
        .iter()
        .filter(|f| f.severity == ThreatSeverity::Suspicious)
        .count();

    let shield_off = !snap.config.realtime_enabled && !snap.config.ransomware_honeypot_enabled;
    let has_critical = critical_findings > 0 || unhandled_alerts > 0;
    let has_suspicious = suspicious_findings > 0 || !snap.watcher_active;

    let (posture_color, posture_title) = if has_critical {
        (STATUS_DANGER, "AMEAÇA DETECTADA")
    } else if suspicious_findings > 0 {
        (STATUS_WARN, "ALERTA SUSPEITO")
    } else if shield_off {
        (TEXT_MUTED, "ESCUDO DESATIVADO")
    } else if has_suspicious {
        (STATUS_WARN, "PROTEÇÃO PAUSADA")
    } else {
        (STATUS_OK, "SISTEMA PROTEGIDO")
    };

    if has_critical {
        ctx.request_repaint_after(Duration::from_millis(120));
    }

    egui::SidePanel::left("shield_sidebar")
        .exact_width(228.0)
        .frame(
            egui::Frame::none()
                .fill(BG_SIDEBAR)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .inner_margin(Margin::symmetric(12.0, 14.0)),
        )
        .show(ctx, |ui| {
            inset_box(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let time = ui.ctx().input(|i| i.time as f32);
                    let pulse = 0.5 + 0.5 * (time * 2.8).sin();

                    let emblem_size = Vec2::splat(52.0);
                    let (rect, _) = ui.allocate_exact_size(emblem_size, Sense::hover());
                    if ui.is_rect_visible(rect) {
                        let center = rect.center();
                        let outer_alpha = if has_critical {
                            (28.0 + 36.0 * pulse) as u8
                        } else {
                            (18.0 + 16.0 * pulse) as u8
                        };
                        let outer_glow = Color32::from_rgba_unmultiplied(
                            posture_color.r(),
                            posture_color.g(),
                            posture_color.b(),
                            outer_alpha,
                        );
                        let ring_fill = Color32::from_rgba_unmultiplied(
                            posture_color.r(),
                            posture_color.g(),
                            posture_color.b(),
                            36,
                        );
                        let ring_stroke = Color32::from_rgba_unmultiplied(
                            posture_color.r(),
                            posture_color.g(),
                            posture_color.b(),
                            140,
                        );

                        ui.painter().circle_filled(center, 25.0, outer_glow);
                        ui.painter().circle_filled(center, 19.5, ring_fill);
                        ui.painter().circle_stroke(
                            center,
                            19.5,
                            Stroke::new(1.2_f32, ring_stroke),
                        );
                        draw_icon(ui.painter(), center, 21.0, IconKind::Shield, posture_color);
                    }

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(posture_title)
                            .size(12.5)
                            .strong()
                            .color(posture_color),
                    );

                    let canary_text = if snap.honeypot_armed {
                        "Anti-Ransomware Armado"
                    } else {
                        "Canário Desarmado"
                    };
                    ui.label(RichText::new(canary_text).size(10.5).color(TEXT_SECONDARY));

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Quarentena: {} · Alertas: {}",
                            snap.quarantine.len(),
                            unhandled_alerts
                        ))
                        .size(10.5)
                        .monospace()
                        .color(TEXT_MUTED),
                    );
                    ui.add_space(8.0);
                    if shield_off {
                        if primary_button(ui, "Ativar Proteção").clicked() {
                            shield.update_config(|c| {
                                c.realtime_enabled = true;
                                c.ransomware_honeypot_enabled = true;
                            });
                            shield.refresh_network();
                            ui_state.action_feedback = Some((
                                true,
                                "GG-SHIELD ativado: monitoramento em tempo real e anti-ransomware ligados."
                                    .into(),
                            ));
                        }
                    } else if subtle_button(ui, "Desativar Proteção").clicked() {
                        shield.update_config(|c| {
                            c.realtime_enabled = false;
                            c.ransomware_honeypot_enabled = false;
                        });
                        ui_state.action_feedback = Some((
                            true,
                            "GG-SHIELD desativado (apenas varreduras manuais permanecem disponíveis)."
                                .into(),
                        ));
                    }
                });
            });

            ui.add_space(8.0);
            sidebar_group_label(ui, "GG-SHIELD AV");

            let findings_badge = format!("{}", snap.findings.len());
            if sidebar_nav_item(
                ui,
                IconKind::Shield,
                "Scanner & Ameaças",
                Some(&findings_badge),
                ui_state.subtab == ShieldSubTab::Overview,
            )
            .clicked()
            {
                ui_state.subtab = ShieldSubTab::Overview;
            }

            let rt_badge = if snap.watcher_active { "ON" } else { "OFF" };
            if sidebar_nav_item(
                ui,
                IconKind::Processes,
                "Tempo Real & Escudo",
                Some(rt_badge),
                ui_state.subtab == ShieldSubTab::Realtime,
            )
            .clicked()
            {
                ui_state.subtab = ShieldSubTab::Realtime;
            }

            let pers_badge = format!("{}", snap.persistence.len());
            if sidebar_nav_item(
                ui,
                IconKind::Managers,
                "Caça Persistência",
                Some(&pers_badge),
                ui_state.subtab == ShieldSubTab::Persistence,
            )
            .clicked()
            {
                ui_state.subtab = ShieldSubTab::Persistence;
            }

            let suspicious_net = snap
                .net_connections
                .iter()
                .filter(|c| c.suspicious)
                .count();
            let net_badge = format!("{suspicious_net}");
            if sidebar_nav_item(
                ui,
                IconKind::Network,
                "Rede & Processos",
                Some(&net_badge),
                ui_state.subtab == ShieldSubTab::Network,
            )
            .clicked()
            {
                ui_state.subtab = ShieldSubTab::Network;
            }

            let quar_badge = format!("{}", snap.quarantine.len());
            if sidebar_nav_item(
                ui,
                IconKind::Snapshots,
                "Quarentena (.ggq)",
                Some(&quar_badge),
                ui_state.subtab == ShieldSubTab::Quarantine,
            )
            .clicked()
            {
                ui_state.subtab = ShieldSubTab::Quarantine;
            }

            if sidebar_nav_item(
                ui,
                IconKind::Regedit,
                "Exclusões & Cloud Intel",
                None,
                ui_state.subtab == ShieldSubTab::Settings,
            )
            .clicked()
            {
                ui_state.subtab = ShieldSubTab::Settings;
            }
        });
}

fn render_feedback_banner(ui: &mut Ui, ui_state: &mut ShieldUiState) {
    let Some((ok, msg)) = ui_state.action_feedback.as_ref() else {
        return;
    };
    let ok = *ok;
    let accent = if ok { STATUS_OK } else { STATUS_DANGER };
    let msg_text = msg.clone();
    let mut dismiss = false;

    card_accent(ui, accent, |ui| {
        ui.horizontal(|ui| {
            badge(ui, if ok { "SUCESSO" } else { "ERRO" }, accent);
            ui.label(RichText::new(msg_text).size(12.5).color(TEXT_PRIMARY));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if subtle_button(ui, "Fechar").clicked() {
                    dismiss = true;
                }
            });
        });
    });

    if dismiss {
        ui_state.action_feedback = None;
    }
    ui.add_space(10.0);
}

fn render_active_alert_strip(
    ui: &mut Ui,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
    ui_state: &mut ShieldUiState,
) {
    let unhandled: Vec<&RealtimeAlert> = snap.alerts.iter().filter(|a| !a.handled).collect();
    if unhandled.is_empty() {
        return;
    }

    for alert in unhandled.iter().take(3) {
        let matching_finding_id = alert.path.as_ref().and_then(|p| {
            snap.findings
                .iter()
                .find(|f| &f.path == p)
                .map(|f| f.id.clone())
        });

        card_accent(ui, STATUS_DANGER, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        badge(
                            ui,
                            if alert.is_ransomware_canary {
                                "CANÁRIO ANTI-RANSOMWARE"
                            } else {
                                "ALERTA TEMPO REAL"
                            },
                            STATUS_DANGER,
                        );
                        badge(ui, &format!("Risco {}/100", alert.score), STATUS_WARN);
                        ui.label(
                            RichText::new(&alert.title)
                                .size(13.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                    });
                    ui.label(
                        RichText::new(&alert.details)
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                    );
                    if let Some(path) = &alert.path {
                        ui.label(
                            RichText::new(format!("Alvo: {}", path.display()))
                                .size(11.0)
                                .monospace()
                                .color(TEXT_MUTED),
                        );
                    }
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if subtle_button(ui, "Dispensar").clicked() {
                        shield.dismiss_alert(&alert.id);
                    }
                    if alert.is_ransomware_canary {
                        if let Some(pid) = alert.pid {
                            if danger_button(ui, &format!("Matar PID {pid}")).clicked() {
                                match shield.kill_pid(pid) {
                                    Ok(()) => {
                                        shield.dismiss_alert(&alert.id);
                                        ui_state.action_feedback =
                                            Some((true, format!("Processo PID {pid} encerrado.")));
                                    }
                                    Err(e) => {
                                        ui_state.action_feedback = Some((false, e));
                                    }
                                }
                            }
                        }
                    } else if let Some(fid) = &matching_finding_id {
                        if danger_button(ui, "Quarentenar").clicked() {
                            match shield.quarantine_threat(fid) {
                                Ok(entry) => {
                                    shield.dismiss_alert(&alert.id);
                                    ui_state.action_feedback = Some((
                                        true,
                                        format!("Arquivo {} movido para quarentena.", entry.file_name),
                                    ));
                                }
                                Err(e) => {
                                    ui_state.action_feedback = Some((false, e));
                                }
                            }
                        }
                    } else if let Some(path) = &alert.path {
                        if danger_button(ui, "Quarentenar").clicked() {
                            shield.start_scan(ScanMode::CustomPath, Some(path.clone()));
                            shield.dismiss_alert(&alert.id);
                            ui_state.action_feedback = Some((
                                true,
                                format!("Inspecionando {} para quarentena.", path.display()),
                            ));
                        }
                    } else if let Some(pid) = alert.pid {
                        if danger_button(ui, &format!("Matar PID {pid}")).clicked() {
                            match shield.kill_pid(pid) {
                                Ok(()) => {
                                    shield.dismiss_alert(&alert.id);
                                    ui_state.action_feedback =
                                        Some((true, format!("Processo PID {pid} encerrado.")));
                                }
                                Err(e) => {
                                    ui_state.action_feedback = Some((false, e));
                                }
                            }
                        }
                    }
                });
            });
        });
        ui.add_space(8.0);
    }
}

fn render_overview_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
    ui_state: &mut ShieldUiState,
) {
    ui.horizontal(|ui| {
        hero_header(
            ui,
            IconKind::Shield,
            "Scanner & Ameaças",
            "Motor heurístico local, análise PE/entropia, AMSI, Authenticode e nuvem",
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            badge(
                ui,
                &format!("Neutralizadas: {}", snap.config.total_threats_neutralized),
                STATUS_OK,
            );
            badge(
                ui,
                &format!("Varreduras: {}", snap.config.total_scans_run),
                ACCENT_PRIMARY,
            );
        });
    });
    ui.add_space(14.0);

    // Quick Scan Action Cards
    let is_running = snap.scan_progress.running;
    ui.add_enabled_ui(!is_running, |ui| {
        ui.columns(4, |cols| {
            if scan_mode_card(
                &mut cols[0],
                IconKind::Bolt,
                "Varredura Relâmpago",
                "Processos ativos, Temp, AppData e Startup.",
                ACCENT_PRIMARY,
                "Iniciar Relâmpago",
            ) {
                shield.start_scan(ScanMode::Quick, None);
            }

            if scan_mode_card(
                &mut cols[1],
                IconKind::Shield,
                "Varredura Completa",
                "Auditoria profunda em diretórios críticos.",
                ACCENT_PRIMARY,
                "Iniciar Completa",
            ) {
                shield.start_scan(ScanMode::Full, None);
            }

            if scan_mode_card(
                &mut cols[2],
                IconKind::Network,
                "Memória & Rede",
                "Binários carregados na RAM e sockets TCP.",
                STATUS_OK,
                "Escanear Memória",
            ) {
                shield.start_scan(ScanMode::MemoryAndNet, None);
            }

            if scan_mode_card(
                &mut cols[3],
                IconKind::Exterminator,
                "Testar Antivírus (EICAR)",
                "Gera assinatura padrão EICAR e valida detecção.",
                STATUS_WARN,
                "Executar Teste",
            ) {
                match shield.trigger_eicar_test() {
                    Ok(path) => {
                        ui_state.action_feedback = Some((
                            true,
                            format!(
                                "Arquivo de teste EICAR criado em {} — varredura iniciada.",
                                path.display()
                            ),
                        ));
                    }
                    Err(e) => {
                        ui_state.action_feedback = Some((false, e));
                    }
                }
            }
        });
    });

    ui.add_space(12.0);

    // Custom Path Bar
    card(ui, |ui| {
        ui.label(
            RichText::new("Varredura Direcionada (Pasta ou Arquivo)")
                .size(13.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 148.0).max(160.0);
            ui.add_sized(
                Vec2::new(input_w, 32.0),
                egui::TextEdit::singleline(&mut ui_state.custom_scan_path)
                    .hint_text(r"Ex: C:\Users\Usuario\Downloads\arquivo.exe"),
            );
            ui.add_enabled_ui(!is_running, |ui| {
                if primary_button(ui, "Escanear Alvo").clicked() {
                    let trimmed = ui_state.custom_scan_path.trim();
                    if trimmed.is_empty() {
                        ui_state.action_feedback = Some((
                            false,
                            "Informe o caminho de um arquivo ou pasta para escanear.".into(),
                        ));
                    } else {
                        shield.start_scan(ScanMode::CustomPath, Some(PathBuf::from(trimmed)));
                    }
                }
            });
        });
    });

    // Live Scan Progress Card
    if snap.scan_progress.running {
        ui.add_space(12.0);
        render_scan_progress_card(ctx, ui, shield, snap);
    } else if let Some(summary) = &snap.scan_progress.last_completed_summary {
        ui.add_space(10.0);
        inset_box(ui, |ui| {
            ui.horizontal(|ui| {
                badge(ui, "ÚLTIMA VARREDURA", STATUS_OK);
                ui.label(RichText::new(summary).size(12.0).color(TEXT_SECONDARY));
            });
        });
    }

    ui.add_space(16.0);

    // Findings List Header
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Ameaças & Suspeitas Detectadas")
                .size(16.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        badge(
            ui,
            &format!("{} itens", snap.findings.len()),
            if snap.findings.is_empty() {
                STATUS_OK
            } else {
                STATUS_DANGER
            },
        );
    });
    ui.add_space(8.0);

    if snap.findings.is_empty() {
        card_accent(ui, STATUS_OK, |ui| {
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                if ui.is_rect_visible(icon_rect) {
                    draw_icon(
                        ui.painter(),
                        icon_rect.center(),
                        22.0,
                        IconKind::Check,
                        STATUS_OK,
                    );
                }
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Nenhuma ameaça ativa encontrada")
                            .size(14.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(
                            "O sistema está limpo. Use 'Varredura Relâmpago' ou 'Testar Antivírus (EICAR)' para validar a proteção.",
                        )
                        .size(12.0)
                        .color(TEXT_MUTED),
                    );
                });
            });
        });
    } else {
        for finding in &snap.findings {
            render_finding_card(ui, shield, ui_state, finding);
            ui.add_space(10.0);
        }
    }
}

fn scan_mode_card(
    ui: &mut Ui,
    icon: IconKind,
    title: &str,
    desc: &str,
    accent: Color32,
    btn_label: &str,
) -> bool {
    let mut clicked = false;
    egui::Frame::none()
        .fill(BG_SURFACE_ALT)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_min_height(118.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                if ui.is_rect_visible(rect) {
                    let fill =
                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28);
                    ui.painter()
                        .rect_filled(rect, Rounding::same(7.0), fill);
                    draw_icon(ui.painter(), rect.center(), 14.0, icon, accent);
                }
                ui.label(RichText::new(title).size(13.0).strong().color(TEXT_PRIMARY));
            });
            ui.add_space(6.0);
            ui.label(RichText::new(desc).size(11.3).color(TEXT_MUTED));
            ui.add_space(10.0);
            if subtle_button(ui, btn_label).clicked() {
                clicked = true;
            }
        });
    clicked
}

fn render_scan_progress_card(
    ctx: &egui::Context,
    ui: &mut Ui,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
) {
    let prog = &snap.scan_progress;
    let total = prog.files_total_est.max(1);
    let frac = (prog.files_scanned as f32 / total as f32).clamp(0.02, 1.0);
    let pct = (frac * 100.0).round() as u32;
    let mode_label = prog
        .mode
        .map(|m| m.label())
        .unwrap_or("Varredura em Andamento");

    card_accent(ui, ACCENT_PRIMARY, |ui| {
        ui.horizontal(|ui| {
            badge(ui, "ESCANEANDO", ACCENT_PRIMARY);
            ui.label(
                RichText::new(format!("{mode_label} — {pct}%"))
                    .size(14.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_button(ui, "Cancelar").clicked() {
                    shield.cancel_scan();
                }
            });
        });

        ui.add_space(8.0);
        let bar_size = Vec2::new(ui.available_width().max(120.0), 9.0);
        let (bar_rect, _) = ui.allocate_exact_size(bar_size, Sense::hover());
        if ui.is_rect_visible(bar_rect) {
            ui.painter().rect(
                bar_rect,
                Rounding::same(4.5),
                BG_INSET,
                Stroke::new(1.0_f32, BORDER_HAIRLINE),
            );
            let fill_w = (bar_rect.width() * frac).max(8.0);
            let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
            ui.painter()
                .rect_filled(fill_rect, Rounding::same(4.5), ACCENT_PRIMARY);

            let t = ctx.input(|i| i.time as f32);
            let shimmer_x = bar_rect.left() + ((t * 180.0) % fill_w.max(1.0));
            let tip = Pos2::new(shimmer_x.min(fill_rect.right()), bar_rect.center().y);
            ui.painter()
                .circle_filled(tip, 3.5, ACCENT_PRIMARY_HOVER);
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "Arquivos: {} / ~{}",
                    prog.files_scanned, prog.files_total_est
                ))
                .size(11.5)
                .monospace()
                .color(TEXT_SECONDARY),
            );
            ui.label(
                RichText::new(format!("Ameaças: {}", prog.threats_found))
                    .size(11.5)
                    .strong()
                    .color(if prog.threats_found > 0 {
                        STATUS_DANGER
                    } else {
                        STATUS_OK
                    }),
            );
            ui.label(
                RichText::new(format!("Suspeitos: {}", prog.suspicious_found))
                    .size(11.5)
                    .strong()
                    .color(if prog.suspicious_found > 0 {
                        STATUS_WARN
                    } else {
                        TEXT_MUTED
                    }),
            );
        });
        ui.label(
            RichText::new(&prog.current_path)
                .size(11.0)
                .monospace()
                .color(TEXT_MUTED),
        );
    });
}

fn render_finding_card(
    ui: &mut Ui,
    shield: &ShieldService,
    ui_state: &mut ShieldUiState,
    finding: &ThreatFinding,
) {
    let sev_color = match finding.severity {
        ThreatSeverity::Critical => STATUS_DANGER,
        ThreatSeverity::Suspicious => STATUS_WARN,
        ThreatSeverity::Clean => STATUS_OK,
    };

    card_accent(ui, sev_color, |ui| {
        ui.horizontal(|ui| {
            badge(ui, &format!("RISCO {}/100", finding.score), sev_color);
            badge(ui, finding.severity.label(), sev_color);
            ui.label(
                RichText::new(&finding.threat_name)
                    .size(14.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(&finding.detected_at)
                        .size(11.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            });
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(&finding.file_name)
                    .size(12.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(format!("· {}", finding.path.display()))
                    .size(11.5)
                    .monospace()
                    .color(TEXT_SECONDARY),
            );
            ui.label(
                RichText::new(format!("({})", format_bytes(finding.size_bytes)))
                    .size(11.0)
                    .color(TEXT_MUTED),
            );
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let (auth_label, auth_color) = authenticode_badge(&finding.authenticode);
            badge(ui, &auth_label, auth_color);

            let ent_color = if finding.max_entropy >= 7.2 {
                STATUS_DANGER
            } else if finding.max_entropy >= 6.6 {
                STATUS_WARN
            } else {
                TEXT_SECONDARY
            };
            badge(
                ui,
                &format!("Entropia: {:.2}", finding.max_entropy),
                ent_color,
            );

            if finding.amsi_flagged {
                badge(ui, "AMSI: SINALIZADO", STATUS_DANGER);
            } else {
                badge(ui, "AMSI: Limpo", STATUS_OK);
            }

            if let Some(cv) = &finding.cloud_verdict {
                let cv_color = if cv.malicious {
                    STATUS_DANGER
                } else {
                    STATUS_OK
                };
                let mut label = format!("Cloud ({}): {}", cv.provider, cv.summary);
                if let Some((mal, total)) = cv.detections {
                    label = format!("Cloud ({}): {mal}/{total} · {}", cv.provider, cv.summary);
                }
                if let Some(fam) = &cv.family {
                    label.push_str(&format!(" [{fam}]"));
                }
                badge(ui, &label, cv_color);
            }
        });

        if !finding.reasons.is_empty() {
            ui.add_space(8.0);
            inset_box(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                for reason in &finding.reasons {
                    ui.label(
                        RichText::new(format!("• {reason}"))
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
                }
                let short_hash: String = finding.sha256.chars().take(24).collect();
                if !short_hash.is_empty() {
                    ui.label(
                        RichText::new(format!("SHA-256: {short_hash}…"))
                            .size(10.5)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                }
            });
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, "Quarentenar").clicked() {
                match shield.quarantine_threat(&finding.id) {
                    Ok(entry) => {
                        ui_state.action_feedback = Some((
                            true,
                            format!(
                                "{} isolado no cofre ({}).",
                                entry.file_name, entry.vault_file
                            ),
                        ));
                    }
                    Err(e) => {
                        ui_state.action_feedback = Some((false, e));
                    }
                }
            }

            if danger_button(ui, "Exterminar Agora").clicked() {
                match shield.destroy_threat(&finding.id) {
                    Ok(msg) => {
                        ui_state.action_feedback = Some((true, msg));
                    }
                    Err(e) => {
                        ui_state.action_feedback = Some((false, e));
                    }
                }
            }

            if subtle_button(ui, "Checar Nuvem").clicked() {
                shield.query_cloud_for_finding(&finding.id);
                ui_state.action_feedback = Some((
                    true,
                    format!(
                        "Consulta MalwareBazaar/VirusTotal iniciada para {}.",
                        finding.file_name
                    ),
                ));
            }

            if subtle_button(ui, "Permitir (Excluir)").clicked() {
                shield.allow_and_exclude_finding(&finding.id);
                ui_state.action_feedback = Some((
                    true,
                    format!(
                        "{} permitido e adicionado à lista de exclusões.",
                        finding.file_name
                    ),
                ));
            }
        });
    });
}

fn authenticode_badge(status: &AuthenticodeStatus) -> (String, Color32) {
    let color = match status {
        AuthenticodeStatus::TrustedMicrosoft | AuthenticodeStatus::ValidSigned(_) => STATUS_OK,
        AuthenticodeStatus::NotExecutable => TEXT_SECONDARY,
        AuthenticodeStatus::Unsigned => STATUS_WARN,
        AuthenticodeStatus::InvalidOrTampered => STATUS_DANGER,
    };
    (status.label(), color)
}

fn render_realtime_tab(
    ui: &mut Ui,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
    ui_state: &mut ShieldUiState,
) {
    hero_header(
        ui,
        IconKind::Processes,
        "Tempo Real & Anti-Ransomware",
        "Monitoramento contínuo de criação/modificação e armadilha canário contra criptografia",
    );
    ui.add_space(14.0);

    card(ui, |ui| {
        // Real-Time Watcher toggle
        let mut rt = snap.config.realtime_enabled;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Monitor em Tempo Real (Read/Change Watcher)")
                            .size(13.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    badge(
                        ui,
                        if snap.watcher_active { "ATIVO" } else { "INATIVO" },
                        if snap.watcher_active {
                            STATUS_OK
                        } else {
                            STATUS_WARN
                        },
                    );
                });
                ui.label(
                    RichText::new(
                        "Analisa instantaneamente novos executáveis e scripts criados em Downloads, Temp e AppData.",
                    )
                    .size(11.8)
                    .color(TEXT_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill_toggle(ui, &mut rt).changed() {
                    shield.update_config(|c: &mut ShieldConfig| c.realtime_enabled = rt);
                }
            });
        });

        ui.add_space(12.0);

        // Anti-Ransomware Honeypot Canary toggle
        let mut hp = snap.config.ransomware_honeypot_enabled;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Armadilha Anti-Ransomware (Honeypot/Canary)")
                            .size(13.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    badge(
                        ui,
                        if snap.honeypot_armed {
                            "ARMADO"
                        } else {
                            "DESARMADO"
                        },
                        if snap.honeypot_armed {
                            STATUS_OK
                        } else {
                            STATUS_WARN
                        },
                    );
                });
                ui.label(
                    RichText::new(
                        "Mantém um arquivo isca monitorado para detectar adulteração ou criptografia em massa.",
                    )
                    .size(11.8)
                    .color(TEXT_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill_toggle(ui, &mut hp).changed() {
                    shield.update_config(|c: &mut ShieldConfig| c.ransomware_honeypot_enabled = hp);
                }
            });
        });

        ui.add_space(6.0);
        inset_box(ui, |ui| {
            let canary_display = if snap.honeypot_canary_path.is_empty() {
                "Caminho do arquivo canário ainda não inicializado."
            } else {
                &snap.honeypot_canary_path
            };
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Arquivo Canário:")
                        .size(11.5)
                        .strong()
                        .color(TEXT_SECONDARY),
                );
                ui.label(
                    RichText::new(canary_display)
                        .size(11.5)
                        .monospace()
                        .color(if snap.honeypot_armed {
                            STATUS_OK
                        } else {
                            TEXT_MUTED
                        }),
                );
            });
        });

        ui.add_space(12.0);

        // Auto-quarantine toggle
        let mut aq = snap.config.auto_quarantine_critical;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Quarentena Automática para Ameaças Críticas")
                        .size(13.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(
                        "Move automaticamente detecções críticas do monitor em tempo real para o cofre .ggq.",
                    )
                    .size(11.8)
                    .color(TEXT_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill_toggle(ui, &mut aq).changed() {
                    shield.update_config(|c: &mut ShieldConfig| c.auto_quarantine_critical = aq);
                }
            });
        });
    });

    ui.add_space(14.0);

    // Recent Real-Time Alerts Log
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Histórico de Alertas em Tempo Real")
                    .size(14.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            badge(
                ui,
                &format!("{} alertas", snap.alerts.len()),
                if snap.alerts.iter().any(|a| !a.handled) {
                    STATUS_DANGER
                } else {
                    ACCENT_PRIMARY
                },
            );
        });
        ui.add_space(8.0);

        if snap.alerts.is_empty() {
            ui.label(
                RichText::new("Nenhum alerta em tempo real registrado até o momento.")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
        } else {
            for alert in &snap.alerts {
                render_alert_row(ui, shield, ui_state, snap, alert);
                ui.add_space(6.0);
            }
        }
    });

    if !snap.status_log.is_empty() {
        ui.add_space(12.0);
        card(ui, |ui| {
            ui.label(
                RichText::new("Log de Telemetria do Motor")
                    .size(13.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(6.0);
            inset_box(ui, |ui| {
                for line in snap.status_log.iter().rev().take(12) {
                    ui.label(
                        RichText::new(line)
                            .size(11.0)
                            .monospace()
                            .color(TEXT_SECONDARY),
                    );
                }
            });
        });
    }
}

fn render_alert_row(
    ui: &mut Ui,
    shield: &ShieldService,
    ui_state: &mut ShieldUiState,
    snap: &ShieldSnapshot,
    alert: &RealtimeAlert,
) {
    let accent = if !alert.handled {
        STATUS_DANGER
    } else {
        TEXT_MUTED
    };

    inset_box(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    if alert.is_ransomware_canary {
                        badge(ui, "CANÁRIO", STATUS_DANGER);
                    }
                    badge(
                        ui,
                        if alert.handled { "Tratado" } else { "Ativo" },
                        accent,
                    );
                    badge(ui, &format!("Score {}", alert.score), STATUS_WARN);
                    ui.label(
                        RichText::new(&alert.title)
                            .size(12.8)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(&alert.timestamp)
                            .size(10.8)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                });
                ui.label(
                    RichText::new(&alert.details)
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );
                if let Some(p) = &alert.path {
                    ui.label(
                        RichText::new(format!("Arquivo: {}", p.display()))
                            .size(11.0)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                }
            });

            if !alert.handled {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if subtle_button(ui, "Dispensar").clicked() {
                        shield.dismiss_alert(&alert.id);
                    }
                    if let Some(p) = &alert.path {
                        if let Some(f) = snap.findings.iter().find(|f| &f.path == p) {
                            if danger_button(ui, "Quarentenar").clicked() {
                                match shield.quarantine_threat(&f.id) {
                                    Ok(entry) => {
                                        shield.dismiss_alert(&alert.id);
                                        ui_state.action_feedback = Some((
                                            true,
                                            format!("{} movido para quarentena.", entry.file_name),
                                        ));
                                    }
                                    Err(e) => {
                                        ui_state.action_feedback = Some((false, e));
                                    }
                                }
                            }
                        }
                    }
                });
            }
        });
    });
}

fn render_persistence_tab(
    ui: &mut Ui,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
    ui_state: &mut ShieldUiState,
) {
    ui.horizontal(|ui| {
        hero_header(
            ui,
            IconKind::Managers,
            "Caçador de Persistência",
            "Auditoria de Registro Run/RunOnce, Winlogon, IFEO, Tarefas Agendadas, Serviços e WMI",
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, "Escanear Inicialização & Registro").clicked() {
                shield.refresh_persistence();
                ui_state.action_feedback = Some((
                    true,
                    "Varredura de persistência no Registro e Inicialização executada.".into(),
                ));
            }
        });
    });
    ui.add_space(14.0);

    if snap.persistence.is_empty() {
        card(ui, |ui| {
            ui.label(
                RichText::new("Nenhuma entrada de persistência auditada.")
                    .size(14.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(
                    "Clique em 'Escanear Inicialização & Registro' para inspecionar chaves Run, IFEO, Winlogon, Tarefas Agendadas e WMI.",
                )
                .size(12.0)
                .color(TEXT_MUTED),
            );
        });
        return;
    }

    for entry in &snap.persistence {
        render_persistence_card(ui, shield, ui_state, entry);
        ui.add_space(10.0);
    }
}

fn render_persistence_card(
    ui: &mut Ui,
    shield: &ShieldService,
    ui_state: &mut ShieldUiState,
    entry: &PersistenceEntry,
) {
    let risk_col = if entry.risk_score >= 70 {
        STATUS_DANGER
    } else if entry.risk_score >= 40 {
        STATUS_WARN
    } else {
        ACCENT_PRIMARY
    };

    card_accent(ui, risk_col, |ui| {
        ui.horizontal(|ui| {
            badge(ui, entry.kind.label(), ACCENT_PRIMARY);
            badge(
                ui,
                if entry.signed {
                    "Assinado"
                } else {
                    "Sem Assinatura"
                },
                if entry.signed { STATUS_OK } else { STATUS_WARN },
            );
            badge(ui, &format!("Risco {}/100", entry.risk_score), risk_col);
            ui.label(
                RichText::new(&entry.name)
                    .size(13.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_button(ui, "Remover Entrada").clicked() {
                    match shield.remove_persistence_entry(&entry.id) {
                        Ok(msg) => {
                            ui_state.action_feedback = Some((true, msg));
                        }
                        Err(e) => {
                            ui_state.action_feedback = Some((false, e));
                        }
                    }
                }
            });
        });

        ui.add_space(6.0);
        inset_box(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.label(
                RichText::new(format!("Local: {}", entry.location))
                    .size(11.2)
                    .monospace()
                    .color(TEXT_SECONDARY),
            );
            ui.label(
                RichText::new(format!("Comando: {}", entry.command))
                    .size(11.2)
                    .monospace()
                    .color(TEXT_PRIMARY),
            );
            if let Some(bin) = &entry.binary_path {
                ui.label(
                    RichText::new(format!("Binário: {bin}"))
                        .size(11.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            }
            if !entry.risk_reason.is_empty() {
                ui.label(
                    RichText::new(format!("Motivo: {}", entry.risk_reason))
                        .size(11.5)
                        .color(risk_col),
                );
            }
        });
    });
}

fn render_network_tab(
    ui: &mut Ui,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
    ui_state: &mut ShieldUiState,
) {
    hero_header(
        ui,
        IconKind::Network,
        "Monitor Rede & Processos",
        "Inspeção de conexões TCP ativas, detecção Stratum/C2 e bloqueio por arquivo Hosts",
    );
    ui.add_space(14.0);

    card(ui, |ui| {
        ui.horizontal(|ui| {
            if primary_button(ui, "Atualizar Conexões TCP").clicked() {
                shield.refresh_network();
                ui_state.action_feedback =
                    Some((true, "Tabela de conexões TCP atualizada.".into()));
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut c2 = snap.config.c2_hosts_shield_enabled;
                if pill_toggle(ui, &mut c2).changed() {
                    match shield.toggle_c2_hosts_shield(c2) {
                        Ok(()) => {
                            let state_str = if c2 { "ativado" } else { "desativado" };
                            ui_state.action_feedback = Some((
                                true,
                                format!("Escudo C2 / Mineração (Hosts) {state_str}."),
                            ));
                        }
                        Err(e) => {
                            ui_state.action_feedback = Some((false, e));
                        }
                    }
                }
                badge(
                    ui,
                    if snap.config.c2_hosts_shield_enabled {
                        "ATIVO"
                    } else {
                        "INATIVO"
                    },
                    if snap.config.c2_hosts_shield_enabled {
                        STATUS_OK
                    } else {
                        TEXT_MUTED
                    },
                );
                ui.label(
                    RichText::new("Escudo C2 / Mineração (Hosts)")
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
            });
        });
    });

    ui.add_space(12.0);

    if snap.net_connections.is_empty() {
        card(ui, |ui| {
            ui.label(
                RichText::new("Nenhuma conexão TCP carregada")
                    .size(14.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(
                    "Clique em 'Atualizar Conexões TCP' para listar processos conectados e detectar pools de mineração ou C2.",
                )
                .size(12.0)
                .color(TEXT_MUTED),
            );
        });
        return;
    }

    // Prioritize suspicious connections (Stratum mining / unsigned Temp-AppData) first
    let mut ordered: Vec<&NetConnectionEntry> = snap.net_connections.iter().collect();
    ordered.sort_by_key(|c| (!c.suspicious, c.pid));

    for conn in ordered {
        render_network_card(ui, shield, ui_state, conn);
        ui.add_space(8.0);
    }
}

fn render_network_card(
    ui: &mut Ui,
    shield: &ShieldService,
    ui_state: &mut ShieldUiState,
    conn: &NetConnectionEntry,
) {
    let draw_inner = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    if conn.suspicious {
                        badge(ui, "SUSPEITO", STATUS_DANGER);
                    } else {
                        badge(ui, &conn.state, ACCENT_PRIMARY);
                    }
                    badge(ui, &format!("PID {}", conn.pid), TEXT_SECONDARY);
                    ui.label(
                        RichText::new(&conn.process_name)
                            .size(13.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                });

                ui.label(
                    RichText::new(format!(
                        "{}  →  {}:{}",
                        conn.local_addr, conn.remote_ip, conn.remote_port
                    ))
                    .size(12.0)
                    .monospace()
                    .color(if conn.suspicious {
                        STATUS_WARN
                    } else {
                        TEXT_SECONDARY
                    }),
                );

                if !conn.exe_path.is_empty() {
                    ui.label(
                        RichText::new(&conn.exe_path)
                            .size(11.0)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                }

                if let Some(reason) = &conn.reason {
                    ui.label(
                        RichText::new(format!("Alerta: {reason}"))
                            .size(11.5)
                            .strong()
                            .color(STATUS_DANGER),
                    );
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_button(ui, "Matar Processo (PID)").clicked() {
                    match shield.kill_pid(conn.pid) {
                        Ok(()) => {
                            ui_state.action_feedback = Some((
                                true,
                                format!(
                                    "Processo {} (PID {}) encerrado com sucesso.",
                                    conn.process_name, conn.pid
                                ),
                            ));
                        }
                        Err(e) => {
                            ui_state.action_feedback = Some((false, e));
                        }
                    }
                }
            });
        });
    };

    if conn.suspicious {
        card_accent(ui, STATUS_DANGER, draw_inner);
    } else {
        card(ui, draw_inner);
    }
}

fn render_quarantine_tab(
    ui: &mut Ui,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
    ui_state: &mut ShieldUiState,
) {
    hero_header(
        ui,
        IconKind::Snapshots,
        "Cofre Quarentena (.ggq)",
        "Ameaças neutralizadas e isoladas de forma segura com criptografia XOR/envelope .ggq",
    );
    ui.add_space(14.0);

    if snap.quarantine.is_empty() {
        card_accent(ui, STATUS_OK, |ui| {
            ui.label(
                RichText::new("Cofre de quarentena vazio")
                    .size(14.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new("Nenhum arquivo neutralizado no cofre .ggq no momento.")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
        });
        return;
    }

    for entry in &snap.quarantine {
        render_quarantine_card(ui, shield, ui_state, entry);
        ui.add_space(10.0);
    }
}

fn render_quarantine_card(
    ui: &mut Ui,
    shield: &ShieldService,
    ui_state: &mut ShieldUiState,
    entry: &QuarantineEntry,
) {
    card_accent(ui, STATUS_WARN, |ui| {
        ui.horizontal(|ui| {
            badge(ui, &format!("Score {}/100", entry.score), STATUS_DANGER);
            ui.label(
                RichText::new(&entry.threat_name)
                    .size(14.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(format!("({})", entry.file_name))
                    .size(12.5)
                    .color(TEXT_SECONDARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(&entry.quarantined_at)
                        .size(11.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            });
        });

        ui.add_space(6.0);
        inset_box(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.label(
                RichText::new(format!("Caminho Original: {}", entry.original_path))
                    .size(11.5)
                    .monospace()
                    .color(TEXT_SECONDARY),
            );
            ui.label(
                RichText::new(format!("SHA-256: {}", entry.sha256))
                    .size(11.0)
                    .monospace()
                    .color(TEXT_MUTED),
            );
            ui.label(
                RichText::new(format!(
                    "Tamanho Original: {} · Cofre: {}",
                    format_bytes(entry.original_size),
                    entry.vault_file
                ))
                .size(11.0)
                .monospace()
                .color(TEXT_MUTED),
            );
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if subtle_button(ui, "Restaurar").clicked() {
                match shield.restore_from_quarantine(&entry.id) {
                    Ok(restored) => {
                        ui_state.action_feedback = Some((
                            true,
                            format!("Arquivo restaurado para {}", restored.display()),
                        ));
                    }
                    Err(e) => {
                        ui_state.action_feedback = Some((false, e));
                    }
                }
            }

            if danger_button(ui, "Destruir (Shred)").clicked() {
                match shield.shred_quarantine(&entry.id) {
                    Ok(()) => {
                        ui_state.action_feedback = Some((
                            true,
                            format!(
                                "{} sobrescrito e destruído permanentemente.",
                                entry.file_name
                            ),
                        ));
                    }
                    Err(e) => {
                        ui_state.action_feedback = Some((false, e));
                    }
                }
            }
        });
    });
}

fn render_settings_tab(
    ctx: &egui::Context,
    ui: &mut Ui,
    shield: &ShieldService,
    snap: &ShieldSnapshot,
    ui_state: &mut ShieldUiState,
) {
    hero_header(
        ui,
        IconKind::Regedit,
        "Exclusões & Cloud Intel",
        "Proteção anti-falso-positivo para jogos, inteligência MalwareBazaar/VirusTotal e exclusões",
    );
    ui.add_space(14.0);

    card(ui, |ui| {
        let mut ex_games = snap.config.exclude_game_folders;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Excluir pastas de Jogos (Anti-False Positive)")
                        .size(13.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(
                        "Ignora automaticamente bibliotecas Steam, Epic, Riot, Battle.net e Xbox para evitar falsos positivos em anti-cheats.",
                    )
                    .size(11.8)
                    .color(TEXT_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill_toggle(ui, &mut ex_games).changed() {
                    shield.update_config(|c: &mut ShieldConfig| c.exclude_game_folders = ex_games);
                }
            });
        });

        ui.add_space(12.0);

        let mut mb_enabled = snap.config.cloud_lookup_enabled;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("MalwareBazaar Cloud Intel (Consulta por Hash)")
                        .size(13.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(
                        "Consulta apenas hashes SHA-256 na base MalwareBazaar (nenhum arquivo é enviado).",
                    )
                    .size(11.8)
                    .color(TEXT_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill_toggle(ui, &mut mb_enabled).changed() {
                    shield.update_config(|c: &mut ShieldConfig| c.cloud_lookup_enabled = mb_enabled);
                }
            });
        });

        ui.add_space(14.0);
        ui.label(
            RichText::new("VirusTotal API v3 Key (Opcional)")
                .size(13.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);

        let vt_id = egui::Id::new("gg_shield_vt_key_draft");
        let mut vt_draft = ctx.data_mut(|d| {
            if let Some(existing) = d.get_temp::<String>(vt_id) {
                existing
            } else {
                let initial = snap.config.virustotal_api_key.clone();
                d.insert_temp(vt_id, initial.clone());
                initial
            }
        });

        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 135.0).max(160.0);
            let resp = ui.add_sized(
                Vec2::new(input_w, 32.0),
                egui::TextEdit::singleline(&mut vt_draft)
                    .password(true)
                    .hint_text("Cole sua API key VirusTotal v3..."),
            );
            if resp.changed() {
                ctx.data_mut(|d| d.insert_temp(vt_id, vt_draft.clone()));
            }
            if primary_button(ui, "Salvar Chave").clicked() {
                let cleaned = vt_draft.trim().to_string();
                ctx.data_mut(|d| d.insert_temp(vt_id, cleaned.clone()));
                shield.update_config(|c: &mut ShieldConfig| c.virustotal_api_key = cleaned);
                ui_state.action_feedback = Some((
                    true,
                    "Chave da API VirusTotal v3 salva com sucesso.".into(),
                ));
            }
        });
    });

    ui.add_space(14.0);

    // Exclusions Manager
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Lista de Exclusões Personalizadas")
                    .size(14.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            badge(
                ui,
                &format!("{} itens", snap.config.exclusions.len()),
                ACCENT_PRIMARY,
            );
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 165.0).max(160.0);
            ui.add_sized(
                Vec2::new(input_w, 32.0),
                egui::TextEdit::singleline(&mut ui_state.new_exclusion)
                    .hint_text(r"Ex: C:\MeusJogos ou C:\Ferramentas\app.exe"),
            );
            if primary_button(ui, "Adicionar Exclusão").clicked() {
                let trimmed = ui_state.new_exclusion.trim().to_string();
                if trimmed.is_empty() {
                    ui_state.action_feedback = Some((
                        false,
                        "Digite um caminho ou nome válido para adicionar às exclusões.".into(),
                    ));
                } else {
                    let item = trimmed.clone();
                    shield.update_config(|c: &mut ShieldConfig| {
                        if !c.exclusions.iter().any(|e| e.eq_ignore_ascii_case(&item)) {
                            c.exclusions.push(item);
                        }
                    });
                    ui_state.new_exclusion.clear();
                    ui_state.action_feedback = Some((
                        true,
                        format!("Exclusão adicionada: {trimmed}"),
                    ));
                }
            }
        });

        ui.add_space(10.0);

        if snap.config.exclusions.is_empty() {
            ui.label(
                RichText::new("Nenhuma exclusão manual configurada.")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
        } else {
            for excl in &snap.config.exclusions {
                let excl_val = excl.clone();
                inset_box(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&excl_val)
                                .size(12.0)
                                .monospace()
                                .color(TEXT_SECONDARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if danger_button(ui, "Remover").clicked() {
                                let target = excl_val.clone();
                                shield.update_config(|c: &mut ShieldConfig| {
                                    c.exclusions.retain(|x| x != &target);
                                });
                                ui_state.action_feedback = Some((
                                    true,
                                    format!("Exclusão removida: {excl_val}"),
                                ));
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        }
    });
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}
