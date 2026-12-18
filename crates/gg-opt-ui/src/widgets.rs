use crate::icons::{draw_icon, IconKind};
use crate::theme::{
    ACCENT_PRIMARY, ACCENT_PRIMARY_HOVER, BG_CANVAS, BG_HOVER, BG_INSET, BG_SURFACE,
    BG_SURFACE_ALT, BG_TITLEBAR, BORDER_HAIRLINE, BORDER_STRONG, BORDER_TOP_SHEEN, STATUS_DANGER,
    STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{
    Align2, Color32, FontId, Margin, Pos2, Rect, Response, RichText, Rounding, Sense, Stroke, Ui,
    Vec2,
};
use gg_opt_win32::gpu_tuner::{FanControlMode, FanCurveConfig};

/// Elevated Cinema Obsidian card with soft velvet shadow and ultra-clean 14px corners.
pub fn card<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(14.0))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 6.0),
            blur: 18.0,
            spread: 0.0,
            color: Color32::from_black_alpha(105),
        })
        .inner_margin(Margin::same(16.0))
        .show(ui, add_contents)
        .inner
}

/// Elevated Cinema Obsidian card highlighted with a luminous accent border.
pub fn card_accent<R>(
    ui: &mut Ui,
    accent: Color32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let border = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 115);
    egui::Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(14.0))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 6.0),
            blur: 20.0,
            spread: 0.0,
            color: Color32::from_black_alpha(115),
        })
        .inner_margin(Margin::same(16.0))
        .show(ui, add_contents)
        .inner
}

/// Recessed pitch-dark container for Registry diffs, telemetry, and logs.
pub fn inset_box<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(12.0, 10.0))
        .show(ui, add_contents)
        .inner
}

/// Clean hero header with glowing rounded indigo icon pill, bold title, and muted subtitle.
/// Intentionally avoids full-width frame expansion so right-side controls/badges stay aligned.
pub fn hero_header(ui: &mut Ui, icon: IconKind, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        let icon_box = Vec2::splat(38.0);
        let (rect, _) = ui.allocate_exact_size(icon_box, Sense::hover());
        if ui.is_rect_visible(rect) {
            let fill = Color32::from_rgba_unmultiplied(
                ACCENT_PRIMARY.r(),
                ACCENT_PRIMARY.g(),
                ACCENT_PRIMARY.b(),
                30,
            );
            let stroke = Color32::from_rgba_unmultiplied(
                ACCENT_PRIMARY.r(),
                ACCENT_PRIMARY.g(),
                ACCENT_PRIMARY.b(),
                105,
            );
            ui.painter()
                .rect(rect, Rounding::same(10.0), fill, Stroke::new(1.0_f32, stroke));
            draw_icon(ui.painter(), rect.center(), 18.5, icon, ACCENT_PRIMARY);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new(title)
                    .size(21.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(RichText::new(subtitle).size(12.0).color(TEXT_MUTED));
        });
    });
}

/// Sidebar group label (clean muted uppercase).
pub fn sidebar_group_label(ui: &mut Ui, label: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(label).size(10.0).strong().color(TEXT_MUTED));
}

/// Sleek 38px Cinema sidebar item with luminous crimson bar and pill badge.
pub fn sidebar_nav_item(
    ui: &mut Ui,
    icon: IconKind,
    label: &str,
    badge_text: Option<&str>,
    active: bool,
) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if active {
            Color32::from_rgba_unmultiplied(
                ACCENT_PRIMARY.r(),
                ACCENT_PRIMARY.g(),
                ACCENT_PRIMARY.b(),
                36,
            )
        } else if hovered {
            BG_HOVER
        } else {
            Color32::TRANSPARENT
        };

        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, Rounding::same(10.0), bg);
        }

        if active {
            let bar = Rect::from_min_size(
                Pos2::new(rect.left() + 2.0, rect.top() + 8.0),
                Vec2::new(3.5, rect.height() - 16.0),
            );
            ui.painter()
                .rect_filled(bar, Rounding::same(2.0), ACCENT_PRIMARY);
        }

        let icon_col = if active {
            ACCENT_PRIMARY_HOVER
        } else if hovered {
            TEXT_PRIMARY
        } else {
            TEXT_MUTED
        };
        let text_col = if active || hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };

        draw_icon(
            ui.painter(),
            Pos2::new(rect.left() + 19.0, rect.center().y),
            15.0,
            icon,
            icon_col,
        );

        let (label_max_x, badge_layout) = if let Some(btxt) = badge_text {
            let b_galley = ui.painter().layout_no_wrap(
                btxt.to_string(),
                FontId::proportional(10.5),
                if active { TEXT_PRIMARY } else { TEXT_MUTED },
            );
            let pill_w = (b_galley.size().x + 12.0).max(24.0);
            let pill_rect = Rect::from_min_max(
                Pos2::new(rect.right() - 8.0 - pill_w, rect.center().y - 9.5),
                Pos2::new(rect.right() - 8.0, rect.center().y + 9.5),
            );
            (pill_rect.left() - 6.0, Some((pill_rect, b_galley)))
        } else {
            (rect.right() - 8.0, None)
        };

        let label_clip = Rect::from_min_max(
            Pos2::new(rect.left() + 34.0, rect.top()),
            Pos2::new(label_max_x.max(rect.left() + 40.0), rect.bottom()),
        );
        ui.painter().with_clip_rect(label_clip).text(
            Pos2::new(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.2),
            text_col,
        );

        if let Some((pill_rect, b_galley)) = badge_layout {
            ui.painter().rect_filled(
                pill_rect,
                Rounding::same(99.0),
                if active {
                    Color32::from_rgba_unmultiplied(
                        ACCENT_PRIMARY.r(),
                        ACCENT_PRIMARY.g(),
                        ACCENT_PRIMARY.b(),
                        80,
                    )
                } else {
                    BG_SURFACE_ALT
                },
            );
            let b_pos = Pos2::new(
                pill_rect.center().x - b_galley.size().x * 0.5,
                pill_rect.center().y - b_galley.size().y * 0.5,
            );
            ui.painter().galley(b_pos, b_galley, TEXT_PRIMARY);
        }
    }

    response
}

/// Primary Netflix Crimson CTA button.
pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let btn = egui::Button::new(RichText::new(label).strong().size(13.0).color(Color32::WHITE))
        .fill(ACCENT_PRIMARY)
        .stroke(Stroke::new(1.0_f32, ACCENT_PRIMARY_HOVER))
        .rounding(Rounding::same(8.0));
    ui.add(btn)
}

