use crate::theme::{
    ACCENT_PRIMARY, BG_CANVAS, BG_INSET, BG_SIDEBAR, BG_SURFACE, BG_SURFACE_ALT, BORDER_HAIRLINE,
    BORDER_STRONG, STATUS_DANGER, STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::widgets::{
    badge, card, card_accent, danger_button, inset_box, modal_scrim, pill_toggle, primary_button,
    segmented_bar, subtle_button,
};
use egui::{
    Align, Align2, Color32, FontId, Key, Layout, Margin, Pos2, Rect, RichText, Rounding,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use gg_opt_win32::speake::{
    CallState, CloudConfig, NoiseSuppressionLevel, PttKey, SpeakeFriend, SpeakeService,
    SpeakeSnapshot, VoiceInputMode, VoiceQuality, SUPABASE_SCHEMA_SQL,
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct SpeakeUiState {
    pub selected_friend_id: Option<String>,
    pub show_voice_settings: bool,
    pub show_friend_requests: bool,
    pub show_add_friend_modal: bool,
    pub add_friend_name: String,
    pub add_friend_tag: String,
    pub add_friend_error: Option<String>,
    pub chat_draft: String,
    pub display_name_draft: String,
    pub display_name_initialized: bool,
    pub cloud_draft: CloudConfig,
    pub cloud_draft_initialized: bool,
    pub copied_feedback_until: Option<Instant>,
    pub sql_copied_until: Option<Instant>,
}

pub fn render_speake_workspace(
    ctx: &egui::Context,
    speake: &SpeakeService,
    ui_state: &mut SpeakeUiState,
) {
    let snap = speake.snapshot();
    if !ui_state.display_name_initialized {
        ui_state.display_name_draft = snap.display_name.clone();
        ui_state.display_name_initialized = true;
    }
    if !ui_state.cloud_draft_initialized {
        ui_state.cloud_draft = snap.cloud_cfg.clone();
        ui_state.cloud_draft_initialized = true;
    }

    // Auto-select incoming caller or first friend if selection became invalid
    if let Some(ref sel) = ui_state.selected_friend_id {
        if !snap.friends.iter().any(|f| &f.id == sel) {
            ui_state.selected_friend_id = snap.friends.first().map(|f| f.id.clone());
        }
    } else if !snap.friends.is_empty() {
        ui_state.selected_friend_id = snap.friends.first().map(|f| f.id.clone());
    }

    if !ui_state.show_voice_settings && snap.mic_test_active {
        speake.toggle_mic_test();
    }

    if !ui_state.show_voice_settings && !ui_state.show_friend_requests {
        if let Some(ref sel_id) = ui_state.selected_friend_id {
            if snap.friends.iter().any(|f| &f.id == sel_id && f.unread > 0) {
                speake.mark_read(sel_id);
            }
        }
    }

    render_speake_sidebar(ctx, speake, &snap, ui_state);

    egui::CentralPanel::default()
        .frame(
            egui::Frame::none()
                .fill(BG_CANVAS)
                .inner_margin(Margin::symmetric(20.0, 16.0)),
        )
        .show(ctx, |ui| {
            // Top Incoming Call Banner
            if let CallState::IncomingRing {
                friend_id,
                friend_name,
                from_tag,
                ..
            } = &snap.call_state
            {
                card_accent(ui, STATUS_OK, |ui| {
                    ui.horizontal(|ui| {
                        draw_avatar(ui, friend_name, 38.0, true, true);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("{friend_name} está te ligando"))
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!("Chamada Online via Nuvem · {from_tag}"))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if danger_button(ui, "Recusar").clicked() {
                                speake.hangup_call();
                            }
                            if emerald_button(ui, "Atender Voz").clicked() {
                                ui_state.selected_friend_id = Some(friend_id.clone());
                                ui_state.show_voice_settings = false;
                                ui_state.show_friend_requests = false;
                                speake.accept_call();
                            }
                        });
                    });
                });
                ui.add_space(12.0);
            }

            // Compact Persistent Active/Outgoing Call Banner when in Settings or Friend Requests
            if ui_state.show_voice_settings || ui_state.show_friend_requests {
                let active_banner = match &snap.call_state {
                    CallState::Active {
                        friend_id,
                        friend_name,
                        started_at,
                        ..
                    } => Some((
                        friend_id.clone(),
                        format!(
                            "Em chamada com {friend_name} ({:02}:{:02})",
                            started_at.elapsed().as_secs() / 60,
                            started_at.elapsed().as_secs() % 60
                        ),
                    )),
                    CallState::OutgoingRing { friend_id, .. } => {
                        let fname = snap
                            .friends
                            .iter()
                            .find(|f| &f.id == friend_id)
                            .map(|f| f.name.as_str())
                            .unwrap_or("Amigo");
                        Some((friend_id.clone(), format!("Chamando {fname}...")))
                    }
                    _ => None,
                };
                if let Some((fid, banner_txt)) = active_banner {
                    card_accent(ui, STATUS_OK, |ui| {
                        ui.horizontal(|ui| {
                            badge(ui, "VOZ ATIVA", STATUS_OK);
                            ui.label(
                                RichText::new(banner_txt)
                                    .size(13.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if danger_button(ui, "Desligar").clicked() {
                                    speake.hangup_call();
                                }
                                if subtle_button(ui, "Voltar à Chamada").clicked() {
                                    ui_state.selected_friend_id = Some(fid);
                                    ui_state.show_voice_settings = false;
                                    ui_state.show_friend_requests = false;
                                }
                            });
                        });
                    });
                    ui.add_space(10.0);
                }
            }

            if ui_state.show_voice_settings {
                render_voice_studio(ctx, ui, speake, &snap, ui_state);
            } else if ui_state.show_friend_requests {
                render_friend_requests_view(ui, speake, &snap, ui_state);
            } else {
                render_friend_chat_view(ui, speake, &snap, ui_state);
            }
        });

    if ui_state.show_add_friend_modal {
        render_add_friend_modal(ctx, speake, ui_state);
    }
}

// ============================================================================
// Left Sidebar (Discord Identity, Friends List & Bottom Voice Control Dock)
// ============================================================================

