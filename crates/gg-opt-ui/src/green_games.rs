use crate::icons::IconKind;
use crate::theme::{
    BG_CANVAS, BG_INSET, BG_SIDEBAR, BG_SURFACE, BG_SURFACE_ALT, BORDER_HAIRLINE, BORDER_STRONG,
    STATUS_DANGER, STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::{
    badge, card, card_accent, danger_button, hero_header, inset_box, sidebar_group_label,
    sidebar_nav_item, subtle_button,
};
use egui::{
    Align, Align2, Color32, ColorImage, FontId, Layout, Margin, Pos2, Rect, RichText, Rounding,
    Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};
use gg_opt_greengames::{
    covers_cache_dir, slugify_id, DownloadProgress, DownloadState, GreenGameEntry,
    GreenGamesService, GreenGamesSnapshot, InstalledGreenGame, SAMPLE_CATALOG_JSON,
};
use gg_opt_win32::game_scanner::{decode_cover_rgba, open_install_folder};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GreenGamesSubTab {
    Store,
    Downloads,
    Sources,
}

pub struct GreenGamesUiState {
    pub subtab: GreenGamesSubTab,
    pub selected_game_id: Option<String>,
    pub search: String,
    pub genre_filter: String,
    pub only_installed: bool,
    pub url_input: String,
    pub local_path_input: String,
    pub download_dir_input: String,
    pub inputs_seeded: bool,
    pub toast: Option<String>,
    pub cover_textures: HashMap<String, Option<TextureHandle>>,
    pub confirm_uninstall_id: Option<String>,
}

impl Default for GreenGamesUiState {
    fn default() -> Self {
        Self {
            subtab: GreenGamesSubTab::Store,
            selected_game_id: None,
            search: String::new(),
            genre_filter: "Todos".to_string(),
            only_installed: false,
            url_input: String::new(),
            local_path_input: String::new(),
            download_dir_input: String::new(),
            inputs_seeded: false,
            toast: None,
            cover_textures: HashMap::new(),
            confirm_uninstall_id: None,
        }
    }
}

impl GreenGamesUiState {
    fn seed_inputs_if_needed(&mut self, snap: &GreenGamesSnapshot) {
        if !self.inputs_seeded {
            self.url_input = snap.catalog_url.clone();
            self.local_path_input = snap.local_json_path.clone();
            self.download_dir_input = snap.download_dir.clone();
            self.inputs_seeded = true;
        }
    }

    fn ensure_covers(&mut self, ctx: &egui::Context, service: &GreenGamesService, games: &[GreenGameEntry]) {
        let mut decoded = 0usize;
        for g in games {
            if self.cover_textures.contains_key(&g.id) {
                continue;
            }
            if g.cover_url.trim().is_empty() {
                continue;
            }
            if service.ensure_cover_bytes(&g.id, &g.cover_url).is_some() {
                let cache_path = covers_cache_dir().join(format!("{}.img", slugify_id(&g.id)));
                let path_str = cache_path.to_string_lossy();
                let tex = decode_cover_rgba(&path_str, 360, 500).map(|(w, h, rgba)| {
                    let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                    ctx.load_texture(format!("gg_green_{}", g.id), img, TextureOptions::LINEAR)
                });
                self.cover_textures.insert(g.id.clone(), tex);
                decoded += 1;
                if decoded >= 2 {
                    break;
                }
            }
        }
        if decoded > 0 {
            ctx.request_repaint();
        }
    }
}

pub fn render_green_games_workspace(
    ctx: &egui::Context,
    service: &GreenGamesService,
    state: &mut GreenGamesUiState,
) {
    let snap = service.snapshot();
    state.seed_inputs_if_needed(&snap);
    state.ensure_covers(ctx, service, &snap.games);

    let active_downloads = snap
        .downloads
        .values()
        .filter(|d| matches!(d.state, DownloadState::Downloading | DownloadState::FetchingMetadata | DownloadState::Paused))
        .count();
    let total_dl_bps: f64 = snap
        .downloads
        .values()
        .filter(|d| matches!(d.state, DownloadState::Downloading | DownloadState::FetchingMetadata))
        .map(|d| d.download_speed_bps)
        .sum();

    egui::SidePanel::left("gg_green_sidebar")
        .resizable(false)
        .exact_width(222.0)
        .frame(
            egui::Frame::none()
                .fill(BG_SIDEBAR)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .inner_margin(Margin::symmetric(12.0, 14.0)),
        )
        .show(ctx, |ui| {
            sidebar_group_label(ui, "GREEN GAMES");
            ui.add_space(6.0);

            let games_badge = snap.games.len().to_string();
            if sidebar_nav_item(
                ui,
                IconKind::Gamepad,
                "Loja & Catálogo",
                Some(&games_badge),
                state.subtab == GreenGamesSubTab::Store,
            )
            .clicked()
            {
                state.subtab = GreenGamesSubTab::Store;
            }
            ui.add_space(4.0);

            let dl_badge_str = active_downloads.to_string();
            let dl_badge = if active_downloads > 0 {
                Some(dl_badge_str.as_str())
            } else {
                None
            };
            if sidebar_nav_item(
                ui,
                IconKind::Bolt,
                "Downloads",
                dl_badge,
                state.subtab == GreenGamesSubTab::Downloads,
            )
            .clicked()
            {
                state.subtab = GreenGamesSubTab::Downloads;
            }
            ui.add_space(4.0);

            if sidebar_nav_item(
                ui,
                IconKind::Catalog,
                "Fonte JSON & Pasta",
                None,
                state.subtab == GreenGamesSubTab::Sources,
            )
            .clicked()
            {
                state.subtab = GreenGamesSubTab::Sources;
            }

            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                inset_box(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let dot_col = if active_downloads > 0 { STATUS_OK } else { TEXT_MUTED };
                        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 4.0, dot_col);
                        ui.label(
                            RichText::new("MOTOR BIT-TORRENT")
                                .size(10.0)
                                .strong()
                                .color(TEXT_SECONDARY),
                        );
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "{} jogos · {} instalados",
                            snap.games.len(),
                            snap.installed.len()
                        ))
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                    if active_downloads > 0 {
                        ui.label(
                            RichText::new(format!(
                                "↓ {} · {} ativo(s)",
                                format_speed(total_dl_bps),
                                active_downloads
                            ))
                            .size(11.5)
                            .strong()
                            .color(STATUS_OK),
                        );
                    }
                    ui.add_space(6.0);
                    if ui
                        .add_enabled(
                            !snap.syncing,
                            egui::Button::new(
                                RichText::new(if snap.syncing {
                                    "Sincronizando..."
                                } else {
                                    "Sincronizar Catálogo"
                                })
                                .size(11.5)
                                .color(TEXT_PRIMARY),
                            )
                            .fill(BG_SURFACE_ALT)
                            .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(ui.available_width(), 28.0)),
                        )
                        .clicked()
                    {
                        state.cover_textures.clear();
                        if !snap.catalog_url.trim().is_empty() {
                            service.sync_from_url(&snap.catalog_url);
                        } else if !snap.local_json_path.trim().is_empty() {
                            service.load_from_file(&snap.local_json_path);
                        } else {
                            service.sync_from_cloud();
                        }
                    }
                });
            });
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::none()
                .fill(BG_CANVAS)
                .inner_margin(Margin::symmetric(20.0, 16.0)),
        )
        .show(ctx, |ui| {
            let show_banners = |ui: &mut Ui, state: &mut GreenGamesUiState| {
                if let Some(ref msg) = state.toast.clone() {
                    inset_box(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(msg).size(12.0).color(STATUS_OK));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if subtle_button(ui, "Fechar").clicked() {
                                    state.toast = None;
                                }
                            });
                        });
                    });
                    ui.add_space(10.0);
                }

                if let Some(ref sync_msg) = snap.last_sync_status {
                    if state.subtab == GreenGamesSubTab::Sources || snap.syncing {
                        let is_err = sync_msg.starts_with("Falha") || sync_msg.starts_with("Erro");
                        inset_box(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new(sync_msg)
                                    .size(11.8)
                                    .color(if is_err { STATUS_DANGER } else { STATUS_OK }),
                            );
                        });
                        ui.add_space(10.0);
                    }
                }
            };

            if state.subtab == GreenGamesSubTab::Store {
                show_banners(ui, state);
                render_store_view(ctx, service, state, &snap, ui);
            } else {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        show_banners(ui, state);
                        match state.subtab {
                            GreenGamesSubTab::Store => {}
                            GreenGamesSubTab::Downloads => {
                                render_downloads_view(service, state, &snap, ui)
                            }
                            GreenGamesSubTab::Sources => {
                                render_sources_view(ctx, service, state, &snap, ui)
                            }
                        }
                    });
            }
        });
}

