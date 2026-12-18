use crate::app::{GamingSubTab, GgOptApp};
use crate::icons::IconKind;
use crate::overlay::{
    draw_mangohud_contents, OverlayCorner, OverlayHotkey, OverlayLayout,
};
use crate::theme::{
    ACCENT_PRIMARY, ACCENT_PRIMARY_HOVER, BG_INSET, BG_SIDEBAR, BG_SURFACE, BG_SURFACE_ALT,
    BORDER_HAIRLINE, STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::widgets::{
    badge, card, card_accent, hero_header, inset_box, modal_scrim, pill_toggle, primary_button,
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
                "Gaming Hub",
                "Sua biblioteca unificada com Game Boost em 1 clique & HUD estilo MangoHud.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let scan_btn = ui.add_enabled(
                    !scanning,
                    egui::Button::new(
                        RichText::new(if scanning { "Escaneando..." } else { "Reescanear" })
                            .strong()
                            .size(12.2)
                            .color(Color32::WHITE),
                    )
                    .fill(ACCENT_PRIMARY)
                    .stroke(Stroke::new(1.0_f32, ACCENT_PRIMARY_HOVER))
                    .rounding(Rounding::same(8.0)),
                );
                if scan_btn.clicked() {
                    let (tx, rx) = mpsc::channel();
                    self.games_scan_rx = Some(rx);
                    std::thread::spawn(move || {
                        let _ = tx.send(scan_installed_games());
                    });
                }
                if subtle_button(ui, "Overlay HUD").clicked() {
                    self.gaming_subtab = GamingSubTab::Overlay;
                }
                if subtle_button(ui, "+ Adicionar .exe").clicked() {
                    self.show_add_game_modal = true;
                }
            });
        });
        ui.add_space(12.0);

        // Selected Game Featured Netflix Cinema Stage
        let selected_game = self
            .selected_game_id
            .as_ref()
            .and_then(|id| self.games.iter().find(|g| &g.id == id))
            .or_else(|| self.games.first())
            .cloned();

        if let Some(ref hero) = selected_game {
            let (pr, pg, pb) = hero.platform.color_rgb();
            let plat_col = Color32::from_rgb(pr, pg, pb);
            let hero_border = Color32::from_rgba_unmultiplied(
                ACCENT_PRIMARY.r(),
                ACCENT_PRIMARY.g(),
                ACCENT_PRIMARY.b(),
                75,
            );
            egui::Frame::none()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, hero_border))
                .rounding(Rounding::same(14.0))
                .shadow(egui::epaint::Shadow {
                    offset: egui::vec2(0.0, 8.0),
                    blur: 24.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(120),
                })
                .inner_margin(Margin::symmetric(18.0, 16.0))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let poster_size = Vec2::new(118.0, 162.0);
                        let tex = self.cover_textures.get(&hero.id).and_then(|o| o.as_ref());
                        draw_poster_box(ui, poster_size, hero, tex, plat_col);
                        ui.add_space(12.0);

                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                badge(ui, hero.platform.label(), plat_col);
                                badge(ui, &format_game_size(hero.size_bytes), TEXT_SECONDARY);
                                if let Some(ref exe) = hero.exe_name {
                                    badge(ui, exe, TEXT_MUTED);
                                }
                            });
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(&hero.title)
                                    .size(25.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            if !hero.install_dir.is_empty() {
                                ui.label(
                                    RichText::new(truncate_str(&hero.install_dir, 64))
                                        .size(11.0)
                                        .monospace()
                                        .color(TEXT_MUTED),
                                );
                            }
                            ui.add_space(14.0);

                            ui.horizontal_wrapped(|ui| {
                                let play_btn = egui::Button::new(
                                    RichText::new("▶   JOGAR AGORA")
                                        .size(13.0)
                                        .strong()
                                        .color(Color32::from_rgb(9, 10, 15)),
                                )
                                .fill(Color32::WHITE)
                                .stroke(Stroke::new(1.0_f32, Color32::WHITE))
                                .min_size(Vec2::new(146.0, 34.0))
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
                                    let in_wl =
                                        wl.iter().any(|w| w.trim().eq_ignore_ascii_case(&exe_low));
                                    let wl_label = if in_wl {
                                        "✓ Auto-Boost Ativo"
                                    } else {
                                        "+ Auto-Boost"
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

                                ui.add_space(4.0);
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
            ui.add_space(12.0);
        }

        // Clean Filter Chips + Right-Aligned Search Bar (never clips)
        ui.horizontal(|ui| {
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

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.game_search)
                        .hint_text("Buscar jogo...")
                        .desired_width(175.0),
                );
            });
        });
        ui.add_space(12.0);

        if self.games.is_empty() {
            inset_box(ui, |ui| {
                ui.label(
                    RichText::new(if scanning {
                        "Escaneando pastas Steam, Epic, Xbox, Riot, GOG e Ubisoft..."
                    } else {
                        "Nenhum jogo detectado automaticamente. Clique em \"+ Adicionar .exe\" no topo ou em Reescanear."
                    })
                    .color(TEXT_MUTED),
                );
            });
        } else {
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
            let cols = (avail_w / 172.0).floor().clamp(2.0, 6.0) as usize;
            let gap = 14.0_f32;
            let card_w = ((avail_w - (cols as f32 - 1.0) * gap) / cols as f32).floor();
            let poster_h = (card_w * 1.40).clamp(210.0, 290.0);

            let mut clicked_id: Option<String> = None;
            let mut launch_target: Option<DetectedGame> = None;

            ScrollArea::vertical().show(ui, |ui| {
                for row_games in filtered.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for g in row_games {
                            let is_sel = selected_game.as_ref().map(|s| s.id == g.id).unwrap_or(false);
                            let (pr, pg, pb) = g.platform.color_rgb();
                            let plat_col = Color32::from_rgb(pr, pg, pb);

                            let (card_rect, card_resp) = ui.allocate_exact_size(
                                Vec2::new(card_w, poster_h),
                                Sense::click(),
                            );
                            if ui.is_rect_visible(card_rect) {
                                let hovered = card_resp.hovered();
                                let tex = self.cover_textures.get(&g.id).and_then(|o| o.as_ref());
                                paint_poster_in_rect(ui.painter(), card_rect, g, tex, plat_col);

                                // Smooth bottom gradient scrim over lower 42% for floating Netflix title
                                let scrim_bands = 6usize;
                                let scrim_top = card_rect.bottom() - card_rect.height() * 0.44;
                                let band_h = (card_rect.bottom() - scrim_top) / scrim_bands as f32;
                                for b in 0..scrim_bands {
                                    let alpha = ((b + 1) as f32 / scrim_bands as f32 * 230.0) as u8;
                                    let y0 = scrim_top + b as f32 * band_h;
                                    let y1 = (y0 + band_h + 1.0).min(card_rect.bottom() - 1.0);
                                    let rnd = if b == scrim_bands - 1 {
                                        Rounding {
                                            nw: 0.0,
                                            ne: 0.0,
                                            sw: 11.0,
                                            se: 11.0,
                                        }
                                    } else {
                                        Rounding::ZERO
                                    };
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(
                                            Pos2::new(card_rect.left() + 1.0, y0),
                                            Pos2::new(card_rect.right() - 1.0, y1),
                                        ),
                                        rnd,
                                        Color32::from_rgba_unmultiplied(8, 10, 15, alpha),
                                    );
                                }

                                // Floating title + subtitle directly inside poster bottom
                                let short_title = truncate_str(&g.title, 20);
                                ui.painter().text(
                                    Pos2::new(card_rect.left() + 12.0, card_rect.bottom() - 38.0),
                                    Align2::LEFT_TOP,
                                    short_title,
                                    FontId::proportional(13.5),
                                    TEXT_PRIMARY,
                                );
                                ui.painter().text(
                                    Pos2::new(card_rect.left() + 12.0, card_rect.bottom() - 20.0),
                                    Align2::LEFT_TOP,
                                    format!(
                                        "{} · {}",
                                        g.platform.label(),
                                        format_game_size(g.size_bytes)
                                    ),
                                    FontId::proportional(10.5),
                                    TEXT_SECONDARY,
                                );

                                // Hover quick-play pill badge in top-right
                                if hovered {
                                    let play_pill = Rect::from_min_size(
                                        Pos2::new(card_rect.right() - 62.0, card_rect.top() + 8.0),
                                        Vec2::new(54.0, 20.0),
                                    );
                                    ui.painter().rect_filled(
                                        play_pill,
                                        Rounding::same(99.0),
                                        STATUS_OK,
                                    );
                                    ui.painter().text(
                                        play_pill.center(),
                                        Align2::CENTER_CENTER,
                                        "▶ JOGAR",
                                        FontId::proportional(9.5),
                                        Color32::from_rgb(9, 10, 15),
                                    );
                                }

                                // Outer luminous border on selection/hover
                                let border = if is_sel {
                                    ACCENT_PRIMARY
                                } else if hovered {
                                    ACCENT_PRIMARY_HOVER
                                } else {
                                    BORDER_HAIRLINE
                                };
                                ui.painter().rect_stroke(
                                    card_rect,
                                    Rounding::same(12.0),
                                    Stroke::new(
                                        if is_sel || hovered { 2.0_f32 } else { 1.0_f32 },
                                        border,
                                    ),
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
                    ui.add_space(gap);
                }
            });

            if let Some(id) = clicked_id {
                self.selected_game_id = Some(id);
            }
            if let Some(g) = launch_target {
                self.launch_with_boost(&g);
            }
        }

        // Clean Modal for Adding Custom Game (.exe)
        if self.show_add_game_modal {
            modal_scrim(ctx);
            egui::Window::new("Adicionar Jogo Manualmente")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .fixed_size(Vec2::new(400.0, 195.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("Nome do Jogo")
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_sized(
                        Vec2::new(ui.available_width(), 30.0),
                        egui::TextEdit::singleline(&mut self.custom_game_title)
                            .hint_text("Ex: Valorant"),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Caminho do Executável (.exe)")
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_sized(
                        Vec2::new(ui.available_width(), 30.0),
                        egui::TextEdit::singleline(&mut self.custom_game_path)
                            .hint_text(r"Ex: C:\Games\MeuJogo\jogo.exe"),
                    );
                    ui.add_space(14.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let valid = !self.custom_game_path.trim().is_empty();
                        ui.add_enabled_ui(valid, |ui| {
                            if primary_button(ui, "Adicionar").clicked() {
                                if add_custom_game(&self.custom_game_title, &self.custom_game_path)
                                    .is_ok()
                                {
                                    self.custom_game_title.clear();
                                    self.custom_game_path.clear();
                                    self.games = scan_installed_games();
                                    self.show_add_game_modal = false;
                                    self.action_logs
                                        .push("Jogo customizado adicionado à biblioteca.".into());
                                }
                            }
                        });
                        if subtle_button(ui, "Cancelar").clicked() {
                            self.show_add_game_modal = false;
                        }
                    });
                });
        }
    }

    fn launch_with_boost(&mut self, game: &DetectedGame) {
        if let Err(e) = launch_game(game) {
            self.action_logs
                .push(format!("Erro ao iniciar {}: {e}", game.title));
            return;
        }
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
                let _ = self.telemetry.controls.export_config().save();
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
        self.action_logs.push(format!(
            "Iniciado com Game Boost: {} ({})",
            game.title,
            game.platform.label()
        ));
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
    painter.rect_filled(rect, Rounding::same(12.0), BG_INSET);

    if let Some(t) = tex {
        painter.image(
            t.id(),
            rect.shrink(1.0),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        // Stylized cinema multi-band artwork when no local cover exists
        let mut h = 0u32;
        for b in game.title.as_bytes() {
            h = h.wrapping_mul(31).wrapping_add(*b as u32);
        }
        let hue_pair = match h % 4 {
            0 => (Color32::from_rgb(28, 36, 82), Color32::from_rgb(13, 16, 30)),
            1 => (Color32::from_rgb(20, 68, 66), Color32::from_rgb(11, 18, 24)),
            2 => (Color32::from_rgb(66, 34, 88), Color32::from_rgb(16, 14, 28)),
            _ => (Color32::from_rgb(74, 42, 28), Color32::from_rgb(18, 14, 16)),
        };
        let bands = 6usize;
        let bh = (rect.height() - 2.0) / bands as f32;
        for idx in 0..bands {
            let t = idx as f32 / (bands - 1) as f32;
            let r = (hue_pair.0.r() as f32 * (1.0 - t) + hue_pair.1.r() as f32 * t) as u8;
            let g = (hue_pair.0.g() as f32 * (1.0 - t) + hue_pair.1.g() as f32 * t) as u8;
            let b = (hue_pair.0.b() as f32 * (1.0 - t) + hue_pair.1.b() as f32 * t) as u8;
            let rnd = if idx == 0 {
                Rounding { nw: 11.0, ne: 11.0, sw: 0.0, se: 0.0 }
            } else if idx == bands - 1 {
                Rounding { nw: 0.0, ne: 0.0, sw: 11.0, se: 11.0 }
            } else {
                Rounding::ZERO
            };
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.left() + 1.0, rect.top() + 1.0 + idx as f32 * bh),
                    Pos2::new(rect.right() - 1.0, (rect.top() + 1.0 + (idx + 1) as f32 * bh + 0.5).min(rect.bottom() - 1.0)),
                ),
                rnd,
                Color32::from_rgb(r, g, b),
            );
        }

        // Subtle centered glowing monogram medallion
        let medallion = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.42);
        painter.circle(
            medallion,
            28.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 34)),
        );
        let initials: String = game
            .title
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        painter.text(
            medallion,
            Align2::CENTER_CENTER,
            if initials.is_empty() { "GG".to_string() } else { initials },
            FontId::proportional(24.0),
            TEXT_PRIMARY,
        );
    }

    // Sleek floating platform pill (top-left)
    let pill = Rect::from_min_size(
        Pos2::new(rect.left() + 8.0, rect.top() + 8.0),
        Vec2::new(62.0, 18.0),
    );
    painter.rect_filled(
        pill,
        Rounding::same(99.0),
        Color32::from_rgba_unmultiplied(9, 10, 15, 215),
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