fn render_speake_sidebar(
    ctx: &egui::Context,
    speake: &SpeakeService,
    snap: &SpeakeSnapshot,
    ui_state: &mut SpeakeUiState,
) {
    egui::SidePanel::left("speake_sidebar")
        .exact_width(272.0)
        .frame(
            egui::Frame::none()
                .fill(BG_SIDEBAR)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .inner_margin(Margin::symmetric(12.0, 12.0)),
        )
        .show(ctx, |ui| {
            // 1. User Discord Identity & Cloud Status Card
            egui::Frame::none()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::same(10.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let in_call = matches!(snap.call_state, CallState::Active { .. });
                        draw_avatar(
                            ui,
                            &snap.display_name,
                            36.0,
                            snap.supabase_connected,
                            snap.local_speaking && !snap.voice_cfg.muted,
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let te = egui::TextEdit::singleline(&mut ui_state.display_name_draft)
                                .desired_width(172.0)
                                .font(FontId::proportional(13.5))
                                .text_color(TEXT_PRIMARY)
                                .frame(false);
                            let resp = ui.add(te);
                            if resp.lost_focus() {
                                let trimmed = ui_state.display_name_draft.trim();
                                if trimmed.is_empty() {
                                    ui_state.display_name_draft = snap.display_name.clone();
                                } else if trimmed != snap.display_name {
                                    speake.set_display_name(trimmed);
                                }
                            }

                            let (status_lbl, status_col) = if in_call {
                                let label = snap
                                    .turn_latency_ms
                                    .map(|m| format!("EM CALL · {m}ms"))
                                    .unwrap_or_else(|| "EM CALL".into());
                                (label, STATUS_OK)
                            } else if snap.supabase_connected {
                                if !snap.turn_ready {
                                    ("ONLINE · SEM TURN".into(), STATUS_WARN)
                                } else {
                                    let ping = snap
                                        .turn_latency_ms
                                        .map(|m| format!("ONLINE · {m}ms"))
                                        .unwrap_or_else(|| "ONLINE · VOZ OK".into());
                                    (ping, STATUS_OK)
                                }
                            } else if snap.supabase_error.is_some() {
                                ("ERRO NUVEM".to_string(), STATUS_DANGER)
                            } else {
                                ("CONECTANDO...".to_string(), STATUS_WARN)
                            };
                            let resp = ui.scope(|ui| badge(ui, &status_lbl, status_col)).response;
                            if let Some(ref err) = snap.supabase_error {
                                resp.on_hover_text(err);
                            }
                        });
                    });

                    ui.add_space(8.0);
                    let copied_active = ui_state
                        .copied_feedback_until
                        .map(|t| t > Instant::now())
                        .unwrap_or(false);
                    let copy_txt = if copied_active {
                        format!("Tag Copiada: {}", snap.user_tag)
                    } else {
                        format!("Copiar Tag ({})", snap.user_tag)
                    };
                    if dock_toggle_btn_full(
                        ui,
                        &copy_txt,
                        copied_active,
                        if copied_active { STATUS_OK } else { ACCENT_PRIMARY },
                    )
                    .clicked()
                    {
                        ctx.copy_text(snap.user_tag.clone());
                        ui_state.copied_feedback_until =
                            Some(Instant::now() + Duration::from_secs(2));
                    }
                });

            ui.add_space(10.0);

            // 2. Add Friend Button & Friend Requests Tab Button
            if ui
                .add_sized(
                    Vec2::new(ui.available_width(), 32.0),
                    egui::Button::new(
                        RichText::new("+ Adicionar Amigo")
                            .strong()
                            .size(12.5)
                            .color(Color32::WHITE),
                    )
                    .fill(ACCENT_PRIMARY)
                    .rounding(Rounding::same(8.0)),
                )
                .clicked()
            {
                ui_state.add_friend_name.clear();
                ui_state.add_friend_tag.clear();
                ui_state.add_friend_error = None;
                ui_state.show_add_friend_modal = true;
            }

            ui.add_space(6.0);
            let incoming_cnt = snap.friend_requests.iter().filter(|r| r.incoming).count();
            let total_req_cnt = snap.friend_requests.len();
            let req_btn_label = if incoming_cnt == 1 {
                "Pedidos de Amizade (1 novo)".to_string()
            } else if incoming_cnt > 1 {
                format!("Pedidos de Amizade ({incoming_cnt} novos)")
            } else if total_req_cnt > 0 {
                format!("Pedidos de Amizade ({total_req_cnt})")
            } else {
                "Pedidos de Amizade".to_string()
            };
            let req_active = ui_state.show_friend_requests && !ui_state.show_voice_settings;
            let req_accent = if incoming_cnt > 0 {
                STATUS_OK
            } else {
                ACCENT_PRIMARY
            };
            if dock_toggle_btn_full(
                ui,
                &req_btn_label,
                req_active || incoming_cnt > 0,
                req_accent,
            )
            .clicked()
            {
                ui_state.show_friend_requests = !ui_state.show_friend_requests;
                if ui_state.show_friend_requests {
                    ui_state.show_voice_settings = false;
                }
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("AMIGOS")
                        .size(10.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let on_cnt = snap.friends.iter().filter(|f| f.online).count();
                    ui.label(
                        RichText::new(format!("{on_cnt}/{} online", snap.friends.len()))
                            .size(10.0)
                            .color(TEXT_MUTED),
                    );
                });
            });
            ui.add_space(4.0);

            // 3. Friends ScrollArea leaving fixed height for Voice Control Dock
            let dock_reserve = 104.0;
            let list_h = (ui.available_height() - dock_reserve).max(90.0);
            ScrollArea::vertical()
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if snap.friends.is_empty() {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Nenhum amigo ainda.\nAdicione pela Tag Nome#1234.")
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    }
                    for friend in &snap.friends {
                        render_friend_row(ui, speake, snap, ui_state, friend);
                        ui.add_space(4.0);
                    }
                });

            ui.add_space((ui.available_height() - (dock_reserve - 6.0)).max(4.0));

            // 4. Bottom Voice Control Dock
            egui::Frame::none()
                .fill(BG_INSET)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .rounding(Rounding::same(9.0))
                .inner_margin(Margin::same(9.0))
                .show(ui, |ui| {
                    let status_txt = if snap.voice_cfg.muted {
                        ("Microfone Mutado", STATUS_DANGER)
                    } else if snap.voice_cfg.deafened {
                        ("Áudio Ensurdecido", STATUS_WARN)
                    } else if matches!(snap.call_state, CallState::Active { .. }) {
                        ("Em Chamada Online", STATUS_OK)
                    } else if matches!(snap.call_state, CallState::OutgoingRing { .. }) {
                        ("Chamando...", STATUS_WARN)
                    } else if matches!(snap.call_state, CallState::IncomingRing { .. }) {
                        ("Recebendo Chamada", STATUS_OK)
                    } else if snap.mic_test_active {
                        ("Testando Mic", STATUS_WARN)
                    } else {
                        ("Voz Pronta", TEXT_SECONDARY)
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(status_txt.0)
                                .size(11.0)
                                .strong()
                                .color(status_txt.1),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(snap.voice_cfg.noise_suppression.label())
                                    .size(10.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    // Mini Mic Level Strip
                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
                    if ui.is_rect_visible(bar_rect) {
                        ui.painter()
                            .rect_filled(bar_rect, Rounding::same(2.0), BG_SURFACE_ALT);
                        let norm = ((snap.local_mic_db + 60.0) / 60.0).clamp(0.0, 1.0);
                        if norm > 0.02 && !snap.voice_cfg.muted {
                            let fill_w = bar_rect.width() * norm;
                            let fill_rect = Rect::from_min_size(
                                bar_rect.min,
                                Vec2::new(fill_w, bar_rect.height()),
                            );
                            let col = if snap.local_speaking {
                                STATUS_OK
                            } else {
                                ACCENT_PRIMARY
                            };
                            ui.painter()
                                .rect_filled(fill_rect, Rounding::same(2.0), col);
                        }
                    }
                    ui.add_space(7.0);
                    ui.columns(3, |cols| {
                        let mute_lbl = if snap.voice_cfg.muted { "Mutado" } else { "Mutar" };
                        if dock_toggle_btn_full(
                            &mut cols[0],
                            mute_lbl,
                            snap.voice_cfg.muted,
                            STATUS_DANGER,
                        )
                        .clicked()
                        {
                            speake.update_voice_cfg(|c| c.muted = !c.muted);
                        }
                        let deaf_lbl = if snap.voice_cfg.deafened {
                            "Surdo"
                        } else {
                            "Ensurdecer"
                        };
                        if dock_toggle_btn_full(
                            &mut cols[1],
                            deaf_lbl,
                            snap.voice_cfg.deafened,
                            STATUS_WARN,
                        )
                        .clicked()
                        {
                            speake.update_voice_cfg(|c| c.deafened = !c.deafened);
                        }
                        if dock_toggle_btn_full(
                            &mut cols[2],
                            "Voz",
                            ui_state.show_voice_settings,
                            ACCENT_PRIMARY,
                        )
                        .clicked()
                        {
                            ui_state.show_voice_settings = !ui_state.show_voice_settings;
                            if ui_state.show_voice_settings {
                                ui_state.show_friend_requests = false;
                            }
                        }
                    });
                });
        });
}