fn emerald_cta_button(ui: &mut Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .strong()
            .size(13.0)
            .color(Color32::from_rgb(9, 12, 16)),
    )
    .fill(STATUS_OK)
    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(80, 235, 185)))
    .rounding(Rounding::same(8.0));
    ui.add(btn)
}

fn render_store_view(
    _ctx: &egui::Context,
    service: &GreenGamesService,
    state: &mut GreenGamesUiState,
    snap: &GreenGamesSnapshot,
    ui: &mut Ui,
) {
    ui.horizontal(|ui| {
        hero_header(
            ui,
            IconKind::Gamepad,
            "Green Games",
            "Sua loja estilo Steam com download P2P Magnet nativo direto dentro do GG-OPT.",
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if subtle_button(ui, "Fonte JSON").clicked() {
                state.subtab = GreenGamesSubTab::Sources;
            }
            let btn = ui.add_enabled(
                !snap.syncing,
                egui::Button::new(
                    RichText::new(if snap.syncing { "Sincronizando..." } else { "Sincronizar" })
                        .size(12.2)
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_SURFACE_ALT)
                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                .rounding(Rounding::same(8.0)),
            );
            if btn.clicked() {
                state.cover_textures.clear();
                if !snap.catalog_url.trim().is_empty() {
                    service.sync_from_url(&snap.catalog_url);
                } else if !snap.local_json_path.trim().is_empty() {
                    service.load_from_file(&snap.local_json_path);
                } else {
                    service.sync_from_cloud();
                }
            }
        });
    });
    ui.add_space(12.0);

    if snap.games.is_empty() {
        card_accent(ui, STATUS_OK, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Nenhum catálogo carregado ainda")
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Conecte a URL HTTPS do seu arquivo JSON ou carregue um .json local com os magnets dos seus jogos para exibi-los aqui em estilo Steam.",
                    )
                    .size(12.8)
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !snap.syncing,
                            egui::Button::new(
                                RichText::new(if snap.syncing {
                                    "Sincronizando Cloud..."
                                } else {
                                    "Sincronizar Catálogo Padrão (Cloud)"
                                })
                                .strong()
                                .size(13.0)
                                .color(Color32::from_rgb(9, 12, 16)),
                            )
                            .fill(STATUS_OK)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(80, 235, 185)))
                            .rounding(Rounding::same(8.0)),
                        )
                        .clicked()
                    {
                        state.cover_textures.clear();
                        service.sync_from_cloud();
                    }
                    if subtle_button(ui, "Fonte JSON & Pasta").clicked() {
                        state.subtab = GreenGamesSubTab::Sources;
                    }
                    if subtle_button(ui, "Copiar Exemplo JSON").clicked() {
                        ui.ctx().copy_text(SAMPLE_CATALOG_JSON.to_string());
                        state.toast = Some("Exemplo de catálogo JSON copiado para a área de transferência.".to_string());
                    }
                });
            });
        });
        return;
    }

    // Search + Filter Toolbar
    ui.horizontal_wrapped(|ui| {
        ui.add_sized(
            Vec2::new(260.0, 30.0),
            egui::TextEdit::singleline(&mut state.search)
                .hint_text("Buscar jogo, gênero ou autor..."),
        );

        let mut distinct_genres = BTreeSet::new();
        for g in &snap.games {
            let trimmed = g.genre.trim();
            if !trimmed.is_empty() {
                distinct_genres.insert(trimmed.to_string());
            }
        }
        if distinct_genres.len() >= 2 {
            let mut pills = Vec::with_capacity(distinct_genres.len() + 1);
            pills.push("Todos".to_string());
            pills.extend(distinct_genres);
            for genre in pills {
                let active = state.genre_filter == genre;
                let text_col = if active {
                    Color32::from_rgb(9, 12, 16)
                } else {
                    TEXT_SECONDARY
                };
                let fill = if active { STATUS_OK } else { BG_SURFACE_ALT };
                if ui
                    .add(
                        egui::Button::new(RichText::new(&genre).size(11.5).strong().color(text_col))
                            .fill(fill)
                            .stroke(Stroke::new(
                                1.0_f32,
                                if active { STATUS_OK } else { BORDER_HAIRLINE },
                            ))
                            .rounding(Rounding::same(99.0)),
                    )
                    .clicked()
                {
                    state.genre_filter = genre;
                }
            }
        } else {
            state.genre_filter = "Todos".to_string();
        }

        let inst_fill = if state.only_installed {
            Color32::from_rgba_unmultiplied(STATUS_OK.r(), STATUS_OK.g(), STATUS_OK.b(), 34)
        } else {
            BG_SURFACE_ALT
        };
        if ui
            .add(
                egui::Button::new(
                    RichText::new("Só Instalados")
                        .size(11.5)
                        .color(if state.only_installed { STATUS_OK } else { TEXT_SECONDARY }),
                )
                .fill(inst_fill)
                .stroke(Stroke::new(
                    1.0_f32,
                    if state.only_installed { STATUS_OK } else { BORDER_HAIRLINE },
                ))
                .rounding(Rounding::same(99.0)),
            )
            .clicked()
        {
            state.only_installed = !state.only_installed;
        }
    });
    ui.add_space(12.0);

    let q = state.search.trim().to_ascii_lowercase();
    let filtered: Vec<&GreenGameEntry> = snap
        .games
        .iter()
        .filter(|g| {
            if state.only_installed && !snap.installed.contains_key(&g.id) {
                return false;
            }
            if state.genre_filter != "Todos" && g.genre != state.genre_filter {
                return false;
            }
            if !q.is_empty() {
                let hay = format!("{} {} {} {}", g.title, g.genre, g.author, g.description)
                    .to_ascii_lowercase();
                if !hay.contains(&q) {
                    return false;
                }
            }
            true
        })
        .collect();

    if filtered.is_empty() {
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("Nenhum jogo corresponde aos filtros atuais.")
                    .size(13.0)
                    .color(TEXT_MUTED),
            );
        });
        return;
    }

    let hero = state
        .selected_game_id
        .as_ref()
        .and_then(|id| filtered.iter().copied().find(|g| &g.id == id))
        .unwrap_or_else(|| filtered[0]);

    render_hero_stage(ui, service, state, hero, &snap.installed, &snap.downloads);
    ui.add_space(16.0);

    // Responsive Steam Poster Grid
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("CATÁLOGO ({})", filtered.len()))
                .size(11.0)
                .strong()
                .color(TEXT_MUTED),
        );
    });
    ui.add_space(8.0);

    let avail_w = ui.available_width().max(220.0);
    let gap = 14.0_f32;
    let card_w = 192.0_f32;
    let cols = (((avail_w + gap) / (card_w + gap)).floor() as usize).max(1);
    let card_h = 264.0_f32;
    let total_rows = filtered.len().div_ceil(cols);

    let mut clicked_select: Option<String> = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = gap;
        egui::ScrollArea::vertical()
            .id_salt("gg_green_grid")
            .auto_shrink([false, false])
            .show_rows(ui, card_h, total_rows, |ui, row_range| {
                for row_idx in row_range {
                    let start = row_idx * cols;
                    let end = (start + cols).min(filtered.len());
                    let chunk = &filtered[start..end];
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for game in chunk {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                            let selected = state.selected_game_id.as_deref()
                                == Some(game.id.as_str())
                                || (state.selected_game_id.is_none() && game.id == hero.id);
                            let hovered = resp.hovered();

                            if ui.is_rect_visible(rect) {
                                let border_col = if selected || hovered {
                                    STATUS_OK
                                } else {
                                    BORDER_HAIRLINE
                                };
                                let stroke_w = if selected { 2.0_f32 } else { 1.0_f32 };
                                ui.painter().rect(
                                    rect,
                                    Rounding::same(12.0),
                                    BG_SURFACE,
                                    Stroke::new(stroke_w, border_col),
                                );

                                let tex =
                                    state.cover_textures.get(&game.id).and_then(|o| o.as_ref());
                                paint_green_poster(ui.painter(), rect, game, tex);

                                // Top status pill
                                let inst = snap.installed.get(&game.id);
                                let dl = snap.downloads.get(&game.id);
                                let (pill_text, pill_col) = status_badge_info(inst, dl);
                                let p_rect = Rect::from_min_size(
                                    Pos2::new(rect.left() + 8.0, rect.top() + 8.0),
                                    Vec2::new(92.0, 20.0),
                                );
                                ui.painter().rect_filled(
                                    p_rect,
                                    Rounding::same(99.0),
                                    Color32::from_rgba_unmultiplied(9, 12, 16, 222),
                                );
                                ui.painter().text(
                                    p_rect.center(),
                                    Align2::CENTER_CENTER,
                                    pill_text,
                                    FontId::monospace(9.0),
                                    pill_col,
                                );

                                // Bottom gradient scrim
                                let bands = 6usize;
                                let scrim_top = rect.bottom() - rect.height() * 0.42;
                                let bh = (rect.bottom() - scrim_top) / bands as f32;
                                for b in 0..bands {
                                    let alpha = ((b + 1) as f32 / bands as f32 * 235.0) as u8;
                                    let y0 = scrim_top + b as f32 * bh;
                                    let y1 = (y0 + bh + 1.0).min(rect.bottom() - 1.0);
                                    let rnd = if b == bands - 1 {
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
                                            Pos2::new(rect.left() + 1.0, y0),
                                            Pos2::new(rect.right() - 1.0, y1),
                                        ),
                                        rnd,
                                        Color32::from_rgba_unmultiplied(8, 10, 15, alpha),
                                    );
                                }

                                ui.painter().text(
                                    Pos2::new(rect.left() + 11.0, rect.bottom() - 38.0),
                                    Align2::LEFT_TOP,
                                    truncate_str(&game.title, 20),
                                    FontId::proportional(13.5),
                                    TEXT_PRIMARY,
                                );
                                let sub_tag = if !game.author.is_empty() {
                                    game.author.as_str()
                                } else {
                                    game.genre.as_str()
                                };
                                let meta = if game.size.is_empty() {
                                    sub_tag.to_string()
                                } else {
                                    format!("{} · {}", game.size, sub_tag)
                                };
                                ui.painter().text(
                                    Pos2::new(rect.left() + 11.0, rect.bottom() - 20.0),
                                    Align2::LEFT_TOP,
                                    truncate_str(&meta, 24),
                                    FontId::proportional(10.5),
                                    TEXT_SECONDARY,
                                );
                            }

                            if resp.clicked() {
                                clicked_select = Some(game.id.clone());
                                state.confirm_uninstall_id = None;
                            }
                        }
                    });
                }
            });
    });

    if let Some(id) = clicked_select {
        state.selected_game_id = Some(id);
    }
}