/// Destructive tinted Crimson Coral button.
pub fn danger_button(ui: &mut Ui, label: &str) -> Response {
    let fill = Color32::from_rgba_unmultiplied(STATUS_DANGER.r(), STATUS_DANGER.g(), STATUS_DANGER.b(), 34);
    let stroke = Color32::from_rgba_unmultiplied(STATUS_DANGER.r(), STATUS_DANGER.g(), STATUS_DANGER.b(), 125);
    let btn = egui::Button::new(RichText::new(label).strong().size(12.5).color(STATUS_DANGER))
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(Rounding::same(8.0));
    ui.add(btn)
}

/// Netflix-style frosted translucent secondary button.
pub fn subtle_button(ui: &mut Ui, label: &str) -> Response {
    let btn = egui::Button::new(RichText::new(label).size(12.2).color(TEXT_PRIMARY))
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
        .rounding(Rounding::same(8.0));
    ui.add(btn)
}

/// Refined 40x22 Crimson/Obsidian animated pill toggle switch.
pub fn pill_toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let desired_size = Vec2::new(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let radius = rect.height() * 0.5;
        let bg = if *on {
            ACCENT_PRIMARY
        } else {
            Color32::from_rgb(40, 40, 48)
        };
        let border = if response.hovered() {
            BORDER_STRONG
        } else if *on {
            ACCENT_PRIMARY_HOVER
        } else {
            BORDER_HAIRLINE
        };
        ui.painter()
            .rect(rect, Rounding::same(radius), bg, Stroke::new(1.0_f32, border));

        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        ui.painter().circle_filled(
            Pos2::new(circle_x, rect.center().y),
            radius - 3.2,
            if *on { Color32::WHITE } else { TEXT_SECONDARY },
        );
    }

    response
}

/// Crisp non-wrapping translucent status pill badge.
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 24);
    let stroke = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80);
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::symmetric(8.0, 2.5))
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.label(RichText::new(text).size(10.5).strong().color(color));
        });
}