fn render_friend_row(
    ui: &mut Ui,
    speake: &SpeakeService,
    snap: &SpeakeSnapshot,
    ui_state: &mut SpeakeUiState,
    friend: &SpeakeFriend,
) {
    let selected = !ui_state.show_voice_settings
        && !ui_state.show_friend_requests
        && ui_state.selected_friend_id.as_deref() == Some(&friend.id);
    let in_call_with = matches!(
        &snap.call_state,
        CallState::Active { friend_id, .. } | CallState::OutgoingRing { friend_id, .. }
            if friend_id == &friend.id
    );

    let bg = if selected {
        Color32::from_rgba_unmultiplied(ACCENT_PRIMARY.r(), ACCENT_PRIMARY.g(), ACCENT_PRIMARY.b(), 28)
    } else {
        BG_SURFACE
    };
    let border = if in_call_with {
        STATUS_OK
    } else if selected {
        ACCENT_PRIMARY
    } else {
        BORDER_HAIRLINE
    };

    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(8.0, 7.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let text_max_w = (ui.available_width() - 72.0).max(60.0);
                let info_resp = ui
                    .horizontal(|ui| {
                        draw_avatar(ui, &friend.name, 30.0, friend.online, in_call_with);
                        ui.vertical(|ui| {
                            ui.set_max_width(text_max_w);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&friend.name)
                                        .size(12.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                )
                                .truncate(),
                            );
                            let sub = if in_call_with {
                                "Em chamada"
                            } else if friend.online {
                                "Online"
                            } else {
                                "Offline"
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{sub} · {}", friend.tag))
                                        .size(10.0)
                                        .color(if in_call_with || friend.online {
                                            STATUS_OK
                                        } else {
                                            TEXT_MUTED
                                        }),
                                )
                                .truncate(),
                            );
                        });
                    })
                    .response;

                if info_resp.interact(Sense::click()).clicked() {
                    ui_state.selected_friend_id = Some(friend.id.clone());
                    ui_state.show_voice_settings = false;
                    ui_state.show_friend_requests = false;
                    speake.mark_read(&friend.id);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("×").size(13.0).color(TEXT_MUTED))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                        )
                        .on_hover_text("Remover amigo")
                        .clicked()
                    {
                        speake.remove_friend(&friend.id);
                    }
                    if friend.unread > 0 {
                        badge(ui, &friend.unread.to_string(), ACCENT_PRIMARY);
                    } else if !in_call_with && matches!(snap.call_state, CallState::Idle) {
                        let call_btn = egui::Button::new(
                            RichText::new("Voz").size(10.5).strong().color(STATUS_OK),
                        )
                        .fill(Color32::from_rgba_unmultiplied(
                            STATUS_OK.r(),
                            STATUS_OK.g(),
                            STATUS_OK.b(),
                            22,
                        ))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(STATUS_OK.r(), STATUS_OK.g(), STATUS_OK.b(), 70),
                        ))
                        .rounding(Rounding::same(5.0));
                        if ui.add(call_btn).clicked() {
                            ui_state.selected_friend_id = Some(friend.id.clone());
                            ui_state.show_voice_settings = false;
                            ui_state.show_friend_requests = false;
                            speake.start_call(&friend.id);
                        }
                    }
                });
            });
        });
}

// ============================================================================
// Central View 0: Pedidos de Amizade (Recebidos & Enviados)
// ============================================================================