fn render_hero_stage(
    ui: &mut Ui,
    service: &GreenGamesService,
    state: &mut GreenGamesUiState,
    game: &GreenGameEntry,
    installed: &HashMap<String, InstalledGreenGame>,
    downloads: &HashMap<String, DownloadProgress>,
) {
    let inst = installed.get(&game.id);
    let dl = downloads.get(&game.id);

    card_accent(ui, STATUS_OK, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            let poster_size = Vec2::new(132.0, 184.0);
            let (p_rect, _) = ui.allocate_exact_size(poster_size, Sense::hover());
            if ui.is_rect_visible(p_rect) {
                ui.painter().rect(
                    p_rect,
                    Rounding::same(12.0),
                    BG_SURFACE_ALT,
                    Stroke::new(1.0_f32, BORDER_STRONG),
                );
                let tex = state.cover_textures.get(&game.id).and_then(|o| o.as_ref());
                paint_green_poster(ui.painter(), p_rect, game, tex);
            }
            ui.add_space(14.0);

            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    let (st_label, st_col) = status_badge_info(inst, dl);
                    badge(ui, &st_label, st_col);
                    badge(ui, &game.genre, TEXT_SECONDARY);
                    if !game.size.is_empty() {
                        badge(ui, &game.size, TEXT_SECONDARY);
                    }
                    if !game.version.is_empty() {
                        badge(ui, &format!("v{}", game.version), TEXT_MUTED);
                    }
                    if !game.author.is_empty() {
                        badge(ui, &game.author, TEXT_MUTED);
                    }
                    if let Some(date_fmt) = format_upload_date(&game.upload_date) {
                        badge(ui, &date_fmt, TEXT_MUTED);
                    }
                });

                ui.add_space(6.0);
                ui.label(
                    RichText::new(&game.title)
                        .size(24.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                if !game.description.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&game.description)
                            .size(12.8)
                            .color(TEXT_SECONDARY),
                    );
                }

                if let Some(prog) = dl {
                    match &prog.state {
                        DownloadState::Downloading
                        | DownloadState::FetchingMetadata
                        | DownloadState::Paused => {
                            ui.add_space(10.0);
                            draw_progress_strip(ui, prog);
                        }
                        DownloadState::Error(err) => {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("Erro no torrent: {err}"))
                                    .size(12.0)
                                    .color(STATUS_DANGER),
                            );
                        }
                        _ => {}
                    }
                }

                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if inst.is_some() {
                        if emerald_cta_button(ui, "▶ JOGAR").clicked() {
                            if let Err(e) = service.launch_installed(&game.id) {
                                state.toast = Some(e);
                            }
                        }
                        if subtle_button(ui, "Abrir Pasta").clicked() {
                            service.open_game_folder(&game.id);
                        }
                        if state.confirm_uninstall_id.as_deref() == Some(game.id.as_str()) {
                            if danger_button(ui, "Confirmar Desinstalar").clicked() {
                                service.uninstall_game(&game.id);
                                state.confirm_uninstall_id = None;
                            }
                            if subtle_button(ui, "Manter").clicked() {
                                state.confirm_uninstall_id = None;
                            }
                        } else if danger_button(ui, "Desinstalar").clicked() {
                            state.confirm_uninstall_id = Some(game.id.clone());
                        }
                    } else if let Some(prog) = dl {
                        match &prog.state {
                            DownloadState::Downloading | DownloadState::FetchingMetadata => {
                                if subtle_button(ui, "Pausar").clicked() {
                                    service.pause_download(&game.id);
                                }
                                if danger_button(ui, "Cancelar").clicked() {
                                    service.cancel_download(&game.id, true);
                                }
                                if subtle_button(ui, "Abrir Pasta").clicked() {
                                    service.open_game_folder(&game.id);
                                }
                            }
                            DownloadState::Paused => {
                                if emerald_cta_button(ui, "Retomar Download").clicked() {
                                    service.resume_download(&game.id);
                                }
                                if danger_button(ui, "Cancelar").clicked() {
                                    service.cancel_download(&game.id, true);
                                }
                            }
                            _ => {
                                if emerald_cta_button(ui, "⬇ BAIXAR AGORA").clicked() {
                                    service.start_download(&game.id);
                                }
                            }
                        }
                    } else if emerald_cta_button(ui, "⬇ BAIXAR AGORA").clicked() {
                        service.start_download(&game.id);
                    }
                });
            });
        });
    });
}

