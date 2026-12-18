use crate::app::{GamingSubTab, GgOptApp};
use crate::icons::IconKind;
use crate::overlay::{
    draw_mangohud_contents, OverlayCorner, OverlayHotkey, OverlayLayout,
};
use crate::theme::{
    ACCENT_PRIMARY, ACCENT_PRIMARY_HOVER, BG_INSET, BG_SIDEBAR, BG_SURFACE, BG_SURFACE_ALT,
    BORDER_HAIRLINE, BORDER_STRONG, STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::widgets::{
    badge, card, card_accent, hero_header, inset_box, pill_toggle, primary_button,
    segmented_bar, subtle_button,
};
use egui::{
    Align, Align2, Color32, ColorImage, FontId, Layout, Margin, Pos2, Rect, RichText, Rounding,
    ScrollArea, Sense, Stroke, TextureOptions, Ui, Vec2,
};
use gg_opt_win32::game_scanner::{
    add_custom_game, decode_cover_rgba, format_game_size, launch_game, open_install_folder,
    scan_installed_games, DetectedGame, GamePlatform,
};
use gg_opt_win32::memory_timer::{purge_memory_list, set_timer_resolution, MemoryCleanCommand};
use std::sync::atomic::Ordering;
use std::sync::mpsc;

impl GgOptApp {
    pub fn render_gaming_workspace(&mut self, ctx: &egui::Context) {
        // Slim Cinema Gaming Sidebar (228px)
        egui::SidePanel::left("gaming_sidebar")
            .exact_width(228.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                    .inner_margin(Margin::symmetric(12.0, 14.0)),
            )
            .show(ctx, |ui| {
                let fps_snap = self.fps_tracker.latest();
                inset_box(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("LIVE FPS")
                                .size(10.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{:.0}", fps_snap.fps))
                                    .size(15.0)
                                    .monospace()
                                    .strong()
                                    .color(STATUS_OK),
                            );
                        });
                    });
                    ui.label(
                        RichText::new(format!(
                            "1% Low: {:.0} · {:.1} ms",
                            fps_snap.fps_1pct_low, fps_snap.frametime_ms
                        ))
                        .size(10.5)
                        .monospace()
                        .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("Atalho: {}", self.overlay_cfg.hotkey.label()))
                            .size(10.0)
                            .color(TEXT_MUTED),
                    );
                });

                ui.add_space(10.0);
                crate::widgets::sidebar_group_label(ui, "HUB GAMING");

                let count_badge = format!("{}", self.games.len());
                if crate::widgets::sidebar_nav_item(
                    ui,
                    IconKind::Gamepad,
                    "Biblioteca de Jogos",
                    Some(&count_badge),
                    self.gaming_subtab == GamingSubTab::Library,
                )
                .clicked()
                {
                    self.gaming_subtab = GamingSubTab::Library;
                }

                let hud_badge = if self.overlay_cfg.enabled { "ON" } else { "OFF" };
                if crate::widgets::sidebar_nav_item(
                    ui,
                    IconKind::OverlayHud,
                    "Overlay FPS (MangoHud)",
                    Some(hud_badge),
                    self.gaming_subtab == GamingSubTab::Overlay,
                )
                .clicked()
                {
                    self.gaming_subtab = GamingSubTab::Overlay;
                }
            });

        // Main Gaming Canvas
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(crate::theme::BG_CANVAS)
                    .inner_margin(Margin::symmetric(24.0, 20.0)),
            )
            .show(ctx, |ui| match self.gaming_subtab {
                GamingSubTab::Library => self.render_gaming_library(ctx, ui),
                GamingSubTab::Overlay => self.render_gaming_overlay_studio(ui),
            });
    }

    fn ensure_cover_textures(&mut self, ctx: &egui::Context) {
        let mut decoded_this_frame = 0usize;
        let to_decode: Vec<(String, String)> = self
            .games
            .iter()
            .filter_map(|g| {
                let path = g.cover_path.as_ref()?;
                if !self.cover_textures.contains_key(&g.id) {
                    Some((g.id.clone(), path.clone()))
                } else {
                    None
                }
            })
            .take(2)
            .collect();

        for (id, path) in to_decode {
            if let Some((w, h, rgba)) = decode_cover_rgba(&path, 320, 480) {
                let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                let handle = ctx.load_texture(format!("cover_{id}"), img, TextureOptions::LINEAR);
                self.cover_textures.insert(id, Some(handle));
            } else {
                self.cover_textures.insert(id, None);
            }
            decoded_this_frame += 1;
        }
        if decoded_this_frame > 0 {
            ctx.request_repaint();
        }
    }

    fn render_gaming_library(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        self.ensure_cover_textures(ctx);

        let scanning = self.games_scan_rx.is_some();
        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::Gamepad,
                "Biblioteca Gaming Console",
                "Detecção automática Steam, Epic, Xbox Game Pass, Riot, GOG & Ubisoft com Game Boost 1-Clique.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let scan_btn = ui.add_enabled(
                    !scanning,
                    egui::Button::new(
                        RichText::new(if scanning { "Escaneando..." } else { "Reescanear" })
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(ACCENT_PRIMARY)
                    .rounding(Rounding::same(7.0)),
                );
                if scan_btn.clicked() {
                    let (tx, rx) = mpsc::channel();
                    self.games_scan_rx = Some(rx);
                    std::thread::spawn(move || {
                        let _ = tx.send(scan_installed_games());
                    });
                }
                if subtle_button(ui, "Configurar Overlay").clicked() {
                    self.gaming_subtab = GamingSubTab::Overlay;
                }
            });
        });
        ui.add_space(10.0);

        // Selected Game Featured Console Hero Banner
        let selected_game = self
            .selected_game_id
            .as_ref()
            .and_then(|id| self.games.iter().find(|g| &g.id == id))
            .or_else(|| self.games.first())
            .cloned();

        if let Some(ref hero) = selected_game {
            let (pr, pg, pb) = hero.platform.color_rgb();
            let plat_col = Color32::from_rgb(pr, pg, pb);
            card_accent(ui, plat_col, |ui| {
                ui.horizontal(|ui| {
                    // Poster thumbnail (102 x 146)
                    let poster_size = Vec2::new(102.0, 146.0);
                    let tex = self.cover_textures.get(&hero.id).and_then(|o| o.as_ref());
                    draw_poster_box(ui, poster_size, hero, tex, plat_col);
                    ui.add_space(10.0);

                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            badge(ui, hero.platform.label(), plat_col);
                            badge(ui, &format_game_size(hero.size_bytes), TEXT_SECONDARY);
                            if let Some(ref exe) = hero.exe_name {
                                badge(ui, exe, TEXT_MUTED);
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(&hero.title)
                                .size(22.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        if !hero.install_dir.is_empty() {
                            ui.label(
                                RichText::new(&hero.install_dir)
                                    .size(11.0)
                                    .monospace()
                                    .color(TEXT_MUTED),
                            );
                        }
                        ui.add_space(10.0);

                        ui.horizontal_wrapped(|ui| {
                            let play_btn = egui::Button::new(
                                RichText::new("▶  JOGAR COM GAME BOOST")
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::from_rgb(10, 10, 12)),
                            )
                            .fill(Color32::WHITE)
                            .stroke(Stroke::new(1.0_f32, Color32::WHITE))
                            .rounding(Rounding::same(8.0));
                            if ui.add(play_btn).clicked() {
                                self.launch_with_boost(hero);
                            }

                            if subtle_button(ui, "Abrir Pasta").clicked() {
                                open_install_folder(&hero.install_dir);
                            }

                            if let Some(ref exe) = hero.exe_name {
                                let mut wl = self.telemetry.controls.get_watchlist();
                                let exe_low = exe.to_lowercase();
                                let in_wl = wl.iter().any(|w| w.trim().eq_ignore_ascii_case(&exe_low));
                                let wl_label = if in_wl {
                                    "✓ Na Watchlist Boost"
                                } else {
                                    "+ Auto-Boost Watchlist"
                                };
                                if subtle_button(ui, wl_label).clicked() {
                                    if in_wl {
                                        wl.retain(|w| !w.trim().eq_ignore_ascii_case(&exe_low));
                                    } else {
                                        wl.push(exe.clone());
                                    }
                                    self.watchlist_input = wl.join(", ");
                                    self.telemetry.controls.set_watchlist(wl);
                                    let _ = self.telemetry.controls.export_config().save();
                                }
                            }

                            let mut ov = self.overlay_cfg.enabled;
                            if pill_toggle(ui, &mut ov).changed() {
                                self.overlay_cfg.enabled = ov;
                                let _ = self.overlay_cfg.save();
                            }
                            ui.label(
                                RichText::new("Overlay FPS")
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            );
                        });
                    });
                });
            });
            ui.add_space(10.0);
        }

        // Filter bar + Search + Add Custom Game
        ui.horizontal_wrapped(|ui| {
            let filters = [
                (None, "Todos"),
                (Some(GamePlatform::Steam), "Steam"),
                (Some(GamePlatform::Epic), "Epic"),
                (Some(GamePlatform::Xbox), "Xbox"),
                (Some(GamePlatform::Riot), "Riot"),
                (Some(GamePlatform::Custom), "Custom"),
            ];
            for (plat, lbl) in filters {
                let active = self.game_filter == plat;
                let btn = egui::Button::new(
                    RichText::new(lbl)
                        .size(11.5)
                        .strong()
                        .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
                )
                .fill(if active { ACCENT_PRIMARY } else { BG_SURFACE_ALT })
                .stroke(Stroke::new(
                    1.0_f32,
                    if active { ACCENT_PRIMARY_HOVER } else { BORDER_HAIRLINE },
                ))
                .rounding(Rounding::same(99.0));
                if ui.add(btn).clicked() {
                    self.game_filter = plat;
                }
            }

            ui.add_space(8.0);
            ui.label(RichText::new("Buscar:").color(TEXT_MUTED));
            ui.text_edit_singleline(&mut self.game_search);
        });

        ui.add_space(6.0);
        // Inline Custom Exe Adder
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Adicionar .exe:").size(11.5).color(TEXT_MUTED));
            ui.add(
                egui::TextEdit::singleline(&mut self.custom_game_title)
                    .hint_text("Nome do Jogo")
                    .desired_width(140.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.custom_game_path)
                    .hint_text(r"C:\Games\MeuJogo\jogo.exe")
                    .desired_width(250.0),
            );
            if subtle_button(ui, "+ Adicionar").clicked() && !self.custom_game_path.trim().is_empty()
            {
                if add_custom_game(&self.custom_game_title, &self.custom_game_path).is_ok() {
                    self.custom_game_title.clear();
                    self.custom_game_path.clear();
                    self.games = scan_installed_games();
                    self.action_logs.push("Jogo customizado adicionado à biblioteca.".into());
                }
            }
        });
        ui.add_space(10.0);

        if self.games.is_empty() {
            inset_box(ui, |ui| {
                ui.label(
                    RichText::new(if scanning {
                        "Escaneando pastas Steam, Epic, Xbox, Riot, GOG e Ubisoft..."
                    } else {
                        "Nenhum jogo detectado automaticamente. Adicione manualmente pelo caminho do .exe acima ou clique em Reescanear."
                    })
                    .color(TEXT_MUTED),
                );
            });
            return;
        }

        let q = self.game_search.to_lowercase();
        let filtered: Vec<DetectedGame> = self
            .games
            .iter()
            .filter(|g| {
                let plat_ok = match self.game_filter {
                    None => true,
                    Some(p) => g.platform == p,
                };
                let search_ok = q.is_empty() || g.title.to_lowercase().contains(&q);
                plat_ok && search_ok
            })
            .cloned()
            .collect();

        let avail_w = ui.available_width().max(420.0);
        let cols = (avail_w / 186.0).floor().clamp(2.0, 6.0) as usize;
        let card_w = ((avail_w - (cols as f32 - 1.0) * 12.0) / cols as f32).floor();
        let poster_h = (card_w * 1.28).clamp(170.0, 235.0);

        let mut clicked_id: Option<String> = None;
        let mut launch_target: Option<DetectedGame> = None;

        ScrollArea::vertical().show(ui, |ui| {
            for row_games in filtered.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for g in row_games {
                        let is_sel = selected_game.as_ref().map(|s| s.id == g.id).unwrap_or(false);
                        let (pr, pg, pb) = g.platform.color_rgb();
                        let plat_col = Color32::from_rgb(pr, pg, pb);

                        let (card_rect, card_resp) = ui.allocate_exact_size(
                            Vec2::new(card_w, poster_h + 58.0),
                            Sense::click(),
                        );
                        if ui.is_rect_visible(card_rect) {
                            let hovered = card_resp.hovered();
                            let border = if is_sel {
                                ACCENT_PRIMARY
                            } else if hovered {
                                BORDER_STRONG
                            } else {
                                BORDER_HAIRLINE
                            };
                            let fill = if hovered { BG_SURFACE_ALT } else { BG_SURFACE };
                            ui.painter().rect(
                                card_rect,
                                Rounding::same(10.0),
                                fill,
                                Stroke::new(if is_sel { 1.8_f32 } else { 1.0_f32 }, border),
                            );

                            let poster_rect = Rect::from_min_size(
                                Pos2::new(card_rect.left() + 6.0, card_rect.top() + 6.0),
                                Vec2::new(card_w - 12.0, poster_h - 6.0),
                            );
                            let tex = self.cover_textures.get(&g.id).and_then(|o| o.as_ref());
                            paint_poster_in_rect(ui.painter(), poster_rect, g, tex, plat_col);

                            // Title + Footer
                            let title_pos = Pos2::new(card_rect.left() + 10.0, poster_rect.bottom() + 10.0);
                            let short_title = truncate_str(&g.title, 20);
                            ui.painter().text(
                                title_pos,
                                Align2::LEFT_TOP,
                                short_title,
                                FontId::proportional(12.5),
                                TEXT_PRIMARY,
                            );
                            ui.painter().text(
                                Pos2::new(card_rect.left() + 10.0, poster_rect.bottom() + 29.0),
                                Align2::LEFT_TOP,
                                format!("{} · {}", g.platform.label(), format_game_size(g.size_bytes)),
                                FontId::proportional(10.5),
                                TEXT_MUTED,
                            );
                        }

                        if card_resp.clicked() {
                            clicked_id = Some(g.id.clone());
                        }
                        if card_resp.double_clicked() {
                            launch_target = Some(g.clone());
                        }
                    }
                });
                ui.add_space(12.0);
            }
        });

        if let Some(id) = clicked_id {
            self.selected_game_id = Some(id);
        }
        if let Some(g) = launch_target {
            self.launch_with_boost(&g);
        }
    }

    fn launch_with_boost(&mut self, game: &DetectedGame) {
        let _ = purge_memory_list(MemoryCleanCommand::PurgeStandbyList);
        let _ = set_timer_resolution(5000, true);
        self.telemetry
            .controls
            .game_boost_enabled
            .store(true, Ordering::Relaxed);
        if let Some(ref exe) = game.exe_name {
            let mut wl = self.telemetry.controls.get_watchlist();
            if !wl.iter().any(|w| w.trim().eq_ignore_ascii_case(exe)) {
                wl.push(exe.clone());
                self.watchlist_input = wl.join(", ");
                self.telemetry.controls.set_watchlist(wl);
            }
        }
        if self.gpu_profiles.auto_game_oc_enabled {
            let gpu_idx = self.gpu_caps.get(self.selected_gpu_idx).map(|c| c.index).unwrap_or(0);
            if let Some(prof) = self
                .gpu_profiles
                .slots
                .get(self.gpu_profiles.auto_game_oc_slot)
                .cloned()
            {
                let _ = self.gpu_engine.apply_profile(gpu_idx, &prof);
            }
        }
        match launch_game(game) {
            Ok(()) => self.action_logs.push(format!(
                "Iniciado com Game Boost: {} ({})",
                game.title,
                game.platform.label()
            )),
            Err(e) => self
                .action_logs
                .push(format!("Erro ao iniciar {}: {e}", game.title)),
        }
    }

    fn render_gaming_overlay_studio(&mut self, ui: &mut Ui) {
        let snap = self.telemetry.latest();
        let fps = self.fps_tracker.latest();

        ui.horizontal(|ui| {
            hero_header(
                ui,
                IconKind::OverlayHud,
                "Overlay FPS MangoHud",
                "HUD transparente click-through Always-On-Top idêntico ao MangoHud (sem injeção em anti-cheats).",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Salvar Config Overlay").clicked() {
                    match self.overlay_cfg.save() {
                        Ok(()) => self
                            .action_logs
                            .push("Configuração do Overlay MangoHud salva.".into()),
                        Err(e) => self.action_logs.push(format!("Erro overlay: {e}")),
                    }
                }
                let mut enabled = self.overlay_cfg.enabled;
                if pill_toggle(ui, &mut enabled).changed() {
                    self.overlay_cfg.enabled = enabled;
                    let _ = self.overlay_cfg.save();
                }
                ui.label(
                    RichText::new("Ativar Contador FPS (HUD):")
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
            });
        });
        ui.add_space(12.0);

        ScrollArea::vertical().show(ui, |ui| {
            ui.columns(2, |cols| {
                card(&mut cols[0], |ui| {
                    ui.label(
                        RichText::new("Layout & Posição")
                            .size(14.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    segmented_bar(
                        ui,
                        &mut self.overlay_cfg.layout,
                        &[
                            (OverlayLayout::MangoVertical, "MangoHud Vertical"),
                            (OverlayLayout::MangoHorizontal, "Barra Horizontal"),
                            (OverlayLayout::CompactPill, "Compacto"),
                        ],
                    );

                    ui.add_space(8.0);
                    ui.label(RichText::new("Canto da Tela:").size(12.0).color(TEXT_SECONDARY));
                    ui.horizontal_wrapped(|ui| {
                        for corner in [
                            OverlayCorner::TopLeft,
                            OverlayCorner::TopCenter,
                            OverlayCorner::TopRight,
                            OverlayCorner::BottomLeft,
                            OverlayCorner::BottomRight,
                        ] {
                            let active = self.overlay_cfg.corner == corner;
                            let btn = egui::Button::new(
                                RichText::new(corner.label())
                                    .size(11.0)
                                    .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
                            )
                            .fill(if active { ACCENT_PRIMARY } else { BG_SURFACE_ALT })
                            .rounding(Rounding::same(5.0));
                            if ui.add(btn).clicked() {
                                self.overlay_cfg.corner = corner;
                            }
                        }
                    });

                    ui.add_space(10.0);
                    inset_box(ui, |ui| {
                        ui.horizontal(|ui| {
                            if pill_toggle(ui, &mut self.overlay_cfg.only_in_games).changed() {
                                let _ = self.overlay_cfg.save();
                            }
                            ui.label(
                                RichText::new("Exibir apenas dentro de jogos (oculta no Desktop/Browser)")
                                    .size(12.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                        });
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Atalho Global (Ligar / Desligar em qualquer tela ou jogo):")
                                .size(11.5)
                                .color(TEXT_SECONDARY),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for hk in OverlayHotkey::all() {
                                let active = self.overlay_cfg.hotkey == *hk;
                                let btn = egui::Button::new(
                                    RichText::new(hk.label())
                                        .size(11.0)
                                        .strong()
                                        .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
                                )
                                .fill(if active { ACCENT_PRIMARY } else { BG_SURFACE_ALT })
                                .rounding(Rounding::same(5.0));
                                if ui.add(btn).clicked() {
                                    self.overlay_cfg.hotkey = *hk;
                                    let _ = self.overlay_cfg.save();
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Opacidade do Fundo:").size(12.0).color(TEXT_SECONDARY));
                            ui.add(egui::Slider::new(&mut self.overlay_cfg.opacity, 0.0..=0.90));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Escala do HUD:").size(12.0).color(TEXT_SECONDARY));
                            ui.add(egui::Slider::new(&mut self.overlay_cfg.scale, 0.8..=1.5).suffix("x"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Margem X:").size(12.0).color(TEXT_SECONDARY));
                            ui.add(egui::DragValue::new(&mut self.overlay_cfg.margin_x).range(0..=160));
                            ui.label(RichText::new("Margem Y:").size(12.0).color(TEXT_SECONDARY));
                            ui.add(egui::DragValue::new(&mut self.overlay_cfg.margin_y).range(0..=160));
                        });
                    });

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Métricas Exibidas")
                            .size(13.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    toggle_row(ui, &mut self.overlay_cfg.show_fps, "Contador FPS");
                    toggle_row(ui, &mut self.overlay_cfg.show_1pct_low, "1% Low FPS & Frametime (ms)");
                    toggle_row(
                        ui,
                        &mut self.overlay_cfg.show_frametime_graph,
                        "Gráfico de Frametime ao vivo",
                    );
                    toggle_row(ui, &mut self.overlay_cfg.show_gpu, "GPU (Carga %, °C, Watts)");
                    toggle_row(ui, &mut self.overlay_cfg.show_vram, "VRAM & Clock GPU");
                    toggle_row(ui, &mut self.overlay_cfg.show_cpu, "CPU (Uso % & Processos)");
                    toggle_row(ui, &mut self.overlay_cfg.show_ram, "Memória RAM (GB)");
                });

                card_accent(&mut cols[1], STATUS_OK, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Pré-Visualização Ao Vivo (MangoHud)")
                                .size(14.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            badge(
                                ui,
                                if self.overlay_cfg.enabled {
                                    "HUD ATIVO NA TELA"
                                } else {
                                    "HUD DESATIVADO"
                                },
                                if self.overlay_cfg.enabled { STATUS_OK } else { STATUS_WARN },
                            );
                        });
                    });
                    ui.add_space(8.0);

                    egui::Frame::none()
                        .fill(Color32::from_rgb(16, 20, 29))
                        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::same(18.0))
                        .show(ui, |ui| {
                            ui.set_min_height(230.0);
                            draw_mangohud_contents(ui, &self.overlay_cfg, &snap, &fps);
                        });

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Dica: o overlay é transparente e click-through (cliques passam direto para o jogo). Para aparecer sobre jogos, use modo Janela Sem Bordas (Borderless Fullscreen).",
                        )
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                });
            });
        });
    }
}