fn render_friend_requests_view(
    ui: &mut Ui,
    speake: &SpeakeService,
    snap: &SpeakeSnapshot,
    ui_state: &mut SpeakeUiState,
) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new("Pedidos de Amizade")
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(
                        "Ninguém aparece na sua lista nem pode te chamar sem você aceitar o pedido.",
                    )
                    .size(12.0)
                    .color(TEXT_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "+ Enviar Pedido").clicked() {
                    ui_state.add_friend_name.clear();
                    ui_state.add_friend_tag.clear();
                    ui_state.add_friend_error = None;
                    ui_state.show_add_friend_modal = true;
                }
                if !snap.friends.is_empty() && subtle_button(ui, "Voltar ao Chat").clicked() {
                    ui_state.show_friend_requests = false;
                }
            });
        });
    });

    ui.add_space(12.0);

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let incoming: Vec<_> = snap
                .friend_requests
                .iter()
                .filter(|r| r.incoming)
                .collect();
            let outgoing: Vec<_> = snap
                .friend_requests
                .iter()
                .filter(|r| !r.incoming)
                .collect();

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("PEDIDOS RECEBIDOS")
                        .size(11.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                badge(
                    ui,
                    &incoming.len().to_string(),
                    if incoming.is_empty() {
                        TEXT_MUTED
                    } else {
                        STATUS_OK
                    },
                );
            });
            ui.add_space(6.0);

            if incoming.is_empty() {
                inset_box(ui, |ui| {
                    ui.label(
                        RichText::new("Nenhum pedido de amizade recebido no momento.")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                });
            } else {
                for req in incoming {
                    card(ui, |ui| {
                        ui.horizontal(|ui| {
                            draw_avatar(ui, &req.name, 38.0, true, false);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    RichText::new(&req.name)
                                        .size(14.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.label(
                                    RichText::new(&req.tag)
                                        .size(11.5)
                                        .monospace()
                                        .color(TEXT_MUTED),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if danger_button(ui, "Recusar").clicked() {
                                    speake.decline_friend_request(&req.tag);
                                }
                                if emerald_button(ui, "Aceitar").clicked() {
                                    if let Some(fid) = speake.accept_friend_request(&req.tag) {
                                        ui_state.selected_friend_id = Some(fid);
                                        ui_state.show_friend_requests = false;
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            }

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("PEDIDOS ENVIADOS")
                        .size(11.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                badge(
                    ui,
                    &outgoing.len().to_string(),
                    if outgoing.is_empty() {
                        TEXT_MUTED
                    } else {
                        STATUS_WARN
                    },
                );
            });
            ui.add_space(6.0);

            if outgoing.is_empty() {
                inset_box(ui, |ui| {
                    ui.label(
                        RichText::new("Nenhum pedido pendente enviado.")
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                });
            } else {
                for req in outgoing {
                    card(ui, |ui| {
                        ui.horizontal(|ui| {
                            draw_avatar(ui, &req.name, 38.0, false, false);
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&req.name)
                                            .size(14.5)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    badge(ui, "AGUARDANDO", STATUS_WARN);
                                });
                                ui.label(
                                    RichText::new(&req.tag)
                                        .size(11.5)
                                        .monospace()
                                        .color(TEXT_MUTED),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if subtle_button(ui, "Cancelar").clicked() {
                                    speake.decline_friend_request(&req.tag);
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            }
        });
}

// ============================================================================
// Central View 1: Friend Chat & Active Cloud Voice Call Stage
// ============================================================================

fn render_friend_chat_view(
    ui: &mut Ui,
    speake: &SpeakeService,
    snap: &SpeakeSnapshot,
    ui_state: &mut SpeakeUiState,
) {
    let selected_friend = ui_state
        .selected_friend_id
        .as_deref()
        .and_then(|id| snap.friends.iter().find(|f| f.id == id));

    let Some(friend) = selected_friend else {
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            card(ui, |ui| {
                ui.set_max_width(540.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Speake — Chat & Voz 100% Online")
                            .size(21.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Converse e fale com seus amigos em tempo real — sem abrir porta, sem IP público e sem P2P, usando Supabase + Relay WebRTC TURN com supressão de ruído DSP.",
                        )
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                    );
                    ui.add_space(14.0);
                    inset_box(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Sua Tag Speake:").size(12.0).color(TEXT_MUTED));
                            ui.label(
                                RichText::new(&snap.user_tag)
                                    .size(13.5)
                                    .strong()
                                    .monospace()
                                    .color(STATUS_OK),
                            );
                            if snap.supabase_connected {
                                badge(ui, "NUVEM ONLINE", STATUS_OK);
                            } else {
                                badge(ui, "CONECTANDO...", STATUS_WARN);
                            }
                        });
                    });
                    if let Some(ref err) = snap.supabase_error {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(11.0).color(STATUS_DANGER));
                    }
                    ui.add_space(16.0);
                    if primary_button(ui, "+ Adicionar Amigo").clicked() {
                        ui_state.add_friend_name.clear();
                        ui_state.add_friend_tag.clear();
                        ui_state.add_friend_error = None;
                        ui_state.show_add_friend_modal = true;
                    }
                    ui.add_space(8.0);
                });
            });
        });
        return;
    };

    // Friend Top Header
    card(ui, |ui| {
        ui.horizontal(|ui| {
            draw_avatar(ui, &friend.name, 38.0, friend.online, false);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&friend.name)
                            .size(16.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    if friend.online {
                        badge(ui, "ONLINE", STATUS_OK);
                    } else {
                        badge(ui, "OFFLINE", TEXT_MUTED);
                    }
                });
                ui.label(
                    RichText::new(&friend.tag)
                        .size(11.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if subtle_button(ui, "Config. de Voz").clicked() {
                    ui_state.show_voice_settings = true;
                }
                let in_any_call = !matches!(&snap.call_state, CallState::Idle);
                if matches!(
                    &snap.call_state,
                    CallState::Active { .. } | CallState::OutgoingRing { .. }
                ) {
                    if danger_button(ui, "Encerrar Voz").clicked() {
                        speake.hangup_call();
                    }
                } else if !in_any_call && emerald_button(ui, "Ligar (Voz)").clicked() {
                    speake.start_call(&friend.id);
                }
            });
        });
    });

    ui.add_space(10.0);

    // Active / Outgoing Call Stage Card
    let show_stage = match &snap.call_state {
        CallState::OutgoingRing { friend_id, .. } | CallState::Active { friend_id, .. } => {
            Some(friend_id.clone())
        }
        _ => None,
    };
    if let Some(call_fid) = show_stage {
        let peer_obj = snap.friends.iter().find(|f| f.id == call_fid).unwrap_or(friend);
        render_active_call_stage(ui, speake, snap, peer_obj);
        ui.add_space(10.0);
    }

    // Chat Messages Area
    let input_reserve = 72.0;
    let chat_h = (ui.available_height() - input_reserve).max(32.0);
    egui::Frame::none()
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(14.0, 12.0))
        .show(ui, |ui| {
            ui.set_min_height(chat_h);
            ScrollArea::vertical()
                .id_salt(("speake_chat_scroll", &friend.id))
                .max_height((chat_h - 16.0).max(16.0))
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if friend.messages.is_empty() {
                        ui.add_space(28.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!("Inicie uma conversa com {} ou clique em Ligar (Voz).", friend.name))
                                    .size(12.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                    } else {
                        for msg in &friend.messages {
                            render_chat_bubble(ui, msg);
                            ui.add_space(8.0);
                        }
                    }
                });
        });

    ui.add_space(10.0);

    // Chat Input Bar
    ui.horizontal(|ui| {
        let send_w = 88.0;
        let box_w = (ui.available_width() - send_w - 8.0).max(160.0);
        let resp = ui.add_sized(
            Vec2::new(box_w, 34.0),
            egui::TextEdit::singleline(&mut ui_state.chat_draft)
                .hint_text(format!("Enviar mensagem para {}...", friend.name))
                .margin(Margin::symmetric(10.0, 8.0)),
        );
        let enter_send = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let click_send = ui
            .add_sized(
                Vec2::new(send_w, 34.0),
                egui::Button::new(
                    RichText::new("Enviar")
                        .strong()
                        .size(12.5)
                        .color(Color32::WHITE),
                )
                .fill(ACCENT_PRIMARY)
                .rounding(Rounding::same(8.0)),
            )
            .clicked();

        if (enter_send || click_send) && !ui_state.chat_draft.trim().is_empty() {
            let text = ui_state.chat_draft.clone();
            ui_state.chat_draft.clear();
            speake.send_chat(&friend.id, &text);
            resp.request_focus();
        }
    });
}