fn render_downloads_view(
    service: &GreenGamesService,
    state: &mut GreenGamesUiState,
    snap: &GreenGamesSnapshot,
    ui: &mut Ui,
) {
    hero_header(
        ui,
        IconKind::Bolt,
        "Gerenciador de Downloads",
        "Torrents ativos, pausados e jogos prontos para iniciar via BitTorrent embutido.",
    );
    ui.add_space(12.0);

    let mut list: Vec<&DownloadProgress> = snap.downloads.values().collect();
    list.sort_by(|a, b| a.title.cmp(&b.title));

    if list.is_empty() {
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("Nenhum download iniciado nesta sessão.")
                    .size(13.0)
                    .color(TEXT_MUTED),
            );
            ui.add_space(8.0);
            if emerald_cta_button(ui, "Ir para Loja & Catálogo").clicked() {
                state.subtab = GreenGamesSubTab::Store;
            }
        });
        return;
    }

    for dl in list {
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(&dl.title)
                            .size(15.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(&dl.output_dir)
                            .size(11.0)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match &dl.state {
                        DownloadState::Completed => {
                            if emerald_cta_button(ui, "▶ Jogar").clicked() {
                                if let Err(e) = service.launch_installed(&dl.game_id) {
                                    state.toast = Some(e);
                                }
                            }
                            if subtle_button(ui, "Pasta").clicked() {
                                service.open_game_folder(&dl.game_id);
                            }
                        }
                        DownloadState::Downloading | DownloadState::FetchingMetadata => {
                            if danger_button(ui, "Cancelar").clicked() {
                                service.cancel_download(&dl.game_id, true);
                            }
                            if subtle_button(ui, "Pausar").clicked() {
                                service.pause_download(&dl.game_id);
                            }
                        }
                        DownloadState::Paused => {
                            if danger_button(ui, "Cancelar").clicked() {
                                service.cancel_download(&dl.game_id, true);
                            }
                            if emerald_cta_button(ui, "Retomar").clicked() {
                                service.resume_download(&dl.game_id);
                            }
                        }
                        DownloadState::Error(_) | DownloadState::Idle => {
                            if emerald_cta_button(ui, "Tentar Novamente").clicked() {
                                service.start_download(&dl.game_id);
                            }
                        }
                    }
                });
            });
            ui.add_space(8.0);
            draw_progress_strip(ui, dl);
            if let DownloadState::Error(ref err) = dl.state {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(11.5).color(STATUS_DANGER));
            }
        });
        ui.add_space(10.0);
    }
}

