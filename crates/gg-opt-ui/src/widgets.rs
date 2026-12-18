use crate::icons::{draw_icon, IconKind};
use crate::theme::{
    ACCENT_PRIMARY, ACCENT_PRIMARY_HOVER, BG_CANVAS, BG_HOVER, BG_INSET, BG_SURFACE,
    BG_SURFACE_ALT, BORDER_HAIRLINE, BORDER_STRONG, STATUS_DANGER, STATUS_OK, STATUS_WARN,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{
    Align2, Color32, FontId, Margin, Pos2, Rect, Response, RichText, Rounding, Sense, Stroke, Ui,
    Vec2,
};

/// Elevated surface card with 1px hairline border and generous breathing room.
pub fn card<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(14.0))
        .show(ui, add_contents)
        .inner
}

/// Elevated surface card highlighted with an accent hairline border.
pub fn card_accent<R>(
    ui: &mut Ui,
    accent: Color32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let border = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 95);
    egui::Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(14.0))
        .show(ui, add_contents)
        .inner
}

/// Recessed monospace container for Registry diffs, timing math, and logs.
pub fn inset_box<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(7.0))
        .inner_margin(Margin::symmetric(10.0, 8.0))
        .show(ui, add_contents)
        .inner
}

/// Clean page hero header with vector icon pill, title, and muted description.
pub fn hero_header(ui: &mut Ui, icon: IconKind, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        let icon_box = Vec2::splat(34.0);
        let (rect, _) = ui.allocate_exact_size(icon_box, Sense::hover());
        if ui.is_rect_visible(rect) {
            let fill = Color32::from_rgba_unmultiplied(
                ACCENT_PRIMARY.r(),
                ACCENT_PRIMARY.g(),
                ACCENT_PRIMARY.b(),
                26,
            );
            let stroke = Color32::from_rgba_unmultiplied(
                ACCENT_PRIMARY.r(),
                ACCENT_PRIMARY.g(),
                ACCENT_PRIMARY.b(),
                80,
            );
            ui.painter()
                .rect(rect, Rounding::same(8.0), fill, Stroke::new(1.0_f32, stroke));
            draw_icon(ui.painter(), rect.center(), 18.0, icon, ACCENT_PRIMARY);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(title).size(19.0).strong().color(TEXT_PRIMARY));
            ui.label(RichText::new(subtitle).size(12.0).color(TEXT_MUTED));
        });
    });
}

/// Sidebar group label (small muted uppercase).
pub fn sidebar_group_label(ui: &mut Ui, label: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(label).size(10.0).strong().color(TEXT_MUTED));
}

/// Linear-style 34px sidebar navigation item with vector icon, optional pill count, and left cobalt bar.
pub fn sidebar_nav_item(
    ui: &mut Ui,
    icon: IconKind,
    label: &str,
    badge_text: Option<&str>,
    active: bool,
) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 33.0), Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if active {
            Color32::from_rgba_unmultiplied(
                ACCENT_PRIMARY.r(),
                ACCENT_PRIMARY.g(),
                ACCENT_PRIMARY.b(),
                28,
            )
        } else if hovered {
            BG_HOVER
        } else {
            Color32::TRANSPARENT
        };

        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, Rounding::same(7.0), bg);
        }

        if active {
            let bar = Rect::from_min_size(
                Pos2::new(rect.left() + 2.0, rect.top() + 7.0),
                Vec2::new(3.0, rect.height() - 14.0),
            );
            ui.painter()
                .rect_filled(bar, Rounding::same(1.5), ACCENT_PRIMARY);
        }

        let icon_col = if active {
            ACCENT_PRIMARY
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
            Pos2::new(rect.left() + 18.0, rect.center().y),
            14.0,
            icon,
            icon_col,
        );

        ui.painter().text(
            Pos2::new(rect.left() + 34.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.8),
            text_col,
        );

        if let Some(btxt) = badge_text {
            let pill_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 20.0, rect.center().y),
                Vec2::new(28.0, 18.0),
            );
            ui.painter().rect_filled(
                pill_rect,
                Rounding::same(5.0),
                if active {
                    Color32::from_rgba_unmultiplied(
                        ACCENT_PRIMARY.r(),
                        ACCENT_PRIMARY.g(),
                        ACCENT_PRIMARY.b(),
                        55,
                    )
                } else {
                    BG_SURFACE_ALT
                },
            );
            ui.painter().text(
                pill_rect.center(),
                Align2::CENTER_CENTER,
                btxt,
                FontId::proportional(10.5),
                if active { TEXT_PRIMARY } else { TEXT_MUTED },
            );
        }
    }

    response
}

/// Primary solid Cobalt CTA button.
pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let btn = egui::Button::new(RichText::new(label).strong().size(12.5).color(Color32::WHITE))
        .fill(ACCENT_PRIMARY)
        .stroke(Stroke::new(1.0_f32, ACCENT_PRIMARY_HOVER))
        .rounding(Rounding::same(7.0));
    ui.add(btn)
}

/// Destructive tinted Coral button.
pub fn danger_button(ui: &mut Ui, label: &str) -> Response {
    let fill = Color32::from_rgba_unmultiplied(STATUS_DANGER.r(), STATUS_DANGER.g(), STATUS_DANGER.b(), 32);
    let stroke = Color32::from_rgba_unmultiplied(STATUS_DANGER.r(), STATUS_DANGER.g(), STATUS_DANGER.b(), 120);
    let btn = egui::Button::new(RichText::new(label).strong().size(12.0).color(STATUS_DANGER))
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(Rounding::same(7.0));
    ui.add(btn)
}

/// Subtle ghost/outline secondary button.
pub fn subtle_button(ui: &mut Ui, label: &str) -> Response {
    let btn = egui::Button::new(RichText::new(label).size(12.0).color(TEXT_SECONDARY))
        .fill(BG_SURFACE_ALT)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(7.0));
    ui.add(btn)
}

/// Refined Cobalt/Charcoal animated pill toggle switch.
pub fn pill_toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let desired_size = Vec2::new(36.0, 20.0);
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
            Color32::from_rgb(38, 43, 54)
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
            radius - 3.0,
            if *on { Color32::WHITE } else { TEXT_SECONDARY },
        );
    }

    response
}

/// Soft translucent pill badge.
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 24);
    let stroke = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 75);
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(Rounding::same(5.0))
        .inner_margin(Margin::symmetric(7.0, 2.0))
        .show(ui, |ui| {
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
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (val, label) in options {
                    let active = *current == *val;
                    let btn = egui::Button::new(
                        RichText::new(*label)
                            .size(12.0)
                            .strong()
                            .color(if active { TEXT_PRIMARY } else { TEXT_MUTED }),
                    )
                    .fill(if active { BG_SURFACE_ALT } else { Color32::TRANSPARENT })
                    .stroke(if active {
                        Stroke::new(1.0_f32, BORDER_STRONG)
                    } else {
                        Stroke::NONE
                    })
                    .rounding(Rounding::same(6.0));
                    if ui.add(btn).clicked() && !active {
                        *current = *val;
                        changed = true;
                    }
                }
            });
        });
    changed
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