fn render_active_call_stage(
    ui: &mut Ui,
    speake: &SpeakeService,
    snap: &SpeakeSnapshot,
    peer: &SpeakeFriend,
) {
    card_accent(ui, STATUS_OK, |ui| {
        // Row 1: Top status bar
        ui.horizontal(|ui| {
            match &snap.call_state {
                CallState::OutgoingRing { .. } => {
                    badge(ui, "CHAMANDO...", STATUS_WARN);
                }
                CallState::Active { started_at, .. } => {
                    let secs = started_at.elapsed().as_secs();
                    badge(
                        ui,
                        &format!("EM CHAMADA  {:02}:{:02}", secs / 60, secs % 60),
                        STATUS_OK,
                    );
                }
                _ => {}
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let perm_txt = if snap.turn_perm_confirmed {
                    "TURN OK"
                } else {
                    "Sync TURN..."
                };
                let ping_txt = snap
                    .turn_latency_ms
                    .map(|ms| format!(" · {ms} ms"))
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format!(
                        "{} · {} kHz · ↑{} ↓{}{}",
                        perm_txt,
                        snap.voice_cfg.quality.sample_rate() / 1000,
                        snap.packets_sent,
                        snap.packets_recv,
                        ping_txt
                    ))
                    .size(11.0)
                    .monospace()
                    .color(if snap.turn_perm_confirmed {
                        STATUS_OK
                    } else {
                        STATUS_WARN
                    }),
                );
            });
        });

        ui.add_space(10.0);

        // Row 2: Centered Dual-Avatar Stage (both avatars always visible)
        let is_ringing = matches!(snap.call_state, CallState::OutgoingRing { .. });
        ui.columns(2, |cols| {
            cols[0].vertical_centered(|ui| {
                draw_avatar(
                    ui,
                    &snap.display_name,
                    56.0,
                    true,
                    snap.local_speaking && !snap.voice_cfg.muted,
                );
                ui.add_space(5.0);
                ui.label(
                    RichText::new(&snap.display_name)
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                let (local_status, local_col) = if snap.voice_cfg.muted {
                    ("Mutado", STATUS_DANGER)
                } else if snap.voice_cfg.deafened {
                    ("Surdo", STATUS_WARN)
                } else if snap.local_speaking {
                    ("Falando", STATUS_OK)
                } else {
                    ("Você", TEXT_MUTED)
                };
                ui.label(RichText::new(local_status).size(10.5).color(local_col));
            });

            cols[1].vertical_centered(|ui| {
                draw_avatar(ui, &peer.name, 56.0, peer.online, snap.remote_speaking);
                ui.add_space(5.0);
                ui.label(
                    RichText::new(&peer.name)
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                let (peer_status, peer_col) = if is_ringing {
                    ("Chamando...", STATUS_WARN)
                } else if snap.remote_speaking {
                    ("Falando...", STATUS_OK)
                } else if peer.online {
                    ("Conectado", TEXT_MUTED)
                } else {
                    ("Reconectando...", STATUS_WARN)
                };
                ui.label(RichText::new(peer_status).size(10.5).color(peer_col));
            });
        });

        ui.add_space(10.0);

        // Row 3: Per-Friend Volume & Quick Call Controls (separated to avoid horizontal clipping)
        ui.horizontal(|ui| {
            let mut fvol = peer.volume_pct;
            ui.label(
                RichText::new(format!("Volume de {}:", peer.name))
                    .size(11.5)
                    .color(TEXT_SECONDARY),
            );
            ui.spacing_mut().slider_width = 140.0;
            if ui
                .add(
                    egui::Slider::new(&mut fvol, 0.0..=200.0)
                        .suffix("%")
                        .fixed_decimals(0),
                )
                .changed()
            {
                speake.set_friend_volume(&peer.id, fvol);
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let mute_lbl = if snap.voice_cfg.muted {
                "Mutado"
            } else {
                "Mutar"
            };
            if dock_toggle_btn(ui, mute_lbl, snap.voice_cfg.muted, STATUS_DANGER).clicked() {
                speake.update_voice_cfg(|c| c.muted = !c.muted);
            }
            let deaf_lbl = if snap.voice_cfg.deafened {
                "Surdo"
            } else {
                "Ensurdecer"
            };
            if dock_toggle_btn(ui, deaf_lbl, snap.voice_cfg.deafened, STATUS_WARN).clicked() {
                speake.update_voice_cfg(|c| c.deafened = !c.deafened);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_button(ui, "Desligar").clicked() {
                    speake.hangup_call();
                }
            });
        });

        let missing_peer_relay = matches!(
            &snap.call_state,
            CallState::Active { peer_relay_addr, .. } if peer_relay_addr.is_empty()
        );
        if !snap.turn_ready {
            ui.add_space(6.0);
            ui.label(
                RichText::new("Aviso: configure o servidor WebRTC TURN em Config. de Voz para transmitir áudio na nuvem.")
                    .size(11.0)
                    .color(STATUS_WARN),
            );
        } else if missing_peer_relay {
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("Aguardando relay TURN de {}...", peer.name))
                    .size(11.0)
                    .color(STATUS_WARN),
            );
        }
    });
}

fn render_chat_bubble(ui: &mut Ui, msg: &gg_opt_win32::speake::ChatMessage) {
    let max_w = (ui.available_width() * 0.72).max(200.0);
    if msg.outgoing {
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(
                    ACCENT_PRIMARY.r(),
                    ACCENT_PRIMARY.g(),
                    ACCENT_PRIMARY.b(),
                    34,
                ))
                .stroke(Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(
                        ACCENT_PRIMARY.r(),
                        ACCENT_PRIMARY.g(),
                        ACCENT_PRIMARY.b(),
                        85,
                    ),
                ))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(12.0, 8.0))
                .show(ui, |ui| {
                    ui.set_max_width(max_w);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&msg.text).size(13.0).color(TEXT_PRIMARY));
                        let tick = if msg.delivered { "✓" } else { "·" };
                        ui.label(
                            RichText::new(format!("{} {tick}", msg.timestamp))
                                .size(10.0)
                                .color(TEXT_MUTED),
                        );
                    });
                });
        });
    } else {
        ui.with_layout(Layout::left_to_right(Align::TOP), |ui| {
            egui::Frame::none()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(12.0, 8.0))
                .show(ui, |ui| {
                    ui.set_max_width(max_w);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&msg.sender)
                                    .size(11.0)
                                    .strong()
                                    .color(STATUS_OK),
                            );
                            ui.label(
                                RichText::new(&msg.timestamp)
                                    .size(10.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                        ui.label(RichText::new(&msg.text).size(13.0).color(TEXT_PRIMARY));
                    });
                });
        });
    }
}

// ============================================================================
// Central View 2: Full Voice Studio & 100% Online Cloud Config
// ============================================================================

