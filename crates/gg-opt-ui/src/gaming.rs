use crate::app::{GamingSubTab, GgOptApp};
use crate::icons::IconKind;
use crate::overlay::{
    draw_mangohud_contents, OverlayCorner, OverlayHotkey, OverlayLayout,
};
use crate::theme::{
    ACCENT_PRIMARY, ACCENT_PRIMARY_HOVER, BG_CANVAS, BG_INSET, BG_SURFACE, BG_SURFACE_ALT,
    BG_TITLEBAR, BORDER_HAIRLINE, BORDER_STRONG, STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY,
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
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::mpsc;

const GAMING_HERO_BG_BYTES: &[u8] = include_bytes!("../assets/gaming_hero_bg.jpg");

impl GgOptApp {
    fn ensure_gaming_hero_texture(&mut self, ctx: &egui::Context) {
        if self.gaming_hero_tex.is_some() {
            return;
        }
        let cache_dir = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\ProgramData"))
            .join("GG-OPT");
        let _ = std::fs::create_dir_all(&cache_dir);
        let hero_path = cache_dir.join("gaming_hero_bg.jpg");
        let needs_write = std::fs::metadata(&hero_path)
            .map(|m| m.len() != GAMING_HERO_BG_BYTES.len() as u64)
            .unwrap_or(true);
        if needs_write {
            let _ = std::fs::write(&hero_path, GAMING_HERO_BG_BYTES);
        }
        let path_str = hero_path.to_string_lossy();
        let tex = decode_cover_rgba(&path_str, 1600, 480).map(|(w, h, rgba)| {
            let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            ctx.load_texture("gg_gaming_hero_bg", img, TextureOptions::LINEAR)
        });
        self.gaming_hero_tex = Some(tex);
    }

    pub fn render_gaming_workspace(&mut self, ctx: &egui::Context) {
        self.ensure_gaming_hero_texture(ctx);

        // Sleek Bottom Hardware Status Footer (exact match to mockup)
        let gpu_label = self
            .gpu_caps
            .get(self.selected_gpu_idx)
            .map(|c| c.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.sys.gpu_vendor.label().to_string());
        let cpu_label = truncate_str(self.sys.cpu_name.trim(), 34);
        let ram_gb = self.sys.total_ram_gb;
        let speake_snap = self.speake.snapshot();
        let ping_label = if let Some(ms) = speake_snap.supabase_latency_ms {
            format!("Ping: {ms}ms")
        } else {
            format!("{} jogos", self.games.len())
        };

        egui::TopBottomPanel::bottom("gaming_status_footer")
            .exact_height(28.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_TITLEBAR)
                    .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                    .inner_margin(Margin::symmetric(20.0, 4.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "GPU: {gpu_label}  |  CPU: {cpu_label}  |  RAM: {ram_gb}GB  |  Drivers: Atualizados"
                        ))
                        .size(10.8)
                        .color(TEXT_MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("GG-OPT Engine Active · {ping_label}"))
                                .size(10.8)
                                .color(TEXT_MUTED),
                        );
                    });
                });
            });

        // Full-Width Gaming Canvas (NO left sidebar — matches mockup edge-to-edge)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_CANVAS)
                    .inner_margin(Margin::symmetric(20.0, 14.0)),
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
                if self.cover_textures.contains_key(&g.id) {
                    return None;
                }
                if let Some(ref path) = g.cover_path {
                    return Some((g.id.clone(), path.clone()));
                }
                self.green_games
                    .ensure_cover_path(&g.id, &g.title, "")
                    .map(|p| (g.id.clone(), p.to_string_lossy().into_owned()))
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

        let snap = self.telemetry.latest();
        let fps = self.fps_tracker.latest();
        let scanning = self.games_scan_rx.is_some();

        // 1. FULL-WIDTH CYBERPUNK HERO BANNER WITH FLOATING LIVE TELEMETRY HUD CARD
        let banner_w = ui.available_width().max(400.0);
        let banner_h = 224.0_f32;
        let (banner_rect, _) = ui.allocate_exact_size(Vec2::new(banner_w, banner_h), Sense::hover());

        if ui.is_rect_visible(banner_rect) {
            let p = ui.painter();
            p.rect(
                banner_rect,
                Rounding::same(14.0),
                BG_SURFACE,
                Stroke::new(1.0_f32, BORDER_HAIRLINE),
            );

            // Hero backdrop image (aspect-fill)
            let inner_rect = banner_rect.shrink(1.0);
            if let Some(Some(ref hero_tex)) = self.gaming_hero_tex {
                let [tw, th] = hero_tex.size();
                let uv = if tw > 0 && th > 0 {
                    let tex_aspect = tw as f32 / th as f32;
                    let rect_aspect = inner_rect.width() / inner_rect.height().max(1.0);
                    if tex_aspect > rect_aspect {
                        let u_span = rect_aspect / tex_aspect;
                        let u_off = (1.0 - u_span) * 0.5;
                        Rect::from_min_max(Pos2::new(u_off, 0.0), Pos2::new(1.0 - u_off, 1.0))
                    } else {
                        let v_span = tex_aspect / rect_aspect;
                        let v_off = (1.0 - v_span) * 0.5;
                        Rect::from_min_max(Pos2::new(0.0, v_off), Pos2::new(1.0, 1.0 - v_off))
                    }
                } else {
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
                };
                p.image(hero_tex.id(), inner_rect, uv, Color32::WHITE);
            } else {
                p.rect_filled(inner_rect, Rounding::same(13.0), Color32::from_rgb(13, 19, 30));
            }

            // Atmospheric dark vignette (left & bottom fade)
            for i in 0..5 {
                let t = i as f32 / 5.0;
                let alpha = ((1.0 - t) * 145.0) as u8;
                let w = inner_rect.width() * 0.09;
                p.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(inner_rect.left() + i as f32 * w, inner_rect.top()),
                        Vec2::new(w + 1.0, inner_rect.height()),
                    ),
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(9, 10, 15, alpha),
                );
            }
            for i in 0..5 {
                let alpha = ((i + 1) as f32 / 5.0 * 185.0) as u8;
                let h = inner_rect.height() * 0.11;
                let y = inner_rect.bottom() - (5 - i) as f32 * h;
                p.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(inner_rect.left(), y),
                        Vec2::new(inner_rect.width(), h + 1.0),
                    ),
                    if i == 4 {
                        Rounding { nw: 0.0, ne: 0.0, sw: 13.0, se: 13.0 }
                    } else {
                        Rounding::ZERO
                    },
                    Color32::from_rgba_unmultiplied(9, 10, 15, alpha),
                );
            }

            // Floating Frosted Glass MangoHud Card (top-left inside banner)
            let hud_rect = Rect::from_min_size(
                Pos2::new(banner_rect.left() + 18.0, banner_rect.top() + 18.0),
                Vec2::new(268.0, 158.0),
            );
            p.rect(
                hud_rect,
                Rounding::same(11.0),
                Color32::from_rgba_unmultiplied(12, 16, 24, 214),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
            );

            let gpu_load = snap.gpu.as_ref().map(|g| g.gpu_load_pct).unwrap_or(0);
            let gpu_temp = snap.gpu.as_ref().map(|g| g.temp_c).unwrap_or(0);
            let cpu_pct = snap.cpu_usage_pct.round().clamp(0.0, 100.0) as u32;
            let ram_used = snap.ram_used_gb;
            let ram_total = snap.ram_total_gb.max(self.sys.total_ram_gb as f32);
            let fps_val = fps.fps.round().max(0.0) as u32;
            let fps_low = fps.fps_1pct_low.round().max(0.0) as u32;
            let ft_ms = fps.frametime_ms;

            let mono = FontId::monospace(13.2);
            let lx = hud_rect.left() + 16.0;
            let vx = hud_rect.left() + 62.0;
            let mut ry = hud_rect.top() + 16.0;
            let step = 22.0_f32;

            p.text(Pos2::new(lx, ry), Align2::LEFT_TOP, "GPU", mono.clone(), STATUS_OK);
            let gpu_val = if gpu_temp > 0 {
                format!("{gpu_load:>2}%   {gpu_temp}°C")
            } else {
                format!("{gpu_load:>2}%")
            };
            p.text(Pos2::new(vx, ry), Align2::LEFT_TOP, gpu_val, mono.clone(), TEXT_PRIMARY);
            ry += step;

            p.text(Pos2::new(lx, ry), Align2::LEFT_TOP, "CPU", mono.clone(), Color32::from_rgb(92, 168, 255));
            p.text(
                Pos2::new(vx, ry),
                Align2::LEFT_TOP,
                format!("{cpu_pct:>2}%   {}T", self.sys.cpu_logical_cores),
                mono.clone(),
                TEXT_PRIMARY,
            );
            ry += step;

            p.text(Pos2::new(lx, ry), Align2::LEFT_TOP, "RAM", mono.clone(), TEXT_SECONDARY);
            p.text(
                Pos2::new(vx, ry),
                Align2::LEFT_TOP,
                format!("{ram_used:.1} / {ram_total:.0} GB"),
                mono.clone(),
                TEXT_PRIMARY,
            );
            ry += step;

            p.text(Pos2::new(lx, ry), Align2::LEFT_TOP, "FPS", mono.clone(), STATUS_OK);
            p.text(
                Pos2::new(vx, ry),
                Align2::LEFT_TOP,
                format!("{fps_val:<3}"),
                FontId::monospace(13.8),
                STATUS_OK,
            );
            p.text(
                Pos2::new(vx + 44.0, ry),
                Align2::LEFT_TOP,
                format!("1%: {fps_low:<3}  {ft_ms:.1}ms"),
                mono,
                TEXT_PRIMARY,
            );

            // Smooth Glowing Emerald Frametime Wave at bottom of HUD card
            let wave_rect = Rect::from_min_max(
                Pos2::new(hud_rect.left() + 16.0, hud_rect.bottom() - 40.0),
                Pos2::new(hud_rect.right() - 16.0, hud_rect.bottom() - 14.0),
            );
            paint_hero_emerald_wave(p, wave_rect, &fps.history_ms);
        }

        // Top-right compact utility pills inside banner (Overlay HUD, + .exe, Rescan)
        let actions_rect = Rect::from_min_max(
            Pos2::new(banner_rect.right() - 290.0, banner_rect.top() + 14.0),
            Pos2::new(banner_rect.right() - 14.0, banner_rect.top() + 46.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(actions_rect), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let hud_lbl = if self.overlay_cfg.enabled {
                    "HUD: ON"
                } else {
                    "HUD: OFF"
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(hud_lbl)
                                .size(11.0)
                                .strong()
                                .color(if self.overlay_cfg.enabled { STATUS_OK } else { TEXT_SECONDARY }),
                        )
                        .fill(Color32::from_rgba_unmultiplied(12, 16, 24, 210))
                        .stroke(Stroke::new(
                            1.0_f32,
                            if self.overlay_cfg.enabled { STATUS_OK } else { BORDER_STRONG },
                        ))
                        .rounding(Rounding::same(8.0)),
                    )
                    .on_hover_text("Configurar Overlay FPS (MangoHud)")
                    .clicked()
                {
                    self.gaming_subtab = GamingSubTab::Overlay;
                }

                if ui
                    .add(
                        egui::Button::new(RichText::new("+ .exe").size(11.0).color(TEXT_PRIMARY))
                            .fill(Color32::from_rgba_unmultiplied(12, 16, 24, 210))
                            .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                            .rounding(Rounding::same(8.0)),
                    )
                    .on_hover_text("Adicionar jogo manualmente (.exe)")
                    .clicked()
                {
                    self.show_add_game_modal = true;
                }

                if ui
                    .add_enabled(
                        !scanning,
                        egui::Button::new(
                            RichText::new(if scanning { "..." } else { "↻" })
                                .size(12.5)
                                .color(TEXT_PRIMARY),
                        )
                        .fill(Color32::from_rgba_unmultiplied(12, 16, 24, 210))
                        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                        .rounding(Rounding::same(8.0)),
                    )
                    .on_hover_text("Reescanear jogos instalados")
                    .clicked()
                {
                    let (tx, rx) = mpsc::channel();
                    self.games_scan_rx = Some(rx);
                    std::thread::spawn(move || {
                        let _ = tx.send(scan_installed_games());
                    });
                }
            });
        });

        ui.add_space(12.0);

        // 2. MIDDLE SEARCH + STATUS PILL + PLATFORM FILTER PILLS BAR
        let boost_active = self.telemetry.controls.game_boost_enabled.load(Ordering::Relaxed);
        ui.horizontal(|ui| {
            egui::Frame::none()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::symmetric(10.0, 5.0))
                .show(ui, |ui| {
                    ui.set_width(280.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("🔍").size(12.0).color(TEXT_MUTED));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.game_search)
                                .frame(false)
                                .desired_width(248.0)
                                .hint_text(
                                    RichText::new("Buscar jogos ou recursos...").color(TEXT_MUTED),
                                ),
                        );
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 7.0;

                if filter_pill(ui, "★ Favoritos", self.gaming_only_favorites).clicked() {
                    self.gaming_only_favorites = !self.gaming_only_favorites;
                    if self.gaming_only_favorites {
                        self.game_filter = None;
                    }
                }

                if filter_pill(
                    ui,
                    "Xbox",
                    !self.gaming_only_favorites && self.game_filter == Some(GamePlatform::Xbox),
                )
                .clicked()
                {
                    self.gaming_only_favorites = false;
                    self.game_filter = Some(GamePlatform::Xbox);
                }

                if filter_pill(
                    ui,
                    "Epic Games",
                    !self.gaming_only_favorites && self.game_filter == Some(GamePlatform::Epic),
                )
                .clicked()
                {
                    self.gaming_only_favorites = false;
                    self.game_filter = Some(GamePlatform::Epic);
                }

                if filter_pill(
                    ui,
                    "Steam",
                    !self.gaming_only_favorites && self.game_filter == Some(GamePlatform::Steam),
                )
                .clicked()
                {
                    self.gaming_only_favorites = false;
                    self.game_filter = Some(GamePlatform::Steam);
                }

                if filter_pill(
                    ui,
                    "⊞ Todos",
                    !self.gaming_only_favorites && self.game_filter.is_none(),
                )
                .clicked()
                {
                    self.gaming_only_favorites = false;
                    self.game_filter = None;
                }

                ui.add_space(6.0);

                egui::Frame::none()
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(10.0, 5.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let dot_col = if boost_active || !self.games.is_empty() {
                                STATUS_OK
                            } else {
                                STATUS_WARN
                            };
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                            ui.painter().circle_filled(dr.center(), 3.5, dot_col);
                            ui.label(
                                RichText::new("Desempenho:")
                                    .size(11.2)
                                    .color(TEXT_SECONDARY),
                            );
                            ui.label(
                                RichText::new(if boost_active { "TURBO" } else { "OTIMIZADO" })
                                    .size(11.2)
                                    .strong()
                                    .color(STATUS_OK),
                            );
                        });
                    });
            });
        });

        ui.add_space(14.0);

        // 3. FILTERED GAME CARDS GRID (EXACT MOCKUP CARD ANATOMY)
        let q = self.game_search.trim().to_lowercase();
        let filtered: Vec<DetectedGame> = self
            .games
            .iter()
            .filter(|g| {
                if self.gaming_only_favorites && !self.gaming_favorites.contains(&g.id) {
                    return false;
                }
                if let Some(plat) = self.game_filter {
                    if g.platform != plat {
                        return false;
                    }
                }
                if !q.is_empty() {
                    let hay = format!("{} {}", g.title, g.platform.label()).to_lowercase();
                    if !hay.contains(&q) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();

        if filtered.is_empty() {
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(if self.games.is_empty() {
                            if scanning {
                                "Escaneando pastas Steam, Epic, Xbox, Riot, GOG e Ubisoft..."
                            } else {
                                "Nenhum jogo detectado automaticamente."
                            }
                        } else if self.gaming_only_favorites {
                            "Nenhum jogo marcado nos Favoritos ainda (clique na estrela ★ de um card)."
                        } else {
                            "Nenhum jogo encontrado para este filtro."
                        })
                        .size(14.0)
                        .color(TEXT_SECONDARY),
                    );
                    ui.add_space(10.0);
                    if subtle_button(ui, "+ Adicionar jogo (.exe)").clicked() {
                        self.show_add_game_modal = true;
                    }
                    ui.add_space(18.0);
                });
            });
        } else {
            let mut launch_target: Option<DetectedGame> = None;
            let mut toggle_fav: Option<String> = None;
            let mut open_folder_target: Option<String> = None;

            ScrollArea::vertical()
                .id_salt("gaming_mockup_grid")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail_w = ui.available_width().max(320.0);
                    let gap = 12.0_f32;
                    let cols = ((avail_w + gap) / 172.0).floor().clamp(2.0, 8.0) as usize;
                    let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                    let poster_h = (card_w * 1.16).clamp(164.0, 214.0);
                    let footer_h = 84.0_f32;
                    let card_h = poster_h + footer_h + 16.0;

                    for row in filtered.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for g in row {
                                let (card_rect, card_resp) = ui.allocate_exact_size(
                                    Vec2::new(card_w, card_h),
                                    Sense::click(),
                                );
                                let hovered = card_resp.hovered();
                                let is_fav = self.gaming_favorites.contains(&g.id);

                                if ui.is_rect_visible(card_rect) {
                                    let border_col = if hovered {
                                        ACCENT_PRIMARY
                                    } else {
                                        BORDER_HAIRLINE
                                    };
                                    ui.painter().rect(
                                        card_rect,
                                        Rounding::same(12.0),
                                        BG_SURFACE,
                                        Stroke::new(1.0_f32, border_col),
                                    );

                                    let poster_rect = Rect::from_min_size(
                                        Pos2::new(card_rect.left() + 8.0, card_rect.top() + 8.0),
                                        Vec2::new(card_w - 16.0, poster_h),
                                    );
                                    let (pr, pg, pb) = g.platform.color_rgb();
                                    let plat_col = Color32::from_rgb(pr, pg, pb);
                                    let tex = self.cover_textures.get(&g.id).and_then(|o| o.as_ref());
                                    paint_card_poster(ui.painter(), poster_rect, g, tex, plat_col);

                                    paint_platform_badge(
                                        ui.painter(),
                                        Pos2::new(poster_rect.right() - 16.0, poster_rect.top() + 16.0),
                                        g.platform,
                                    );

                                    let title_top = poster_rect.bottom() + 9.0;
                                    let upper_title = truncate_str(&g.title.to_uppercase(), 20);
                                    ui.painter().text(
                                        Pos2::new(card_rect.left() + 10.0, title_top),
                                        Align2::LEFT_TOP,
                                        upper_title,
                                        FontId::proportional(11.6),
                                        TEXT_PRIMARY,
                                    );

                                    let sub = if g.size_bytes > 0 {
                                        format_game_size(g.size_bytes)
                                    } else {
                                        g.platform.label().to_string()
                                    };
                                    ui.painter().text(
                                        Pos2::new(card_rect.left() + 10.0, title_top + 17.0),
                                        Align2::LEFT_TOP,
                                        sub,
                                        FontId::proportional(10.2),
                                        TEXT_MUTED,
                                    );
                                }

                                if is_fav || hovered {
                                    let star_rect = Rect::from_min_size(
                                        Pos2::new(card_rect.left() + 13.0, card_rect.top() + 13.0),
                                        Vec2::splat(22.0),
                                    );
                                    let star_resp = ui.interact(
                                        star_rect,
                                        ui.id().with(("fav", &g.id)),
                                        Sense::click(),
                                    );
                                    ui.painter().circle_filled(
                                        star_rect.center(),
                                        10.5,
                                        Color32::from_rgba_unmultiplied(10, 12, 18, 200),
                                    );
                                    ui.painter().text(
                                        star_rect.center(),
                                        Align2::CENTER_CENTER,
                                        "★",
                                        FontId::proportional(12.0),
                                        if is_fav { STATUS_WARN } else { TEXT_SECONDARY },
                                    );
                                    if star_resp.clicked() {
                                        toggle_fav = Some(g.id.clone());
                                    }
                                }

                                let play_w = 68.0_f32;
                                let play_h = 24.0_f32;
                                let play_rect = Rect::from_min_size(
                                    Pos2::new(
                                        card_rect.right() - 10.0 - play_w,
                                        card_rect.bottom() - 10.0 - play_h,
                                    ),
                                    Vec2::new(play_w, play_h),
                                );
                                let play_resp = ui.interact(
                                    play_rect,
                                    ui.id().with(("play", &g.id)),
                                    Sense::click(),
                                );
                                let play_bg = if play_resp.hovered() {
                                    Color32::from_rgb(72, 232, 180)
                                } else {
                                    STATUS_OK
                                };
                                ui.painter().rect_filled(play_rect, Rounding::same(6.0), play_bg);
                                ui.painter().text(
                                    play_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "▶ Jogar",
                                    FontId::proportional(11.2),
                                    Color32::from_rgb(9, 12, 16),
                                );

                                if play_resp.clicked() {
                                    launch_target = Some(g.clone());
                                } else if card_resp.double_clicked() {
                                    launch_target = Some(g.clone());
                                } else if card_resp.secondary_clicked() && !g.install_dir.is_empty() {
                                    open_folder_target = Some(g.install_dir.clone());
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                });

            if let Some(id) = toggle_fav {
                if !self.gaming_favorites.remove(&id) {
                    self.gaming_favorites.insert(id);
                }
            }
            if let Some(dir) = open_folder_target {
                open_install_folder(&dir);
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
            if subtle_button(ui, "← Voltar à Biblioteca").clicked() {
                self.gaming_subtab = GamingSubTab::Library;
            }
            ui.add_space(8.0);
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

fn filter_pill(ui: &mut Ui, label: &str, active: bool) -> egui::Response {
    let fill = if active { ACCENT_PRIMARY } else { BG_SURFACE };
    let stroke = if active { ACCENT_PRIMARY_HOVER } else { BORDER_HAIRLINE };
    let text_col = if active { Color32::WHITE } else { TEXT_SECONDARY };
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).strong().color(text_col))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(0.0, 29.0)),
    )
}

