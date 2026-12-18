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
    CallState, NoiseSuppressionLevel, PttKey, SpeakeFriend, SpeakeService, SpeakeSnapshot,
    VoiceInputMode, VoiceQuality,
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct SpeakeUiState {
    pub selected_friend_id: Option<String>,
    pub show_voice_settings: bool,
    pub show_add_friend_modal: bool,
    pub add_friend_name: String,
    pub add_friend_addr: String,
    pub add_friend_error: Option<String>,
    pub chat_draft: String,
    pub display_name_draft: String,
    pub display_name_initialized: bool,
    pub server_addr_draft: String,
    pub server_addr_initialized: bool,
    pub copied_feedback_until: Option<Instant>,
    pub copied_label: &'static str,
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
    if !ui_state.server_addr_initialized {
        ui_state.server_addr_draft = snap.server_addr.clone();
        ui_state.server_addr_initialized = true;
    }

    // Auto-select incoming caller or first friend if selection became invalid
    if let Some(ref sel) = ui_state.selected_friend_id {
        if !snap.friends.iter().any(|f| &f.id == sel) {
            ui_state.selected_friend_id = snap.friends.first().map(|f| f.id.clone());
        }
    } else if !snap.friends.is_empty() {
        ui_state.selected_friend_id = snap.friends.first().map(|f| f.id.clone());
    }

    if let Some(ref sel_id) = ui_state.selected_friend_id {
        if snap
            .friends
            .iter()
            .any(|f| &f.id == sel_id && f.unread > 0)
        {
            speake.mark_read(sel_id);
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
            // Top Incoming Call Banner (visible across both Chat and Voice Studio)
            if let CallState::IncomingRing {
                friend_id,
                friend_name,
                addr,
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
                                RichText::new(format!("Chamada P2P direta · {addr}"))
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
                                speake.accept_call();
                            }
                        });
                    });
                });
                ui.add_space(12.0);
            }

            if ui_state.show_voice_settings {
                render_voice_studio(ui, speake, &snap, ui_state);
            } else {
                render_friend_chat_view(ui, speake, &snap, ui_state);
            }
        });

    if ui_state.show_add_friend_modal {
        render_add_friend_modal(ctx, speake, ui_state);
    }
}