fn render_voice_studio(
    ctx: &egui::Context,
    ui: &mut Ui,
    speake: &SpeakeService,
    snap: &SpeakeSnapshot,
    ui_state: &mut SpeakeUiState,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Configurações de Voz & Nuvem")
                    .size(20.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new("Estúdio de voz com supressão adaptativa + Conexão 100% Online (Supabase + WebRTC TURN).")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, "Voltar ao Chat").clicked() {
                ui_state.show_voice_settings = false;
            }
            if subtle_button(ui, "Atualizar Dispositivos").clicked() {
                speake.refresh_devices();
            }
        });
    });

    ui.add_space(12.0);
    let mut cfg = snap.voice_cfg.clone();
    let mut changed = false;

    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // Card 1: Audio Devices & Volumes
        card(ui, |ui| {
            ui.label(
                RichText::new("Dispositivos de Áudio & Volumes")
                    .size(14.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                cols[0].label(RichText::new("Microfone (Entrada)").size(11.5).color(TEXT_MUTED));
                let cur_in = cfg
                    .input_device_id
                    .and_then(|id| snap.input_devices.iter().find(|d| d.id == id))
                    .map(|d| d.name.as_str())
                    .unwrap_or("Padrão do Windows (Mapper)");
                egui::ComboBox::from_id_salt("speake_in_dev")
                    .selected_text(cur_in)
                    .width(cols[0].available_width() - 8.0)
                    .show_ui(&mut cols[0], |ui| {
                        if ui
                            .selectable_value(&mut cfg.input_device_id, None, "Padrão do Windows (Mapper)")
                            .changed()
                        {
                            changed = true;
                        }
                        for dev in &snap.input_devices {
                            if ui
                                .selectable_value(&mut cfg.input_device_id, Some(dev.id), &dev.name)
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });

                cols[0].add_space(8.0);
                cols[0].label(RichText::new("Ganho de Entrada").size(11.5).color(TEXT_MUTED));
                if cols[0]
                    .add(
                        egui::Slider::new(&mut cfg.input_gain_pct, 0.0..=200.0)
                            .suffix("%")
                            .fixed_decimals(0),
                    )
                    .changed()
                {
                    changed = true;
                }

                cols[1].label(RichText::new("Fone / Caixa (Saída)").size(11.5).color(TEXT_MUTED));
                let cur_out = cfg
                    .output_device_id
                    .and_then(|id| snap.output_devices.iter().find(|d| d.id == id))
                    .map(|d| d.name.as_str())
                    .unwrap_or("Padrão do Windows (Mapper)");
                egui::ComboBox::from_id_salt("speake_out_dev")
                    .selected_text(cur_out)
                    .width(cols[1].available_width() - 8.0)
                    .show_ui(&mut cols[1], |ui| {
                        if ui
                            .selectable_value(&mut cfg.output_device_id, None, "Padrão do Windows (Mapper)")
                            .changed()
                        {
                            changed = true;
                        }
                        for dev in &snap.output_devices {
                            if ui
                                .selectable_value(&mut cfg.output_device_id, Some(dev.id), &dev.name)
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });

                cols[1].add_space(8.0);
                cols[1].label(RichText::new("Volume de Saída").size(11.5).color(TEXT_MUTED));
                if cols[1]
                    .add(
                        egui::Slider::new(&mut cfg.output_volume_pct, 0.0..=200.0)
                            .suffix("%")
                            .fixed_decimals(0),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
        });

        ui.add_space(10.0);

        // Card 2: Mic Loopback Test, Live VU Meter & VAD/PTT
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Teste de Microfone & Modo de Entrada")
                            .size(14.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("Ouça como sua voz sai após a supressão de ruído e ajuste o gate em tempo real.")
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if snap.mic_test_active {
                        if danger_button(ui, "Parar Teste (Loopback)").clicked() {
                            speake.toggle_mic_test();
                        }
                    } else if emerald_button(ui, "Testar Microfone").clicked() {
                        speake.toggle_mic_test();
                    }
                });
            });

            ui.add_space(10.0);
            draw_live_vu_meter(ui, snap.local_mic_db, snap.noise_floor_db, cfg.vad_threshold_db, snap.gate_open);
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("Modo de Entrada:").size(12.0).color(TEXT_SECONDARY));
                if segmented_bar(
                    ui,
                    &mut cfg.input_mode,
                    &[
                        (VoiceInputMode::VoiceActivity, "Atividade de Voz (VAD)"),
                        (VoiceInputMode::PushToTalk, "Push-to-Talk (PTT)"),
                    ],
                ) {
                    changed = true;
                }
            });

            ui.add_space(8.0);
            match cfg.input_mode {
                VoiceInputMode::VoiceActivity => {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Sensibilidade do Noise Gate:")
                                .size(12.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::Slider::new(&mut cfg.vad_threshold_db, -60.0..=-10.0)
                                    .suffix(" dB")
                                    .fixed_decimals(0),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    });
                }
                VoiceInputMode::PushToTalk => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Atalho PTT:").size(12.0).color(TEXT_SECONDARY));
                        egui::ComboBox::from_id_salt("speake_ptt_key")
                            .selected_text(cfg.ptt_key.label())
                            .show_ui(ui, |ui| {
                                for k in PttKey::all() {
                                    if ui.selectable_value(&mut cfg.ptt_key, *k, k.label()).changed() {
                                        changed = true;
                                    }
                                }
                            });
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Atraso ao Soltar:")
                                .size(12.0)
                                .color(TEXT_SECONDARY),
                        );
                        let mut rel = cfg.ptt_release_delay_ms as f32;
                        if ui
                            .add(egui::Slider::new(&mut rel, 0.0..=500.0).suffix(" ms").fixed_decimals(0))
                            .changed()
                        {
                            cfg.ptt_release_delay_ms = rel as u32;
                            changed = true;
                        }
                    });
                }
            }
        });

        ui.add_space(10.0);

        // Card 3: Voice DSP Studio
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Processamento de Voz (DSP em Tempo Real)")
                        .size(14.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Piso de ruído: {:.0} dB", snap.noise_floor_db))
                            .size(11.0)
                            .monospace()
                            .color(STATUS_OK),
                    );
                });
            });
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("Supressão de Ruído:").size(12.0).color(TEXT_SECONDARY));
                let opts: Vec<(NoiseSuppressionLevel, &str)> = NoiseSuppressionLevel::all()
                    .iter()
                    .map(|l| (*l, l.label()))
                    .collect();
                if segmented_bar(ui, &mut cfg.noise_suppression, &opts) {
                    changed = true;
                }
            });

            ui.add_space(10.0);
            if dsp_toggle_row(
                ui,
                "Filtro Passa-Altas (De-Rumble 100 Hz)",
                "Remove vibração de mesa, vento de ventilador e graves indesejados antes da transmissão.",
                &mut cfg.high_pass_filter,
            ) {
                changed = true;
            }
            if dsp_toggle_row(
                ui,
                "Cancelamento de Eco (AEC)",
                "Atenua automaticamente seu microfone quando seu amigo fala alto para evitar retorno.",
                &mut cfg.echo_cancellation,
            ) {
                changed = true;
            }
            if dsp_toggle_row(
                ui,
                "Controle Automático de Ganho (AGC)",
                "Mantém o volume da sua voz uniforme mesmo quando você se aproxima ou afasta do mic.",
                &mut cfg.auto_gain_control,
            ) {
                changed = true;
            }
            if dsp_toggle_row(
                ui,
                "Compressor & Limiter Anti-Estouro",
                "Suaviza picos acima de -3 dBFS para nunca clipar quando você gritar na partida.",
                &mut cfg.compressor_limiter,
            ) {
                changed = true;
            }
        });

        ui.add_space(10.0);

        // Card 4: Conexão 100% Online (Supabase + WebRTC TURN) & Audio Quality
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Conexão 100% Online (Supabase + WebRTC TURN)")
                        .size(14.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if snap.turn_ready {
                        let turn_lbl = snap
                            .turn_latency_ms
                            .map(|m| format!("TURN ATIVO · {m} ms"))
                            .unwrap_or_else(|| "TURN RELAY ATIVO".into());
                        badge(ui, &turn_lbl, STATUS_OK);
                    } else {
                        badge(ui, "AGUARDANDO TURN", STATUS_WARN);
                    }
                    if snap.supabase_connected {
                        let ping = snap
                            .supabase_latency_ms
                            .map(|m| format!("SUPABASE · {m} ms"))
                            .unwrap_or_else(|| "SUPABASE CONECTADO".into());
                        badge(ui, &ping, STATUS_OK);
                    } else {
                        badge(ui, "SUPABASE OFF", TEXT_MUTED);
                    }
                });
            });

            if let Some(ref err) = snap.supabase_error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(11.0).color(STATUS_DANGER));
            }

            ui.add_space(8.0);
            ui.columns(2, |cols| {
                cols[0].label(RichText::new("Supabase Project URL").size(11.5).color(TEXT_SECONDARY));
                cols[0].add_sized(
                    Vec2::new(cols[0].available_width() - 8.0, 28.0),
                    egui::TextEdit::singleline(&mut ui_state.cloud_draft.supabase_url)
                        .hint_text("https://seuprojeto.supabase.co"),
                );

                cols[1].label(RichText::new("Supabase Anon Key").size(11.5).color(TEXT_SECONDARY));
                cols[1].add_sized(
                    Vec2::new(cols[1].available_width() - 8.0, 28.0),
                    egui::TextEdit::singleline(&mut ui_state.cloud_draft.supabase_anon_key)
                        .password(true)
                        .hint_text("eyJhbGciOi..."),
                );
            });

            ui.add_space(8.0);
            ui.columns(2, |cols| {
                cols[0].label(
                    RichText::new("Cloudflare TURN Key ID (São Paulo)")
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );
                cols[0].add_sized(
                    Vec2::new(cols[0].available_width() - 8.0, 28.0),
                    egui::TextEdit::singleline(&mut ui_state.cloud_draft.cf_turn_key_id)
                        .hint_text("cf_turn_key_id (opcional se usar TURN manual)"),
                );

                cols[1].label(
                    RichText::new("Cloudflare API Token")
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );
                cols[1].add_sized(
                    Vec2::new(cols[1].available_width() - 8.0, 28.0),
                    egui::TextEdit::singleline(&mut ui_state.cloud_draft.cf_turn_api_token)
                        .password(true)
                        .hint_text("api_token_cloudflare"),
                );
            });

            ui.add_space(8.0);
            ui.columns(3, |cols| {
                cols[0].label(RichText::new("TURN Server (host:porta)").size(11.5).color(TEXT_SECONDARY));
                cols[0].add_sized(
                    Vec2::new(cols[0].available_width() - 8.0, 28.0),
                    egui::TextEdit::singleline(&mut ui_state.cloud_draft.turn_server)
                        .hint_text("turn.cloudflare.com:3478"),
                );

                cols[1].label(RichText::new("TURN Username").size(11.5).color(TEXT_SECONDARY));
                cols[1].add_sized(
                    Vec2::new(cols[1].available_width() - 8.0, 28.0),
                    egui::TextEdit::singleline(&mut ui_state.cloud_draft.turn_username)
                        .hint_text("usuario_turn"),
                );

                cols[2].label(RichText::new("TURN Credential").size(11.5).color(TEXT_SECONDARY));
                cols[2].add_sized(
                    Vec2::new(cols[2].available_width() - 8.0, 28.0),
                    egui::TextEdit::singleline(&mut ui_state.cloud_draft.turn_credential)
                        .password(true)
                        .hint_text("senha_turn"),
                );
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Salvar & Conectar").clicked() {
                    speake.update_cloud_cfg(ui_state.cloud_draft.clone());
                }
                let sql_copied = ui_state
                    .sql_copied_until
                    .map(|t| t > Instant::now())
                    .unwrap_or(false);
                let sql_lbl = if sql_copied {
                    "SQL Copiado!"
                } else {
                    "Copiar SQL do Supabase"
                };
                if subtle_button(ui, sql_lbl).clicked() {
                    ctx.copy_text(SUPABASE_SCHEMA_SQL.to_string());
                    ui_state.sql_copied_until = Some(Instant::now() + Duration::from_secs(2));
                }
                ui.label(
                    RichText::new(&snap.turn_status)
                        .size(11.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Taxa de Amostragem:").size(12.0).color(TEXT_SECONDARY));
                let q_opts: Vec<(VoiceQuality, &str)> =
                    VoiceQuality::all().iter().map(|q| (*q, q.label())).collect();
                if segmented_bar(ui, &mut cfg.quality, &q_opts) {
                    changed = true;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Buffer de Jitter:").size(12.0).color(TEXT_SECONDARY));
                let mut jb = cfg.jitter_buffer_ms as f32;
                if ui
                    .add(egui::Slider::new(&mut jb, 20.0..=120.0).suffix(" ms").fixed_decimals(0))
                    .changed()
                {
                    cfg.jitter_buffer_ms = jb as u32;
                    changed = true;
                }
                ui.add_space(16.0);
                ui.label(RichText::new("Sons de Chamada").size(12.0).color(TEXT_SECONDARY));
                if pill_toggle(ui, &mut cfg.call_sounds).changed() {
                    changed = true;
                }
            });
        });
    });

    if changed {
        speake.update_voice_cfg(|c| *c = cfg);
    }
}