fn paint_hero_emerald_wave(painter: &egui::Painter, rect: Rect, history: &VecDeque<f32>) {
    let samples: Vec<f32> = if history.len() >= 6 {
        let mut vals: Vec<f32> = history.iter().copied().filter(|v| v.is_finite()).collect();
        if vals.len() >= 6 {
            let mut sorted = vals.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let med = sorted[sorted.len() / 2].max(1.0);
            let min_ms = (med * 0.65).max(0.0);
            let max_ms = (med * 1.45).max(min_ms + 6.0);
            let span = (max_ms - min_ms).max(1.0);
            vals.drain(..)
                .map(|ms| ((ms - min_ms) / span).clamp(0.12, 0.92))
                .collect()
        } else {
            vec![0.42, 0.45, 0.38, 0.56, 0.44, 0.49, 0.41, 0.48, 0.43, 0.46]
        }
    } else {
        vec![0.42, 0.45, 0.38, 0.58, 0.44, 0.50, 0.40, 0.49, 0.43, 0.46, 0.42, 0.47]
    };

    let n = samples.len();
    let pts: Vec<Pos2> = samples
        .iter()
        .enumerate()
        .map(|(i, &norm)| {
            let tx = i as f32 / (n - 1).max(1) as f32;
            let x = rect.left() + tx * rect.width();
            let y = rect.bottom() - norm * rect.height();
            Pos2::new(x, y)
        })
        .collect();

    // Soft emerald vertical area glow underneath the wave
    for w in pts.windows(2) {
        let mid_x = (w[0].x + w[1].x) * 0.5;
        let top_y = (w[0].y + w[1].y) * 0.5;
        let seg_w = (w[1].x - w[0].x).abs() + 1.0;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(mid_x - seg_w * 0.5, top_y),
                Pos2::new(mid_x + seg_w * 0.5, rect.bottom()),
            ),
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(45, 212, 160, 26),
        );
    }

    // Soft outer glow + crisp emerald wave stroke
    painter.add(egui::Shape::line(
        pts.clone(),
        Stroke::new(4.0_f32, Color32::from_rgba_unmultiplied(45, 212, 160, 48)),
    ));
    painter.add(egui::Shape::line(pts, Stroke::new(1.8_f32, STATUS_OK)));
}