fn render_sources_view(
    ctx: &egui::Context,
    service: &GreenGamesService,
    state: &mut GreenGamesUiState,
    snap: &GreenGamesSnapshot,
    ui: &mut Ui,
) {
    hero_header(
        ui,
        IconKind::Catalog,
        "Fonte JSON & Pasta de Jogos",
        "Conecte seu catálogo remoto (HTTPS) ou um JSON local, e escolha onde salvar os downloads.",
    );
    ui.add_space(12.0);

    card_accent(ui, STATUS_OK, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            RichText::new("Catálogo Padrão (Supabase Cloud Secret)")
                .size(14.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("A URL do catálogo fica oculta no servidor via secret GREEN_CATALOG_URL na Edge Function green-catalog — nunca aparece no código, no GitHub nem no .exe.")
                .size(12.0)
                .color(TEXT_SECONDARY),
        );
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !snap.syncing,
                    egui::Button::new(
                        RichText::new(if snap.syncing {
                            "Sincronizando Cloud..."
                        } else {
                            "Sincronizar Cloud"
                        })
                        .strong()
                        .size(12.5)
                        .color(Color32::from_rgb(9, 12, 16)),
                    )
                    .fill(STATUS_OK)
                    .rounding(Rounding::same(8.0)),
                )
                .clicked()
            {
                state.cover_textures.clear();
                service.sync_from_cloud();
            }
            if !snap.catalog_url.trim().is_empty() && subtle_button(ui, "Usar Catálogo Padrão").clicked() {
                state.url_input.clear();
                state.cover_textures.clear();
                service.use_cloud_default();
            }
        });
    });
    ui.add_space(12.0);

    card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            RichText::new("1. URL Personalizada (Opcional)")
                .size(14.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Cole a URL raw do seu JSON (GitHub Raw, Gist, Cloudflare R2, site próprio).")
                .size(12.0)
                .color(TEXT_MUTED),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new((ui.available_width() - 165.0).max(200.0), 30.0),
                egui::TextEdit::singleline(&mut state.url_input)
                    .hint_text("https://exemplo.com/green-games.json"),
            );
            if ui
                .add_enabled(
                    !snap.syncing && !state.url_input.trim().is_empty(),
                    egui::Button::new(
                        RichText::new("Sincronizar URL")
                            .strong()
                            .size(12.5)
                            .color(Color32::from_rgb(9, 12, 16)),
                    )
                    .fill(STATUS_OK)
                    .rounding(Rounding::same(8.0)),
                )
                .clicked()
            {
                state.cover_textures.clear();
                service.sync_from_url(&state.url_input);
            }
        });
    });
    ui.add_space(12.0);

    card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            RichText::new("2. Arquivo JSON Local")
                .size(14.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Informe o caminho de um arquivo .json salvo no seu PC.")
                .size(12.0)
                .color(TEXT_MUTED),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new((ui.available_width() - 165.0).max(200.0), 30.0),
                egui::TextEdit::singleline(&mut state.local_path_input)
                    .hint_text(r"C:\Users\Voce\Desktop\meus_jogos.json"),
            );
            if subtle_button(ui, "Carregar JSON Local").clicked() {
                state.cover_textures.clear();
                service.load_from_file(&state.local_path_input);
            }
        });
    });
    ui.add_space(12.0);

    card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            RichText::new("3. Pasta Padrão de Downloads")
                .size(14.5)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new((ui.available_width() - 235.0).max(180.0), 30.0),
                egui::TextEdit::singleline(&mut state.download_dir_input),
            );
            if emerald_cta_button(ui, "Salvar Pasta").clicked() {
                service.set_download_dir(&state.download_dir_input);
            }
            if subtle_button(ui, "Abrir").clicked() {
                open_install_folder(&snap.download_dir);
            }
        });
    });
    ui.add_space(12.0);

    card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Formato do Catálogo JSON")
                    .size(14.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if emerald_cta_button(ui, "Copiar Exemplo JSON").clicked() {
                    ctx.copy_text(SAMPLE_CATALOG_JSON.to_string());
                    state.toast =
                        Some("Modelo JSON copiado para a área de transferência.".to_string());
                }
            });
        });
        ui.add_space(8.0);
        inset_box(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(SAMPLE_CATALOG_JSON)
                    .size(11.5)
                    .monospace()
                    .color(TEXT_SECONDARY),
            );
        });
    });
}