/// Recessed segmented control bar for tabs and filters.
pub fn segmented_bar<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    egui::Frame::none()
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (val, label) in options {
                    let active = *current == *val;
                    let btn = egui::Button::new(
                        RichText::new(*label)
                            .size(12.2)
                            .strong()
                            .color(if active { Color32::WHITE } else { TEXT_MUTED }),
                    )
                    .fill(if active {
                        Color32::from_rgba_unmultiplied(
                            ACCENT_PRIMARY.r(),
                            ACCENT_PRIMARY.g(),
                            ACCENT_PRIMARY.b(),
                            42,
                        )
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(if active {
                        Stroke::new(1.0_f32, ACCENT_PRIMARY)
                    } else {
                        Stroke::NONE
                    })
                    .rounding(Rounding::same(8.0));
                    if ui.add(btn).clicked() && !active {
                        *current = *val;
                        changed = true;
                    }
                }
            });
        });
    changed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitlebarUpdateVisual {
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable,
    Error,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TitlebarActions {
    pub close_clicked: bool,
    pub update_clicked: bool,
}

/// Steam-style frameless titlebar with clean top mode switcher (`OTIMIZAÇÃO` | `GAMING` | `SPEAKE`)
/// and right-aligned GitHub update checker + window controls.
pub fn steam_mode_titlebar(
    ctx: &egui::Context,
    active_idx: &mut usize,
    modes: &[&str],
    update_visual: TitlebarUpdateVisual,
    update_tooltip: &str,
) -> TitlebarActions {
    let mut actions = TitlebarActions::default();
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

    egui::TopBottomPanel::top("custom_titlebar")
        .exact_height(52.0)
        .frame(
            egui::Frame::none()
                .fill(BG_TITLEBAR)
                .inner_margin(Margin::symmetric(18.0, 0.0)),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect().expand2(Vec2::new(18.0, 0.0));
            ui.painter().line_segment(
                [panel_rect.left_top(), panel_rect.right_top()],
                Stroke::new(2.0_f32, BORDER_TOP_SHEEN),
            );
            ui.painter().line_segment(
                [panel_rect.left_bottom(), panel_rect.right_bottom()],
                Stroke::new(1.0_f32, BORDER_HAIRLINE),
            );

            ui.horizontal_centered(|ui| {
                // Brand emblem + GG-OPT (Cinema Obsidian Netflix mark)
                let emblem_size = Vec2::splat(28.0);
                let (emblem_rect, _) = ui.allocate_exact_size(emblem_size, Sense::hover());
                if ui.is_rect_visible(emblem_rect) {
                    ui.painter().rect(
                        emblem_rect,
                        Rounding::same(7.0),
                        ACCENT_PRIMARY,
                        Stroke::new(1.0_f32, ACCENT_PRIMARY_HOVER),
                    );
                    draw_icon(
                        ui.painter(),
                        emblem_rect.center(),
                        15.0_f32,
                        IconKind::Bolt,
                        Color32::WHITE,
                    );
                }
                ui.label(
                    RichText::new("GG-OPT")
                        .size(15.5)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.add_space(16.0);

                // Netflix-style cinema top tabs (OTIMIZAÇÃO | GAMING | SPEAKE)
                for (i, label) in modes.iter().enumerate() {
                    let active = *active_idx == i;
                    let w = (label.len() as f32 * 8.6_f32 + 30.0_f32).max(114.0_f32);
                    let (tab_rect, tab_resp) =
                        ui.allocate_exact_size(Vec2::new(w, 48.0), Sense::click());
                    if ui.is_rect_visible(tab_rect) {
                        if tab_resp.hovered() && !active {
                            ui.painter().rect_filled(
                                tab_rect.shrink2(Vec2::new(2.0_f32, 8.0_f32)),
                                Rounding::same(8.0),
                                BG_HOVER,
                            );
                        }
                        let col = if active {
                            Color32::WHITE
                        } else if tab_resp.hovered() {
                            TEXT_PRIMARY
                        } else {
                            TEXT_MUTED
                        };
                        ui.painter().text(
                            tab_rect.center(),
                            Align2::CENTER_CENTER,
                            *label,
                            FontId::proportional(13.5),
                            col,
                        );
                        if active {
                            let bar = Rect::from_min_max(
                                Pos2::new(tab_rect.left() + 12.0_f32, tab_rect.bottom() - 3.0_f32),
                                Pos2::new(tab_rect.right() - 12.0_f32, tab_rect.bottom()),
                            );
                            let bar_col = if *label == "GREEN GAMES" {
                                STATUS_OK
                            } else {
                                ACCENT_PRIMARY
                            };
                            ui.painter()
                                .rect_filled(bar, Rounding::same(2.0), bar_col);
                        }
                    }
                    if tab_resp.clicked() {
                        *active_idx = i;
                    }
                }

                // Draggable spacer
                let controls_w = 140.0_f32;
                let drag_w = (ui.available_width() - controls_w).max(24.0_f32);
                let (_drag_rect, drag_resp) =
                    ui.allocate_exact_size(Vec2::new(drag_w, 40.0), Sense::click_and_drag());
                if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Close (×)
                    let (close_rect, close_resp) =
                        ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
                    if ui.is_rect_visible(close_rect) {
                        let fill = if close_resp.hovered() {
                            Color32::from_rgba_unmultiplied(
                                STATUS_DANGER.r(),
                                STATUS_DANGER.g(),
                                STATUS_DANGER.b(),
                                60,
                            )
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter()
                            .rect_filled(close_rect, Rounding::same(5.0), fill);
                        let col = if close_resp.hovered() {
                            STATUS_DANGER
                        } else {
                            TEXT_SECONDARY
                        };
                        let c = close_rect.center();
                        let d = 4.2_f32;
                        ui.painter().line_segment(
                            [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                            Stroke::new(1.3_f32, col),
                        );
                        ui.painter().line_segment(
                            [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                            Stroke::new(1.3_f32, col),
                        );
                    }
                    if close_resp.clicked() {
                        actions.close_clicked = true;
                    }

                    // Maximize (□)
                    let (max_rect, max_resp) =
                        ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
                    if ui.is_rect_visible(max_rect) {
                        if max_resp.hovered() {
                            ui.painter()
                                .rect_filled(max_rect, Rounding::same(5.0), BG_HOVER);
                        }
                        let col = if max_resp.hovered() {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        };
                        let box_rect = Rect::from_center_size(max_rect.center(), Vec2::splat(9.0));
                        ui.painter().rect_stroke(
                            box_rect,
                            Rounding::same(1.5),
                            Stroke::new(1.2_f32, col),
                        );
                    }
                    if max_resp.clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                    }

                    // Minimize (—)
                    let (min_rect, min_resp) =
                        ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
                    if ui.is_rect_visible(min_rect) {
                        if min_resp.hovered() {
                            ui.painter()
                                .rect_filled(min_rect, Rounding::same(5.0), BG_HOVER);
                        }
                        let col = if min_resp.hovered() {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        };
                        let c = min_rect.center();
                        ui.painter().line_segment(
                            [Pos2::new(c.x - 4.5_f32, c.y), Pos2::new(c.x + 4.5_f32, c.y)],
                            Stroke::new(1.3_f32, col),
                        );
                    }
                    if min_resp.clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }

                    // GitHub Update Check icon button
                    let (upd_rect, upd_resp) =
                        ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
                    if ui.is_rect_visible(upd_rect) {
                        let base_col = match update_visual {
                            TitlebarUpdateVisual::Idle => TEXT_SECONDARY,
                            TitlebarUpdateVisual::Checking => ACCENT_PRIMARY,
                            TitlebarUpdateVisual::UpToDate => STATUS_OK,
                            TitlebarUpdateVisual::UpdateAvailable => STATUS_WARN,
                            TitlebarUpdateVisual::Error => STATUS_DANGER,
                        };
                        let col = if upd_resp.hovered() {
                            if update_visual == TitlebarUpdateVisual::Idle {
                                TEXT_PRIMARY
                            } else {
                                base_col
                            }
                        } else {
                            base_col
                        };
                        let bg = if upd_resp.hovered() {
                            BG_HOVER
                        } else if update_visual == TitlebarUpdateVisual::UpdateAvailable {
                            Color32::from_rgba_unmultiplied(
                                STATUS_WARN.r(),
                                STATUS_WARN.g(),
                                STATUS_WARN.b(),
                                28,
                            )
                        } else {
                            Color32::TRANSPARENT
                        };
                        if bg != Color32::TRANSPARENT {
                            ui.painter().rect_filled(upd_rect, Rounding::same(5.0), bg);
                        }

                        // Circular refresh arc + arrowhead
                        let center = upd_rect.center();
                        let radius = 5.3_f32;
                        let rot = if update_visual == TitlebarUpdateVisual::Checking {
                            ctx.input(|i| (i.time as f32) * 5.2_f32)
                        } else {
                            -0.65_f32
                        };
                        let sweep = std::f32::consts::PI * 1.48_f32;
                        let steps = 16usize;
                        let pts: Vec<Pos2> = (0..=steps)
                            .map(|k| {
                                let a = rot + sweep * (k as f32 / steps as f32);
                                Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
                            })
                            .collect();
                        ui.painter()
                            .add(egui::Shape::line(pts, Stroke::new(1.35_f32, col)));

                        let end_a = rot + sweep;
                        let tip = Pos2::new(
                            center.x + end_a.cos() * radius,
                            center.y + end_a.sin() * radius,
                        );
                        let back_a = end_a - 0.55_f32;
                        let in_r = radius - 2.3_f32;
                        let out_r = radius + 2.3_f32;
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![
                                tip,
                                Pos2::new(
                                    center.x + back_a.cos() * in_r,
                                    center.y + back_a.sin() * in_r,
                                ),
                                Pos2::new(
                                    center.x + back_a.cos() * out_r,
                                    center.y + back_a.sin() * out_r,
                                ),
                            ],
                            col,
                            Stroke::NONE,
                        ));

                        if update_visual == TitlebarUpdateVisual::UpdateAvailable {
                            let dot = Pos2::new(upd_rect.right() - 4.5, upd_rect.top() + 4.5);
                            ui.painter().circle_filled(dot, 2.5_f32, STATUS_WARN);
                        }
                    }
                    if upd_resp.on_hover_text(update_tooltip).clicked() {
                        actions.update_clicked = true;
                    }
                });
            });
        });

    actions
}