fn toggle_row(ui: &mut Ui, val: &mut bool, label: &str) {
    ui.horizontal(|ui| {
        pill_toggle(ui, val);
        ui.label(RichText::new(label).size(12.0).color(TEXT_SECONDARY));
    });
}

fn draw_poster_box(
    ui: &mut Ui,
    size: Vec2,
    game: &DetectedGame,
    tex: Option<&egui::TextureHandle>,
    plat_col: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_poster_in_rect(ui.painter(), rect, game, tex, plat_col);
    }
}

fn paint_poster_in_rect(
    painter: &egui::Painter,
    rect: Rect,
    game: &DetectedGame,
    tex: Option<&egui::TextureHandle>,
    plat_col: Color32,
) {
    painter.rect(
        rect,
        Rounding::same(7.0),
        BG_INSET,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(plat_col.r(), plat_col.g(), plat_col.b(), 80)),
    );

    if let Some(t) = tex {
        painter.image(
            t.id(),
            rect.shrink(1.0),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        // Stylized console monogram poster when no local artwork exists
        let accent_bg = Color32::from_rgba_unmultiplied(plat_col.r(), plat_col.g(), plat_col.b(), 28);
        painter.rect_filled(rect.shrink(2.0), Rounding::same(6.0), accent_bg);
        let initials: String = game
            .title
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            if initials.is_empty() { "GG".to_string() } else { initials },
            FontId::proportional(28.0),
            plat_col,
        );
    }

    // Platform corner pill
    let pill = Rect::from_min_size(
        Pos2::new(rect.left() + 6.0, rect.top() + 6.0),
        Vec2::new(66.0, 16.0),
    );
    painter.rect_filled(
        pill,
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(10, 12, 16, 205),
    );
    painter.text(
        pill.center(),
        Align2::CENTER_CENTER,
        game.platform.label(),
        FontId::monospace(8.5),
        plat_col,
    );
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = chars[..max_chars.saturating_sub(1)].iter().collect();
        out.push('…');
        out
    }
}