// ============================================================================
// Left Sidebar (Identity, Friends List & Bottom Voice Control Dock)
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
            // 1. User Identity & Shareable P2P Address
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
                            34.0,
                            true,
                            snap.local_speaking && !snap.voice_cfg.muted,
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let te = egui::TextEdit::singleline(&mut ui_state.display_name_draft)
                                .desired_width(174.0)
                                .font(FontId::proportional(13.5))
                                .text_color(TEXT_PRIMARY)
                                .frame(false);
                            let resp = ui.add(te);
                            if (resp.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)))
                                && ui_state.display_name_draft.trim() != snap.display_name
                            {
                                speake.set_display_name(&ui_state.display_name_draft);
                            }
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&snap.user_tag)
                                        .size(11.0)
                                        .strong()
                                        .color(ACCENT_PRIMARY),
                                );
                                let (nat_lbl, nat_col) = if in_call {
                                    ("EM CALL", STATUS_OK)
                                } else if snap.server_online {
                                    ("RELAY OK", ACCENT_PRIMARY)
                                } else if snap.public_address.is_some() {
                                    ("STUN OK", STATUS_OK)
                                } else {
                                    ("LAN", TEXT_MUTED)
                                };
                                badge(ui, nat_lbl, nat_col);
                            });
                        });
                    });

                    ui.add_space(8.0);
                    inset_box(ui, |ui| {
                        let shown_addr = snap
                            .public_address
                            .as_deref()
                            .unwrap_or(&snap.local_address);
                        ui.label(
                            RichText::new(shown_addr)
                                .size(10.5)
                                .monospace()
                                .color(TEXT_SECONDARY),
                        );
                        ui.add_space(4.0);
                        let copied_active = ui_state
                            .copied_feedback_until
                            .map(|t| t > Instant::now())
                            .unwrap_or(false);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let tag_lbl = if copied_active && ui_state.copied_label == "tag" {
                                "Tag Copiada!"
                            } else {
                                "Copiar Tag"
                            };
                            if dock_toggle_btn(
                                ui,
                                tag_lbl,
                                copied_active && ui_state.copied_label == "tag",
                                STATUS_OK,
                            )
                            .clicked()
                            {
                                ctx.copy_text(snap.user_tag.clone());
                                ui_state.copied_label = "tag";
                                ui_state.copied_feedback_until =
                                    Some(Instant::now() + Duration::from_secs(2));
                            }

                            let inv_lbl = if copied_active && ui_state.copied_label == "invite" {
                                "Convite Copiado!"
                            } else {
                                "Copiar Convite P2P"
                            };
                            if dock_toggle_btn(
                                ui,
                                inv_lbl,
                                copied_active && ui_state.copied_label == "invite",
                                ACCENT_PRIMARY,
                            )
                            .clicked()
                            {
                                ctx.copy_text(snap.invite_code.clone());
                                ui_state.copied_label = "invite";
                                ui_state.copied_feedback_until =
                                    Some(Instant::now() + Duration::from_secs(2));
                            }
                        });
                    });
                });

            ui.add_space(10.0);

            // 2. Add Friend Button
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
                ui_state.add_friend_addr.clear();
                ui_state.add_friend_error = None;
                ui_state.show_add_friend_modal = true;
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
                            RichText::new("Nenhum amigo adicionado.\nClique acima e cole o IP:Porta.")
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
                    } else if matches!(snap.call_state, CallState::Active { .. }) {
                        ("Em Chamada", STATUS_OK)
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
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let mute_lbl = if snap.voice_cfg.muted { "Desmutar" } else { "Mutar" };
                        if dock_toggle_btn(ui, mute_lbl, snap.voice_cfg.muted, STATUS_DANGER).clicked()
                        {
                            speake.update_voice_cfg(|c| c.muted = !c.muted);
                        }
                        let deaf_lbl = if snap.voice_cfg.deafened { "Ouvir" } else { "Surdo" };
                        if dock_toggle_btn(ui, deaf_lbl, snap.voice_cfg.deafened, STATUS_WARN)
                            .clicked()
                        {
                            speake.update_voice_cfg(|c| c.deafened = !c.deafened);
                        }
                        if dock_toggle_btn(
                            ui,
                            "Config. Voz",
                            ui_state.show_voice_settings,
                            ACCENT_PRIMARY,
                        )
                        .clicked()
                        {
                            ui_state.show_voice_settings = !ui_state.show_voice_settings;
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
    let selected =
        !ui_state.show_voice_settings && ui_state.selected_friend_id.as_deref() == Some(&friend.id);
    let in_call_with = matches!(
        &snap.call_state,
        CallState::Active { friend_id, .. } | CallState::OutgoingRing { friend_id }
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

    let resp = egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(8.0, 7.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                draw_avatar(ui, &friend.name, 30.0, friend.online, in_call_with);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new(&friend.name)
                            .size(12.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    let sub = if in_call_with {
                        "Em chamada".to_string()
                    } else if friend.online {
                        let mode = if friend.via_relay { "Relay" } else { "P2P" };
                        if let Some(ms) = friend.ping_ms {
                            format!("{mode} · {ms} ms")
                        } else {
                            format!("{mode} · Online")
                        }
                    } else if let Some(ref tag) = friend.tag {
                        tag.clone()
                    } else {
                        friend.address.clone()
                    };
                    ui.label(
                        RichText::new(sub).size(10.5).color(if in_call_with {
                            STATUS_OK
                        } else if friend.online && friend.via_relay {
                            ACCENT_PRIMARY
                        } else if friend.online {
                            STATUS_OK
                        } else {
                            TEXT_MUTED
                        }),
                    );
                });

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
                            speake.start_call(&friend.id);
                        }
                    }
                });
            });
        })
        .response;

    if resp.interact(Sense::click()).clicked() {
        ui_state.selected_friend_id = Some(friend.id.clone());
        ui_state.show_voice_settings = false;
        speake.mark_read(&friend.id);
    }
}