/// 240-degree precision radial arc gauge drawn directly via Painter.
pub fn radial_gauge(
    ui: &mut Ui,
    pct_0_100: f32,
    value_label: &str,
    title: &str,
    subtitle: &str,
    accent: Color32,
) {
    card(ui, |ui| {
        ui.vertical_centered(|ui| {
            let gauge_size = Vec2::new(124.0, 96.0);
            let (rect, _) = ui.allocate_exact_size(gauge_size, Sense::hover());

            if ui.is_rect_visible(rect) {
                let center = Pos2::new(rect.center().x, rect.center().y + 6.0);
                let radius = 42.0_f32;
                let start_deg = 150.0_f32;
                let sweep_deg = 240.0_f32;
                let steps = 40;

                // Track arc
                for i in 0..steps {
                    let a0 = (start_deg + sweep_deg * (i as f32 / steps as f32)).to_radians();
                    let a1 =
                        (start_deg + sweep_deg * ((i + 1) as f32 / steps as f32)).to_radians();
                    ui.painter().line_segment(
                        [
                            Pos2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin()),
                            Pos2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin()),
                        ],
                        Stroke::new(7.5_f32, Color32::from_rgb(33, 38, 49)),
                    );
                }

                // Active arc
                let frac = (pct_0_100 / 100.0).clamp(0.0, 1.0);
                let active_steps = (steps as f32 * frac).round() as usize;
                for i in 0..active_steps {
                    let a0 = (start_deg + sweep_deg * (i as f32 / steps as f32)).to_radians();
                    let a1 =
                        (start_deg + sweep_deg * ((i + 1) as f32 / steps as f32)).to_radians();
                    ui.painter().line_segment(
                        [
                            Pos2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin()),
                            Pos2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin()),
                        ],
                        Stroke::new(7.5_f32, accent),
                    );
                }

                ui.painter().text(
                    Pos2::new(center.x, center.y - 2.0),
                    Align2::CENTER_CENTER,
                    value_label,
                    FontId::proportional(19.0),
                    TEXT_PRIMARY,
                );
            }

            ui.label(RichText::new(title).size(13.0).strong().color(TEXT_PRIMARY));
            ui.label(RichText::new(subtitle).size(11.0).color(TEXT_MUTED));
        });
    });
}

/// Sleek horizontal score bar for the sidebar header.
pub fn score_bar(ui: &mut Ui, score_pct: u32, label: &str) {
    let clamped = score_pct.min(100);
    let color = if clamped >= 65 {
        STATUS_OK
    } else if clamped >= 30 {
        ACCENT_PRIMARY
    } else if clamped >= 15 {
        STATUS_WARN
    } else {
        STATUS_DANGER
    };

    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).strong().color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{clamped}%")).size(13.0).strong().color(color));
        });
    });

    let desired = Vec2::new(ui.available_width().max(120.0), 7.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, Rounding::same(3.5), BG_CANVAS);
        if clamped > 0 {
            let fill_w = rect.width() * (clamped as f32 / 100.0);
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
            ui.painter()
                .rect_filled(fill_rect, Rounding::same(3.5), color);
        }
    }
}

/// Full-screen translucent dark backdrop behind active modals.
pub fn modal_scrim(ctx: &egui::Context) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("gg_opt_modal_scrim"),
    ));
    painter.rect_filled(
        ctx.screen_rect(),
        Rounding::ZERO,
        Color32::from_black_alpha(150),
    );
}

/// Custom frameless dark titlebar with metallic top sheen, brand emblem, status pills, and window controls.
pub fn custom_titlebar(ctx: &egui::Context, title: &str, right_pills: &[(&str, Color32)]) {
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

    egui::TopBottomPanel::top("custom_titlebar")
        .exact_height(42.0)
        .frame(
            egui::Frame::none()
                .fill(BG_TITLEBAR)
                .inner_margin(Margin::symmetric(14.0, 0.0)),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect().expand2(Vec2::new(14.0, 0.0));
            ui.painter().line_segment(
                [panel_rect.left_top(), panel_rect.right_top()],
                Stroke::new(1.0_f32, BORDER_TOP_SHEEN),
            );
            ui.painter().line_segment(
                [panel_rect.left_bottom(), panel_rect.right_bottom()],
                Stroke::new(1.0_f32, BORDER_HAIRLINE),
            );

            ui.horizontal_centered(|ui| {
                // Brand emblem + title
                let emblem_size = Vec2::splat(22.0);
                let (emblem_rect, _) = ui.allocate_exact_size(emblem_size, Sense::hover());
                if ui.is_rect_visible(emblem_rect) {
                    let glow = Color32::from_rgba_unmultiplied(
                        ACCENT_PRIMARY.r(),
                        ACCENT_PRIMARY.g(),
                        ACCENT_PRIMARY.b(),
                        32,
                    );
                    let stroke = Color32::from_rgba_unmultiplied(
                        ACCENT_PRIMARY.r(),
                        ACCENT_PRIMARY.g(),
                        ACCENT_PRIMARY.b(),
                        115,
                    );
                    ui.painter().rect(
                        emblem_rect,
                        Rounding::same(6.0),
                        glow,
                        Stroke::new(1.0_f32, stroke),
                    );
                    draw_icon(
                        ui.painter(),
                        emblem_rect.center(),
                        12.5_f32,
                        IconKind::Bolt,
                        ACCENT_PRIMARY,
                    );
                }

                ui.label(
                    RichText::new(title)
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new("WINDOWS KERNEL & DEBLOAT SUITE")
                        .size(10.0)
                        .color(TEXT_MUTED),
                );

                // Reserve right side for status pills + window controls; center region acts as drag handle
                let pills_est_w: f32 = right_pills
                    .iter()
                    .map(|(txt, _)| (txt.len() as f32 * 6.5_f32) + 22.0_f32)
                    .sum();
                let controls_w = 104.0_f32;
                let drag_w = (ui.available_width() - pills_est_w - controls_w).max(36.0_f32);
                let (_drag_rect, drag_resp) =
                    ui.allocate_exact_size(Vec2::new(drag_w, 38.0), Sense::click_and_drag());
                if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Close button (×)
                    let (close_rect, close_resp) =
                        ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
                    if ui.is_rect_visible(close_rect) {
                        let fill = if close_resp.hovered() {
                            Color32::from_rgba_unmultiplied(
                                STATUS_DANGER.r(),
                                STATUS_DANGER.g(),
                                STATUS_DANGER.b(),
                                60,
                            )
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter()
                            .rect_filled(close_rect, Rounding::same(5.0), fill);
                        let col = if close_resp.hovered() {
                            STATUS_DANGER
                        } else {
                            TEXT_SECONDARY
                        };
                        let c = close_rect.center();
                        let d = 4.2_f32;
                        ui.painter().line_segment(
                            [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                            Stroke::new(1.3_f32, col),
                        );
                        ui.painter().line_segment(
                            [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                            Stroke::new(1.3_f32, col),
                        );
                    }
                    if close_resp.clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }

                    // Maximize / Restore button (□)
                    let (max_rect, max_resp) =
                        ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
                    if ui.is_rect_visible(max_rect) {
                        if max_resp.hovered() {
                            ui.painter()
                                .rect_filled(max_rect, Rounding::same(5.0), BG_HOVER);
                        }
                        let col = if max_resp.hovered() {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        };
                        let box_rect = Rect::from_center_size(max_rect.center(), Vec2::splat(9.0));
                        ui.painter().rect_stroke(
                            box_rect,
                            Rounding::same(1.5),
                            Stroke::new(1.2_f32, col),
                        );
                    }
                    if max_resp.clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                    }

                    // Minimize button (—)
                    let (min_rect, min_resp) =
                        ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
                    if ui.is_rect_visible(min_rect) {
                        if min_resp.hovered() {
                            ui.painter()
                                .rect_filled(min_rect, Rounding::same(5.0), BG_HOVER);
                        }
                        let col = if min_resp.hovered() {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        };
                        let c = min_rect.center();
                        ui.painter().line_segment(
                            [Pos2::new(c.x - 4.5_f32, c.y), Pos2::new(c.x + 4.5_f32, c.y)],
                            Stroke::new(1.3_f32, col),
                        );
                    }
                    if min_resp.clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }

                    ui.add_space(4.0);
                    for (txt, col) in right_pills.iter().rev() {
                        badge(ui, txt, *col);
                    }
                });
            });
        });
}