fn draw_progress_strip(ui: &mut Ui, dl: &DownloadProgress) {
    let frac = (dl.progress_pct / 100.0).clamp(0.0, 1.0);
    let desired = Vec2::new(ui.available_width().max(120.0), 10.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, Rounding::same(99.0), BG_INSET);
        let fill_w = rect.width() * frac;
        if fill_w > 1.0 {
            let fill_col = match dl.state {
                DownloadState::Paused => STATUS_WARN,
                DownloadState::Error(_) => STATUS_DANGER,
                _ => STATUS_OK,
            };
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height())),
                Rounding::same(99.0),
                fill_col,
            );
        }
    }
    ui.add_space(4.0);
    let eta = match dl.eta_secs {
        Some(s) if s >= 3600 => format!("ETA {}h{}m", s / 3600, (s % 3600) / 60),
        Some(s) if s >= 60 => format!("ETA {}m{}s", s / 60, s % 60),
        Some(s) => format!("ETA {s}s"),
        None => "Calculando ETA".to_string(),
    };
    let state_txt = match dl.state {
        DownloadState::FetchingMetadata => "Buscando peers / metadata magnet...".to_string(),
        DownloadState::Downloading => format!(
            "{:.1}% · {} / {} · ↓ {} · ↑ {} · {} peer(s) · {}",
            dl.progress_pct,
            format_bytes(dl.progress_bytes),
            format_bytes(dl.total_bytes),
            format_speed(dl.download_speed_bps),
            format_speed(dl.upload_speed_bps),
            dl.peers_live,
            eta
        ),
        DownloadState::Paused => format!(
            "Pausado em {:.1}% ({} / {})",
            dl.progress_pct,
            format_bytes(dl.progress_bytes),
            format_bytes(dl.total_bytes)
        ),
        DownloadState::Completed => format!("Concluído · {}", format_bytes(dl.total_bytes)),
        DownloadState::Idle => "Pronto para iniciar".to_string(),
        DownloadState::Error(_) => "Falha no download".to_string(),
    };
    ui.label(
        RichText::new(state_txt)
            .size(11.5)
            .monospace()
            .color(TEXT_SECONDARY),
    );
}