fn draw_live_vu_meter(
    ui: &mut Ui,
    mic_db: f32,
    noise_floor_db: f32,
    gate_db: f32,
    gate_open: bool,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Nível do Microfone").size(11.5).color(TEXT_SECONDARY));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            badge(
                ui,
                if gate_open { "GATE ABERTO" } else { "SILÊNCIO" },
                if gate_open { STATUS_OK } else { TEXT_MUTED },
            );
            ui.label(
                RichText::new(format!("{mic_db:.0} dB"))
                    .size(11.0)
                    .monospace()
                    .color(TEXT_MUTED),
            );
        });
    });
    ui.add_space(4.0);

    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter_at(rect);
        p.rect(
            rect,
            Rounding::same(5.0),
            BG_INSET,
            Stroke::new(1.0_f32, BORDER_HAIRLINE),
        );

        let level_norm = ((mic_db + 60.0) / 60.0).clamp(0.0, 1.0);
        if level_norm > 0.01 {
            let fill_rect = Rect::from_min_size(
                rect.min + Vec2::splat(2.0),
                Vec2::new(((rect.width() - 4.0) * level_norm).max(2.0), rect.height() - 4.0),
            );
            let bar_col = if mic_db > -6.0 {
                STATUS_DANGER
            } else if mic_db > -18.0 {
                STATUS_WARN
            } else {
                STATUS_OK
            };
            p.rect_filled(fill_rect, Rounding::same(3.5), bar_col);
        }

        let nf_x = rect.left() + 2.0 + ((noise_floor_db + 60.0) / 60.0).clamp(0.0, 1.0) * (rect.width() - 4.0);
        p.line_segment(
            [Pos2::new(nf_x, rect.top() + 3.0), Pos2::new(nf_x, rect.bottom() - 3.0)],
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(174, 181, 194, 150)),
        );

        let gate_x = rect.left() + 2.0 + ((gate_db + 60.0) / 60.0).clamp(0.0, 1.0) * (rect.width() - 4.0);
        p.line_segment(
            [Pos2::new(gate_x, rect.top()), Pos2::new(gate_x, rect.bottom())],
            Stroke::new(2.5_f32, Color32::WHITE),
        );
    }
}