/// 250-degree glowing multi-pass precision radial gauge card matching the dashboard prototype.
pub fn glow_radial_gauge(
    ui: &mut Ui,
    header_label: &str,
    pct_0_100: f32,
    center_big: &str,
    center_small: &str,
    footer_text: &str,
    accent: Color32,
) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(header_label)
                    .size(11.0)
                    .strong()
                    .color(TEXT_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                if ui.is_rect_visible(dot_rect) {
                    ui.painter().circle_filled(
                        dot_rect.center(),
                        4.0_f32,
                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65),
                    );
                    ui.painter()
                        .circle_filled(dot_rect.center(), 2.2_f32, accent);
                }
            });
        });

        ui.vertical_centered(|ui| {
            let gauge_size = Vec2::new(152.0, 122.0);
            let (rect, _) = ui.allocate_exact_size(gauge_size, Sense::hover());
            if ui.is_rect_visible(rect) {
                let center = Pos2::new(rect.center().x, rect.center().y + 6.0);
                let radius = 48.0_f32;
                let start_deg = 145.0_f32;
                let sweep_deg = 250.0_f32;
                let steps = 56_usize;

                // Subtle inner radial tick marks
                for t in 0..=10 {
                    let a = (start_deg + sweep_deg * (t as f32 / 10.0_f32)).to_radians();
                    let p0 = Pos2::new(
                        center.x + (radius - 10.5_f32) * a.cos(),
                        center.y + (radius - 10.5_f32) * a.sin(),
                    );
                    let p1 = Pos2::new(
                        center.x + (radius - 7.5_f32) * a.cos(),
                        center.y + (radius - 7.5_f32) * a.sin(),
                    );
                    ui.painter()
                        .line_segment([p0, p1], Stroke::new(1.0_f32, Color32::from_rgb(48, 55, 70)));
                }

                // Track arc
                for i in 0..steps {
                    let a0 = (start_deg + sweep_deg * (i as f32 / steps as f32)).to_radians();
                    let a1 =
                        (start_deg + sweep_deg * ((i + 1) as f32 / steps as f32)).to_radians();
                    ui.painter().line_segment(
                        [
                            Pos2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin()),
                            Pos2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin()),
                        ],
                        Stroke::new(9.0_f32, Color32::from_rgb(31, 36, 46)),
                    );
                }

                // Active multi-pass bloom arc
                let frac = (pct_0_100 / 100.0_f32).clamp(0.0_f32, 1.0_f32);
                let active_steps = (steps as f32 * frac).round() as usize;
                let glow_outer =
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 22);
                let glow_mid =
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 58);

                for i in 0..active_steps {
                    let a0 = (start_deg + sweep_deg * (i as f32 / steps as f32)).to_radians();
                    let a1 =
                        (start_deg + sweep_deg * ((i + 1) as f32 / steps as f32)).to_radians();
                    let p0 = Pos2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin());
                    let p1 = Pos2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin());
                    ui.painter()
                        .line_segment([p0, p1], Stroke::new(18.0_f32, glow_outer));
                    ui.painter()
                        .line_segment([p0, p1], Stroke::new(12.5_f32, glow_mid));
                    ui.painter()
                        .line_segment([p0, p1], Stroke::new(7.5_f32, accent));
                }

                // Bright tip cap
                if active_steps > 0 {
                    let end_a =
                        (start_deg + sweep_deg * (active_steps as f32 / steps as f32)).to_radians();
                    let tip = Pos2::new(
                        center.x + radius * end_a.cos(),
                        center.y + radius * end_a.sin(),
                    );
                    ui.painter().circle_filled(
                        tip,
                        6.5_f32,
                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 85),
                    );
                    ui.painter().circle_filled(tip, 3.6_f32, Color32::WHITE);
                }

                ui.painter().text(
                    Pos2::new(center.x, center.y - 4.0_f32),
                    Align2::CENTER_CENTER,
                    center_big,
                    FontId::proportional(23.0),
                    TEXT_PRIMARY,
                );
                ui.painter().text(
                    Pos2::new(center.x, center.y + 16.0_f32),
                    Align2::CENTER_CENTER,
                    center_small,
                    FontId::proportional(10.0),
                    TEXT_MUTED,
                );
            }

            ui.label(RichText::new(footer_text).size(11.5).color(TEXT_SECONDARY));
        });
    });
}