// ============================================================================
// Central View 1: Friend Chat & Active Voice Call Stage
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
        // Sleek empty-state welcome screen
        ui.vertical_centered(|ui| {
            ui.add_space(56.0);
            card(ui, |ui| {
                ui.set_max_width(520.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Speake — Voz & Chat Direto P2P")
                            .size(21.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Converse por mensagem e voz em baixa latência direto com seus amigos, sem servidor intermediário e com supressão de ruído em tempo real.",
                        )
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                    );
                    ui.add_space(16.0);
                    inset_box(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Seu endereço Speake:")
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                            ui.label(
                                RichText::new(&snap.local_address)
                                    .size(13.0)
                                    .strong()
                                    .monospace()
                                    .color(STATUS_OK),
                            );
                        });
                    });
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "+ Adicionar Amigo").clicked() {
                            ui_state.add_friend_name.clear();
                            ui_state.add_friend_addr.clear();
                            ui_state.add_friend_error = None;
                            ui_state.show_add_friend_modal = true;
                        }
                        if subtle_button(ui, "Configurar Microfone & Supressão").clicked() {
                            ui_state.show_voice_settings = true;
                        }
                    });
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
                        let mode = if friend.via_relay { "Relay" } else { "P2P" };
                        let col = if friend.via_relay {
                            ACCENT_PRIMARY
                        } else {
                            STATUS_OK
                        };
                        let txt = friend
                            .ping_ms
                            .map(|ms| format!("{mode} · {ms} ms"))
                            .unwrap_or_else(|| mode.to_string());
                        badge(ui, &txt, col);
                    } else {
                        badge(ui, "AGUARDANDO CONEXÃO", TEXT_MUTED);
                    }
                });
                let sub_addr = match (&friend.tag, friend.address.is_empty()) {
                    (Some(tag), false) => format!("{tag} · {}", friend.address),
                    (Some(tag), true) => tag.clone(),
                    (None, _) => friend.address.clone(),
                };
                ui.label(
                    RichText::new(sub_addr)
                        .size(11.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if subtle_button(ui, "Config. de Voz").clicked() {
                    ui_state.show_voice_settings = true;
                }
                let active_or_ringing = matches!(
                    &snap.call_state,
                    CallState::Active { .. } | CallState::OutgoingRing { .. }
                );
                if active_or_ringing {
                    if danger_button(ui, "Encerrar Voz").clicked() {
                        speake.hangup_call();
                    }
                } else if emerald_button(ui, "Ligar (Voz)").clicked() {
                    speake.start_call(&friend.id);
                }
            });
        });
    });

    ui.add_space(10.0);

    // Active / Outgoing Call Stage Card
    let show_stage = match &snap.call_state {
        CallState::OutgoingRing { friend_id } | CallState::Active { friend_id, .. } => {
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
    let input_reserve = 56.0;
    let chat_h = (ui.available_height() - input_reserve).max(160.0);
    egui::Frame::none()
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(14.0, 12.0))
        .show(ui, |ui| {
            ui.set_min_height(chat_h);
            ScrollArea::vertical()
                .max_height(chat_h - 16.0)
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
        ui.horizontal(|ui| {
            // Local user speaker card
            ui.vertical_centered(|ui| {
                draw_avatar(
                    ui,
                    &snap.display_name,
                    50.0,
                    true,
                    snap.local_speaking && !snap.voice_cfg.muted,
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(&snap.display_name)
                        .size(12.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(if snap.voice_cfg.muted { "Mutado" } else { "Você" })
                        .size(10.5)
                        .color(if snap.voice_cfg.muted { STATUS_DANGER } else { TEXT_MUTED }),
                );
            });

            ui.add_space(18.0);

            // Call Status, Elapsed Timer & Per-Friend Volume
            ui.vertical(|ui| {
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
                    let ping_txt = peer
                        .ping_ms
                        .map(|m| format!("{m} ms"))
                        .unwrap_or_else(|| "P2P".into());
                    ui.label(
                        RichText::new(format!(
                            "{} ADPCM · {} · Supressão {} · ↑{} ↓{}",
                            snap.voice_cfg.quality.sample_rate() / 1000,
                            ping_txt,
                            snap.voice_cfg.noise_suppression.label(),
                            snap.packets_sent,
                            snap.packets_recv
                        ))
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                });

                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    let mut fvol = peer.volume_pct;
                    ui.label(
                        RichText::new(format!("Volume de {}:", peer.name))
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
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
            });

            ui.add_space(18.0);

            // Remote peer speaker card
            ui.vertical_centered(|ui| {
                draw_avatar(ui, &peer.name, 50.0, peer.online, snap.remote_speaking);
                ui.add_space(4.0);
                ui.label(
                    RichText::new(&peer.name)
                        .size(12.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(if snap.remote_speaking {
                        "Falando..."
                    } else {
                        "Conectado"
                    })
                    .size(10.5)
                    .color(if snap.remote_speaking { STATUS_OK } else { TEXT_MUTED }),
                );
            });
        });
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
// Central View 2: Full Voice Studio Configuration Panel
// ============================================================================

fn render_voice_studio(
    ui: &mut Ui,
    speake: &SpeakeService,
    snap: &SpeakeSnapshot,
    ui_state: &mut SpeakeUiState,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Configurações de Voz & Áudio")
                    .size(20.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new("Estúdio completo com supressão de ruído adaptativa, filtro passa-altas, AGC e teste ao vivo.")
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

        // Card 3: Voice DSP Studio (Noise Suppression, HPF, AEC, AGC, Compressor)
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

        // Card 4: Audio Quality, STUN NAT Discovery & Signaling/Relay Server
        card(ui, |ui| {
            ui.label(
                RichText::new("Qualidade, NAT (STUN) & Servidor Speake")
                    .size(14.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(8.0);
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

            ui.add_space(10.0);
            inset_box(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Descoberta Automática de NAT (STUN RFC 5389)")
                                .size(12.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        let pub_txt = snap
                            .public_address
                            .as_deref()
                            .unwrap_or("IP público ainda não detectado");
                        ui.label(
                            RichText::new(format!("{} · {pub_txt}", snap.stun_status))
                                .size(11.0)
                                .monospace()
                                .color(if snap.public_address.is_some() {
                                    STATUS_OK
                                } else {
                                    TEXT_MUTED
                                }),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if subtle_button(ui, "Testar NAT (STUN)").clicked() {
                            speake.refresh_stun();
                        }
                    });
                });
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Servidor Speake (Sinalização & Relay):")
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                if snap.server_online {
                    let ping = snap
                        .server_ping_ms
                        .map(|m| format!("Conectado · {m} ms"))
                        .unwrap_or_else(|| "Conectado".into());
                    badge(ui, &ping, STATUS_OK);
                } else {
                    badge(ui, "Opcional · Modo P2P Direto", TEXT_MUTED);
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let srv_w = (ui.available_width() - 134.0).max(180.0);
                ui.add_sized(
                    Vec2::new(srv_w, 30.0),
                    egui::TextEdit::singleline(&mut ui_state.server_addr_draft)
                        .hint_text("Ex: speake.seudominio.com:47891 (opcional)"),
                );
                if primary_button(ui, "Salvar Servidor").clicked() {
                    speake.set_server_addr(&ui_state.server_addr_draft);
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

        // Noise floor tick
        let nf_x = rect.left() + 2.0 + ((noise_floor_db + 60.0) / 60.0).clamp(0.0, 1.0) * (rect.width() - 4.0);
        p.line_segment(
            [Pos2::new(nf_x, rect.top() + 3.0), Pos2::new(nf_x, rect.bottom() - 3.0)],
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(174, 181, 194, 150)),
        );

        // White VAD gate threshold marker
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
// Add Friend Modal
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
                        RichText::new("Adicionar Amigo no Speake")
                            .size(16.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("Cole a Tag (Nome#1234), Código de Convite (speake://...) ou IP:Porta direto.")
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(12.0);

                    ui.label(
                        RichText::new("Tag, Convite Speake ou IP:Porta")
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_sized(
                        Vec2::new(ui.available_width(), 30.0),
                        egui::TextEdit::singleline(&mut ui_state.add_friend_addr)
                            .hint_text("Ex: Gabriel#7392 ou speake://... ou 192.168.1.50:47890"),
                    );
                    ui.add_space(8.0);

                    ui.label(
                        RichText::new("Apelido (opcional para Tag/Convite)")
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
                        if primary_button(ui, "Adicionar").clicked() {
                            match speake.add_friend(&ui_state.add_friend_name, &ui_state.add_friend_addr) {
                                Ok(new_id) => {
                                    ui_state.selected_friend_id = Some(new_id);
                                    ui_state.show_voice_settings = false;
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