fn status_badge_info(
    inst: Option<&InstalledGreenGame>,
    dl: Option<&DownloadProgress>,
) -> (String, Color32) {
    if inst.is_some() {
        return ("INSTALADO".to_string(), STATUS_OK);
    }
    if let Some(p) = dl {
        return match p.state {
            DownloadState::FetchingMetadata => ("CONECTANDO".to_string(), STATUS_WARN),
            DownloadState::Downloading => (format!("BAIXANDO {:.0}%", p.progress_pct), STATUS_OK),
            DownloadState::Paused => (format!("PAUSADO {:.0}%", p.progress_pct), STATUS_WARN),
            DownloadState::Completed => ("INSTALADO".to_string(), STATUS_OK),
            DownloadState::Error(_) => ("ERRO".to_string(), STATUS_DANGER),
            DownloadState::Idle => ("DISPONÍVEL".to_string(), TEXT_SECONDARY),
        };
    }
    ("DISPONÍVEL".to_string(), TEXT_SECONDARY)
}

fn paint_green_poster(
    painter: &egui::Painter,
    rect: Rect,
    game: &GreenGameEntry,
    tex: Option<&TextureHandle>,
) {
    if let Some(handle) = tex {
        let img_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 1.0, rect.top() + 1.0),
            Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0),
        );
        let [tw, th] = handle.size();
        let uv = if tw > 0 && th > 0 {
            let tex_aspect = tw as f32 / th as f32;
            let rect_aspect = img_rect.width() / img_rect.height().max(1.0);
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
        painter.image(handle.id(), img_rect, uv, Color32::WHITE);
    } else {
        let top_col = Color32::from_rgb(16, 62, 52);
        let bot_col = Color32::from_rgb(10, 16, 22);
        let bands = 6usize;
        let bh = (rect.height() - 2.0) / bands as f32;
        for idx in 0..bands {
            let t = idx as f32 / (bands - 1) as f32;
            let r = (top_col.r() as f32 * (1.0 - t) + bot_col.r() as f32 * t) as u8;
            let g = (top_col.g() as f32 * (1.0 - t) + bot_col.g() as f32 * t) as u8;
            let b = (top_col.b() as f32 * (1.0 - t) + bot_col.b() as f32 * t) as u8;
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
                    Pos2::new(
                        rect.right() - 1.0,
                        (rect.top() + 1.0 + (idx + 1) as f32 * bh + 0.5).min(rect.bottom() - 1.0),
                    ),
                ),
                rnd,
                Color32::from_rgb(r, g, b),
            );
        }

        let med = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.42);
        painter.circle(
            med,
            28.0,
            Color32::from_rgba_unmultiplied(45, 212, 160, 22),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(45, 212, 160, 80)),
        );
        let initials: String = game
            .title
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        painter.text(
            med,
            Align2::CENTER_CENTER,
            if initials.is_empty() {
                "GG".to_string()
            } else {
                initials
            },
            FontId::proportional(22.0),
            STATUS_OK,
        );
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 MB".to_string();
    }
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        format!("{gb:.2} GB")
    } else {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        format!("{mb:.1} MB")
    }
}

fn format_speed(bps: f64) -> String {
    if bps <= 0.0 {
        return "0 KB/s".to_string();
    }
    let mb = bps / (1024.0 * 1024.0);
    if mb >= 1.0 {
        format!("{mb:.2} MB/s")
    } else {
        format!("{:.0} KB/s", bps / 1024.0)
    }
}

fn format_upload_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() >= 10 {
        let bytes = trimmed.as_bytes();
        if bytes[4] == b'-' && bytes[7] == b'-' {
            let y = &trimmed[0..4];
            let m = &trimmed[5..7];
            let d = &trimmed[8..10];
            if y.chars().all(|c| c.is_ascii_digit())
                && m.chars().all(|c| c.is_ascii_digit())
                && d.chars().all(|c| c.is_ascii_digit())
            {
                return Some(format!("{d}/{m}/{y}"));
            }
        }
    }
    Some(trimmed.to_string())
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