/// Custom Painter glowing area-filled sparkline chart matching `preview-dashboard.png`.
pub fn glow_area_chart(
    ui: &mut Ui,
    title: &str,
    pills: &[(&str, Color32)],
    values: &[f64],
    max_y: f64,
    accent: Color32,
    height: f32,
) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(13.5).strong().color(TEXT_PRIMARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (label, col) in pills.iter().rev() {
                    badge(ui, label, *col);
                }
            });
        });
        ui.add_space(6.0);

        let desired = Vec2::new(ui.available_width().max(160.0_f32), height);
        let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }

        let painter = ui.painter_at(rect);
        painter.rect(
            rect,
            Rounding::same(7.0),
            BG_INSET,
            Stroke::new(1.0_f32, BORDER_HAIRLINE),
        );

        let plot = rect.shrink2(Vec2::new(8.0_f32, 8.0_f32));
        let grid_col = Color32::from_rgb(32, 36, 47);

        for row in 1..=3 {
            let y = plot.top() + plot.height() * (row as f32 / 4.0_f32);
            painter.line_segment(
                [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
                Stroke::new(1.0_f32, grid_col),
            );
        }
        for col in 1..=5 {
            let x = plot.left() + plot.width() * (col as f32 / 6.0_f32);
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0_f32, grid_col),
            );
        }

        let sample_vals: Vec<f64> = if values.len() >= 2 {
            values.to_vec()
        } else {
            let v = values.first().copied().unwrap_or(0.0);
            vec![v, v]
        };

        let denom_y = max_y.max(1.0);
        let n = sample_vals.len();
        let mut pts = Vec::with_capacity(n);
        for (i, v) in sample_vals.iter().enumerate() {
            let t = i as f32 / (n - 1).max(1) as f32;
            let norm = (*v / denom_y).clamp(0.0, 1.0) as f32;
            let x = plot.left() + t * plot.width();
            let y = plot.bottom() - norm * plot.height();
            pts.push(Pos2::new(x, y));
        }

        // Gradient area mesh under curve
        let top_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 82);
        let bot_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 0);
        let mut mesh = egui::epaint::Mesh::default();
        for w in pts.windows(2) {
            let p0 = w[0];
            let p1 = w[1];
            let b0 = Pos2::new(p0.x, plot.bottom());
            let b1 = Pos2::new(p1.x, plot.bottom());
            let i_tl = mesh.vertices.len() as u32;
            mesh.colored_vertex(p0, top_col);
            let i_bl = mesh.vertices.len() as u32;
            mesh.colored_vertex(b0, bot_col);
            let i_tr = mesh.vertices.len() as u32;
            mesh.colored_vertex(p1, top_col);
            let i_br = mesh.vertices.len() as u32;
            mesh.colored_vertex(b1, bot_col);
            mesh.add_triangle(i_tl, i_bl, i_tr);
            mesh.add_triangle(i_tr, i_bl, i_br);
        }
        painter.add(egui::Shape::mesh(mesh));

        // 3-pass glowing curve
        let glow_outer = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 44);
        let glow_mid = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 105);
        for w in pts.windows(2) {
            painter.line_segment([w[0], w[1]], Stroke::new(6.0_f32, glow_outer));
            painter.line_segment([w[0], w[1]], Stroke::new(3.2_f32, glow_mid));
            painter.line_segment([w[0], w[1]], Stroke::new(1.8_f32, accent));
        }

        if let Some(last) = pts.last() {
            painter.circle_filled(
                *last,
                5.5_f32,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 80),
            );
            painter.circle_filled(*last, 2.8_f32, Color32::WHITE);
        }
    });
}

/// Segmented LED meter bar matching the Memory Purge / Exterminator prototype card.
pub fn segmented_led_bar(
    ui: &mut Ui,
    pct_0_100: f32,
    segments: usize,
    accent: Color32,
    right_label: &str,
) {
    let seg_count = segments.max(6);
    ui.horizontal(|ui| {
        let label_reserve = (right_label.len() as f32 * 7.5_f32 + 12.0_f32).max(56.0_f32);
        let bar_w = (ui.available_width() - label_reserve).max(90.0_f32);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 22.0), Sense::hover());

        if ui.is_rect_visible(rect) {
            ui.painter().rect(
                rect,
                Rounding::same(5.0),
                BG_INSET,
                Stroke::new(1.0_f32, BORDER_HAIRLINE),
            );
            let inner = rect.shrink2(Vec2::new(5.0_f32, 4.0_f32));
            let gap = 3.0_f32;
            let total_gaps = gap * (seg_count.saturating_sub(1) as f32);
            let seg_w = ((inner.width() - total_gaps) / seg_count as f32).max(2.0_f32);
            let lit = ((pct_0_100 / 100.0_f32).clamp(0.0_f32, 1.0_f32) * seg_count as f32).round()
                as usize;
            let glow = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 55);

            for i in 0..seg_count {
                let x = inner.left() + i as f32 * (seg_w + gap);
                let seg_rect =
                    Rect::from_min_size(Pos2::new(x, inner.top()), Vec2::new(seg_w, inner.height()));
                if i < lit {
                    ui.painter()
                        .rect_filled(seg_rect.expand(1.2_f32), Rounding::same(2.5), glow);
                    ui.painter()
                        .rect_filled(seg_rect, Rounding::same(2.0), accent);
                } else {
                    ui.painter().rect_filled(
                        seg_rect,
                        Rounding::same(2.0),
                        Color32::from_rgb(30, 34, 44),
                    );
                }
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(right_label)
                    .size(12.0)
                    .monospace()
                    .strong()
                    .color(accent),
            );
        });
    });
}