fn dsp_toggle_row(ui: &mut Ui, title: &str, desc: &str, on: &mut bool) -> bool {
    let mut changed = false;
    egui::Frame::none()
        .fill(BG_SURFACE_ALT)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(12.0, 8.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(title).size(12.5).strong().color(TEXT_PRIMARY));
                    ui.label(RichText::new(desc).size(11.0).color(TEXT_MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pill_toggle(ui, on).changed() {
                        changed = true;
                    }
                });
            });
        });
    ui.add_space(6.0);
    changed
}

// ============================================================================
// Add Friend Modal (100% Online Tag Input)
// ============================================================================

fn render_add_friend_modal(
    ctx: &egui::Context,
    speake: &SpeakeService,
    ui_state: &mut SpeakeUiState,
) {
    modal_scrim(ctx);
    egui::Area::new(egui::Id::new("speake_add_friend_modal"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::same(18.0))
                .show(ui, |ui| {
                    ui.set_width(390.0);
                    ui.label(
                        RichText::new("Enviar Pedido de Amizade")
                            .size(16.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("Envie um pedido pela Tag Speake. Ele só vira seu amigo após aceitar na aba Pedidos de Amizade.")
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(12.0);

                    ui.label(
                        RichText::new("Tag do Amigo")
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_sized(
                        Vec2::new(ui.available_width(), 30.0),
                        egui::TextEdit::singleline(&mut ui_state.add_friend_tag)
                            .hint_text("Ex: Gabriel#7392"),
                    );
                    ui.add_space(8.0);

                    ui.label(
                        RichText::new("Apelido (opcional)")
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_sized(
                        Vec2::new(ui.available_width(), 30.0),
                        egui::TextEdit::singleline(&mut ui_state.add_friend_name)
                            .hint_text("Ex: Gabriel"),
                    );

                    if let Some(ref err) = ui_state.add_friend_error {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(11.5).color(STATUS_DANGER));
                    }

                    ui.add_space(14.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_button(ui, "Enviar Pedido").clicked() {
                            match speake.add_friend(&ui_state.add_friend_name, &ui_state.add_friend_tag) {
                                Ok(res) => {
                                    if res.starts_with("req:") {
                                        ui_state.show_friend_requests = true;
                                        ui_state.show_voice_settings = false;
                                    } else {
                                        ui_state.selected_friend_id = Some(res);
                                        ui_state.show_voice_settings = false;
                                        ui_state.show_friend_requests = false;
                                    }
                                    ui_state.show_add_friend_modal = false;
                                    ui_state.add_friend_error = None;
                                }
                                Err(e) => {
                                    ui_state.add_friend_error = Some(e);
                                }
                            }
                        }
                        if subtle_button(ui, "Cancelar").clicked() {
                            ui_state.show_add_friend_modal = false;
                        }
                    });
                });
        });
}

// ============================================================================
// Small Shared UI Helpers
// ============================================================================

fn draw_avatar(ui: &mut Ui, name: &str, size: f32, online: bool, speaking_ring: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let center = rect.center();
    let r = size * 0.5;
    if speaking_ring {
        p.circle_stroke(center, r + 2.0, Stroke::new(2.2_f32, STATUS_OK));
    }
    let fill = Color32::from_rgba_unmultiplied(
        ACCENT_PRIMARY.r(),
        ACCENT_PRIMARY.g(),
        ACCENT_PRIMARY.b(),
        42,
    );
    let border = if speaking_ring { STATUS_OK } else { BORDER_STRONG };
    p.circle(center, r - 1.0, fill, Stroke::new(1.0_f32, border));

    let initial = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string());
    p.text(
        center,
        Align2::CENTER_CENTER,
        initial,
        FontId::proportional(size * 0.44),
        TEXT_PRIMARY,
    );

    let dot_pos = Pos2::new(rect.right() - r * 0.25, rect.bottom() - r * 0.25);
    p.circle(
        dot_pos,
        (size * 0.14).clamp(3.5, 6.0),
        if online { STATUS_OK } else { TEXT_MUTED },
        Stroke::new(1.5_f32, BG_SIDEBAR),
    );
}

fn emerald_button(ui: &mut Ui, label: &str) -> egui::Response {
    let fill = Color32::from_rgba_unmultiplied(STATUS_OK.r(), STATUS_OK.g(), STATUS_OK.b(), 36);
    let stroke = Color32::from_rgba_unmultiplied(STATUS_OK.r(), STATUS_OK.g(), STATUS_OK.b(), 140);
    ui.add(
        egui::Button::new(RichText::new(label).strong().size(12.0).color(STATUS_OK))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .rounding(Rounding::same(7.0)),
    )
}

fn dock_toggle_btn(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> egui::Response {
    let fill = if active {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36)
    } else {
        BG_SURFACE
    };
    let stroke = if active { accent } else { BORDER_HAIRLINE };
    let txt_col = if active { accent } else { TEXT_SECONDARY };
    ui.add(
        egui::Button::new(RichText::new(label).size(10.5).strong().color(txt_col))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .rounding(Rounding::same(6.0)),
    )
}

fn dock_toggle_btn_full(
    ui: &mut Ui,
    label: &str,
    active: bool,
    accent: Color32,
) -> egui::Response {
    let fill = if active {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36)
    } else {
        BG_INSET
    };
    let stroke = if active { accent } else { BORDER_HAIRLINE };
    let txt_col = if active { accent } else { TEXT_SECONDARY };
    ui.add_sized(
        Vec2::new(ui.available_width(), 24.0),
        egui::Button::new(RichText::new(label).size(10.5).strong().color(txt_col))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .rounding(Rounding::same(6.0)),
    )
}