fn paint_platform_badge(painter: &egui::Painter, center: Pos2, platform: GamePlatform) {
    let (bg, fg, glyph) = match platform {
        GamePlatform::Steam => (Color32::from_rgb(20, 32, 56), Color32::WHITE, "S"),
        GamePlatform::Xbox => (Color32::from_rgb(16, 124, 16), Color32::WHITE, "X"),
        GamePlatform::Epic => (Color32::from_rgb(28, 31, 40), Color32::WHITE, "E"),
        GamePlatform::Riot => (Color32::from_rgb(210, 48, 60), Color32::WHITE, "R"),
        GamePlatform::Gog => (Color32::from_rgb(122, 62, 198), Color32::WHITE, "G"),
        GamePlatform::Ubisoft => (Color32::from_rgb(40, 108, 220), Color32::WHITE, "U"),
        GamePlatform::Custom => (Color32::from_rgb(36, 42, 58), STATUS_OK, "★"),
    };
    painter.circle(
        center,
        10.5,
        bg,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)),
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(10.5),
        fg,
    );
}

fn paint_card_poster(
    painter: &egui::Painter,
    rect: Rect,
    game: &DetectedGame,
    tex: Option<&egui::TextureHandle>,
    _plat_col: Color32,
) {
    painter.rect_filled(rect, Rounding::same(8.0), BG_INSET);

    if let Some(t) = tex {
        let [tw, th] = t.size();
        let uv = if tw > 0 && th > 0 {
            let tex_aspect = tw as f32 / th as f32;
            let rect_aspect = rect.width() / rect.height().max(1.0);
            if tex_aspect > rect_aspect {
                let u_span = rect_aspect / tex_aspect;
                let u_off = (1.0 - u_span) * 0.5;
                Rect::from_min_max(Pos2::new(u_off, 0.0), Pos2::new(1.0 - u_off, 1.0))
            } else {
                let v_span = tex_aspect / rect_aspect;
                let v_off = (1.0 - v_span) * 0.5;
                Rect::from_min_max(Pos2::new(0.0, v_off), Pos2::new(1.0, 1.0 - v_off))
            }
        } else {
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
        };
        painter.image(t.id(), rect, uv, Color32::WHITE);
    } else {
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
        let bh = rect.height() / bands as f32;
        for idx in 0..bands {
            let t = idx as f32 / (bands - 1) as f32;
            let r = (hue_pair.0.r() as f32 * (1.0 - t) + hue_pair.1.r() as f32 * t) as u8;
            let g = (hue_pair.0.g() as f32 * (1.0 - t) + hue_pair.1.g() as f32 * t) as u8;
            let b = (hue_pair.0.b() as f32 * (1.0 - t) + hue_pair.1.b() as f32 * t) as u8;
            let rnd = if idx == 0 {
                Rounding { nw: 8.0, ne: 8.0, sw: 0.0, se: 0.0 }
            } else if idx == bands - 1 {
                Rounding { nw: 0.0, ne: 0.0, sw: 8.0, se: 8.0 }
            } else {
                Rounding::ZERO
            };
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.left(), rect.top() + idx as f32 * bh),
                    Pos2::new(rect.right(), (rect.top() + (idx + 1) as f32 * bh + 0.5).min(rect.bottom())),
                ),
                rnd,
                Color32::from_rgb(r, g, b),
            );
        }

        let medallion = Pos2::new(rect.center().x, rect.center().y);
        painter.circle(
            medallion,
            24.0,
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
            FontId::proportional(20.0),
            TEXT_PRIMARY,
        );
    }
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