/// Display refresh waveform preview with big XXX HZ readout matching `preview-modules.png`.
pub fn display_wave_preview(ui: &mut Ui, hz: f64, accent: Color32) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{:.0} HZ", hz))
                .size(22.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            badge(ui, "EDID WAVEFORM", accent);
        });
    });
    ui.add_space(4.0);

    let desired = Vec2::new(ui.available_width().max(160.0_f32), 68.0_f32);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        Rounding::same(7.0),
        BG_INSET,
        Stroke::new(1.0_f32, BORDER_HAIRLINE),
    );

    let plot = rect.shrink2(Vec2::new(8.0_f32, 8.0_f32));
    let grid_col = Color32::from_rgb(32, 36, 47);
    for r in 1..=2 {
        let y = plot.top() + plot.height() * (r as f32 / 3.0_f32);
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, grid_col),
        );
    }
    for c in 1..=5 {
        let x = plot.left() + plot.width() * (c as f32 / 6.0_f32);
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(1.0_f32, grid_col),
        );
    }

    let cycles = (hz / 45.0_f64).clamp(2.0, 9.0) as f32;
    let steps = 64_usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let phase = t * cycles * std::f32::consts::TAU;
        let amp = 0.5_f32 + 0.36_f32 * phase.sin() + 0.08_f32 * (phase * 2.0_f32).cos();
        let x = plot.left() + t * plot.width();
        let y = plot.bottom() - amp.clamp(0.08_f32, 0.94_f32) * plot.height();
        pts.push(Pos2::new(x, y));
    }

    let top_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65);
    let bot_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 0);
    let mut mesh = egui::epaint::Mesh::default();
    for w in pts.windows(2) {
        let p0 = w[0];
        let p1 = w[1];
        let i_tl = mesh.vertices.len() as u32;
        mesh.colored_vertex(p0, top_col);
        let i_bl = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(p0.x, plot.bottom()), bot_col);
        let i_tr = mesh.vertices.len() as u32;
        mesh.colored_vertex(p1, top_col);
        let i_br = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(p1.x, plot.bottom()), bot_col);
        mesh.add_triangle(i_tl, i_bl, i_tr);
        mesh.add_triangle(i_tr, i_bl, i_br);
    }
    painter.add(egui::Shape::mesh(mesh));

    let glow = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 55);
    for w in pts.windows(2) {
        painter.line_segment([w[0], w[1]], Stroke::new(5.0_f32, glow));
        painter.line_segment([w[0], w[1]], Stroke::new(1.8_f32, accent));
    }
}

/// Tinted Registry Diff highlight bar (+ Emerald / - Coral) matching `preview-modules.png`.
pub fn diff_highlight_row(ui: &mut Ui, is_add: bool, text: &str) {
    let col = if is_add { STATUS_OK } else { STATUS_DANGER };
    let sign = if is_add { "+" } else { "-" };
    let fill = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 22);
    let stroke = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 65);

    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::symmetric(9.0, 5.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(sign).size(12.0).monospace().strong().color(col));
                ui.label(RichText::new(text).size(11.5).monospace().color(col));
            });
        });
}

/// Interactive MSI Afterburner-grade GPU Fan Curve Editor with draggable handles, gradient Mesh, and live crosshair.
pub fn fan_curve_editor(
    ui: &mut Ui,
    curve: &mut FanCurveConfig,
    current_temp_c: f32,
    current_fan_pct: u32,
) -> bool {
    let mut changed = false;
    let desired = Vec2::new(ui.available_width().max(240.0_f32), 236.0_f32);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    if !ui.is_rect_visible(rect) {
        return false;
    }

    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        Rounding::same(8.0),
        BG_INSET,
        Stroke::new(1.0_f32, BORDER_HAIRLINE),
    );

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 36.0_f32, rect.top() + 14.0_f32),
        Pos2::new(rect.right() - 14.0_f32, rect.bottom() - 24.0_f32),
    );
    let min_t = 25.0_f32;
    let max_t = 95.0_f32;

    let to_screen = |temp: f32, fan: f32| -> Pos2 {
        let tx = ((temp - min_t) / (max_t - min_t)).clamp(0.0_f32, 1.0_f32);
        let ty = (fan / 100.0_f32).clamp(0.0_f32, 1.0_f32);
        Pos2::new(
            plot.left() + tx * plot.width(),
            plot.bottom() - ty * plot.height(),
        )
    };
    let to_values = |pos: Pos2| -> (f32, f32) {
        let tx = ((pos.x - plot.left()) / plot.width().max(1.0_f32)).clamp(0.0_f32, 1.0_f32);
        let ty = ((plot.bottom() - pos.y) / plot.height().max(1.0_f32)).clamp(0.0_f32, 1.0_f32);
        ((min_t + tx * (max_t - min_t)).round(), (ty * 100.0_f32).round())
    };

    // Gridlines + Axis Labels
    let grid_col = Color32::from_rgb(32, 36, 47);
    for pct in [0.0_f32, 25.0_f32, 50.0_f32, 75.0_f32, 100.0_f32] {
        let y = to_screen(min_t, pct).y;
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, grid_col),
        );
        painter.text(
            Pos2::new(plot.left() - 6.0_f32, y),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", pct),
            FontId::monospace(9.5),
            TEXT_MUTED,
        );
    }
    for temp in [30.0_f32, 50.0_f32, 70.0_f32, 90.0_f32] {
        let x = to_screen(temp, 0.0_f32).x;
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(1.0_f32, grid_col),
        );
        painter.text(
            Pos2::new(x, plot.bottom() + 12.0_f32),
            Align2::CENTER_CENTER,
            format!("{:.0}°C", temp),
            FontId::monospace(9.5),
            TEXT_MUTED,
        );
    }

    // Build displayed polyline points depending on FanControlMode
    let line_col = match curve.mode {
        FanControlMode::AutoDriver => TEXT_MUTED,
        FanControlMode::CustomCurve => STATUS_OK,
        FanControlMode::FixedManual => ACCENT_PRIMARY,
    };

    let curve_pts: Vec<Pos2> = match curve.mode {
        FanControlMode::FixedManual => {
            vec![
                to_screen(min_t, curve.fixed_pct as f32),
                to_screen(max_t, curve.fixed_pct as f32),
            ]
        }
        FanControlMode::AutoDriver | FanControlMode::CustomCurve => {
            let mut pts = Vec::with_capacity(curve.points.len() + 2);
            if let Some(first) = curve.points.first() {
                pts.push(to_screen(min_t, first.fan_pct));
            }
            for pt in &curve.points {
                pts.push(to_screen(pt.temp_c, pt.fan_pct));
            }
            if let Some(last) = curve.points.last() {
                pts.push(to_screen(max_t, last.fan_pct));
            }
            pts
        }
    };

    if curve.mode == FanControlMode::CustomCurve {
        if let Some(zero_below) = curve.zero_rpm_below_c {
            let zx = to_screen(zero_below.clamp(min_t, max_t), 0.0).x;
            let zero_rect = Rect::from_min_max(plot.min, Pos2::new(zx, plot.bottom()));
            painter.rect_filled(
                zero_rect,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(STATUS_WARN.r(), STATUS_WARN.g(), STATUS_WARN.b(), 14),
            );
            painter.line_segment(
                [Pos2::new(zx, plot.top()), Pos2::new(zx, plot.bottom())],
                Stroke::new(
                    1.2_f32,
                    Color32::from_rgba_unmultiplied(STATUS_WARN.r(), STATUS_WARN.g(), STATUS_WARN.b(), 140),
                ),
            );
        }
    }

    // Vertical gradient mesh fill under curve
    if curve_pts.len() >= 2 {
        let top_col = Color32::from_rgba_unmultiplied(line_col.r(), line_col.g(), line_col.b(), 64);
        let bot_col = Color32::from_rgba_unmultiplied(line_col.r(), line_col.g(), line_col.b(), 0);
        let mut mesh = egui::epaint::Mesh::default();
        for w in curve_pts.windows(2) {
            let p0 = w[0];
            let p1 = w[1];
            let i_tl = mesh.vertices.len() as u32;
            mesh.colored_vertex(p0, top_col);
            let i_bl = mesh.vertices.len() as u32;
            mesh.colored_vertex(Pos2::new(p0.x, plot.bottom()), bot_col);
            let i_tr = mesh.vertices.len() as u32;
            mesh.colored_vertex(p1, top_col);
            let i_br = mesh.vertices.len() as u32;
            mesh.colored_vertex(Pos2::new(p1.x, plot.bottom()), bot_col);
            mesh.add_triangle(i_tl, i_bl, i_tr);
            mesh.add_triangle(i_tr, i_bl, i_br);
        }
        painter.add(egui::Shape::mesh(mesh));

        let glow = Color32::from_rgba_unmultiplied(line_col.r(), line_col.g(), line_col.b(), 52);
        for w in curve_pts.windows(2) {
            painter.line_segment([w[0], w[1]], Stroke::new(5.5_f32, glow));
            painter.line_segment([w[0], w[1]], Stroke::new(2.0_f32, line_col));
        }
    }

    // Handle interactive point dragging in CustomCurve mode
    let drag_id = response.id.with("fan_drag_idx");
    let mut dragged_idx: Option<usize> = ui.data_mut(|d| d.get_temp(drag_id)).flatten();

    if curve.mode == FanControlMode::CustomCurve && !curve.points.is_empty() {
        let pointer_pos = ui.input(|i| i.pointer.interact_pos());
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pos) = pointer_pos {
                let mut best: Option<(usize, f32)> = None;
                for (i, pt) in curve.points.iter().enumerate() {
                    let sp = to_screen(pt.temp_c, pt.fan_pct);
                    let dist = sp.distance(pos);
                    if dist <= 18.0_f32 && best.map(|(_, d)| dist < d).unwrap_or(true) {
                        best = Some((i, dist));
                    }
                }
                dragged_idx = best.map(|(i, _)| i);
            }
        }
        if response.dragged_by(egui::PointerButton::Primary) {
            if let (Some(idx), Some(pos)) = (dragged_idx, pointer_pos) {
                if idx < curve.points.len() {
                    let (mut t, f) = to_values(pos);
                    let min_neighbor = if idx == 0 {
                        min_t
                    } else {
                        curve.points[idx - 1].temp_c + 2.0_f32
                    };
                    let max_neighbor = if idx + 1 >= curve.points.len() {
                        max_t
                    } else {
                        curve.points[idx + 1].temp_c - 2.0_f32
                    };
                    t = t.clamp(min_neighbor, max_neighbor.max(min_neighbor));
                    let clamped_f = f.clamp(0.0_f32, 100.0_f32);
                    if (curve.points[idx].temp_c - t).abs() > f32::EPSILON
                        || (curve.points[idx].fan_pct - clamped_f).abs() > f32::EPSILON
                    {
                        curve.points[idx].temp_c = t;
                        curve.points[idx].fan_pct = clamped_f;
                        changed = true;
                    }
                }
            }
        }
        if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            dragged_idx = None;
        }
        ui.data_mut(|d| d.insert_temp(drag_id, dragged_idx));

        // Draw point handles
        let hover_pos = response.hover_pos();
        for (i, pt) in curve.points.iter().enumerate() {
            let sp = to_screen(pt.temp_c, pt.fan_pct);
            let is_active = dragged_idx == Some(i)
                || hover_pos.map(|h| h.distance(sp) <= 13.0_f32).unwrap_or(false);
            let rad = if is_active { 6.5_f32 } else { 5.0_f32 };
            painter.circle_filled(
                sp,
                rad + 4.0_f32,
                Color32::from_rgba_unmultiplied(STATUS_OK.r(), STATUS_OK.g(), STATUS_OK.b(), 65),
            );
            painter.circle_filled(sp, rad, STATUS_OK);
            painter.circle_filled(sp, 2.2_f32, Color32::WHITE);

            if is_active {
                let tag = format!("{:.0}°C → {:.0}%", pt.temp_c, pt.fan_pct);
                let tip_pos = Pos2::new(
                    sp.x.clamp(plot.left() + 42.0_f32, plot.right() - 42.0_f32),
                    (sp.y - 16.0_f32).max(plot.top() + 10.0_f32),
                );
                let tip_rect = Rect::from_center_size(tip_pos, Vec2::new(76.0_f32, 18.0_f32));
                painter.rect(
                    tip_rect,
                    Rounding::same(4.0),
                    BG_SURFACE,
                    Stroke::new(1.0_f32, STATUS_OK),
                );
                painter.text(
                    tip_pos,
                    Align2::CENTER_CENTER,
                    tag,
                    FontId::monospace(10.0),
                    TEXT_PRIMARY,
                );
            }
        }
    }

    // Live GPU temperature + fan speed crosshair
    if current_temp_c > 0.0_f32 {
        let live = to_screen(current_temp_c, current_fan_pct as f32);
        let cross_col =
            Color32::from_rgba_unmultiplied(ACCENT_PRIMARY.r(), ACCENT_PRIMARY.g(), ACCENT_PRIMARY.b(), 95);
        painter.line_segment(
            [Pos2::new(live.x, plot.top()), Pos2::new(live.x, plot.bottom())],
            Stroke::new(1.0_f32, cross_col),
        );
        painter.line_segment(
            [Pos2::new(plot.left(), live.y), Pos2::new(plot.right(), live.y)],
            Stroke::new(1.0_f32, cross_col),
        );
        painter.circle_filled(
            live,
            8.0_f32,
            Color32::from_rgba_unmultiplied(
                ACCENT_PRIMARY.r(),
                ACCENT_PRIMARY.g(),
                ACCENT_PRIMARY.b(),
                75,
            ),
        );
        painter.circle_filled(live, 4.2_f32, ACCENT_PRIMARY);
        painter.circle_filled(live, 1.8_f32, Color32::WHITE);
    }

    changed
}
