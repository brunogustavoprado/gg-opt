use crate::theme::{ACCENT_CYAN, BORDER_SUBTLE, STATUS_ADV, STATUS_EXTREME, STATUS_SAFE};
use egui::{Color32, Pos2, Rect, Response, RichText, Rounding, Sense, Stroke, Ui, Vec2};

/// Animated pill toggle switch replacing standard checkboxes for active daemons/selections.
pub fn pill_toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let desired_size = Vec2::new(38.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let visuals = ui.style().interact_selectable(&response, *on);
        let radius = rect.height() * 0.5;
        let bg = if *on {
            Color32::from_rgb(0, 170, 200)
        } else {
            Color32::from_rgb(42, 49, 60)
        };
        ui.painter()
            .rect(rect, Rounding::same(radius), bg, Stroke::new(1.0_f32, visuals.bg_stroke.color));

        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = Pos2::new(circle_x, rect.center().y);
        ui.painter().circle(
            center,
            radius - 2.5,
            if *on { Color32::WHITE } else { Color32::from_rgb(180, 188, 200) },
            Stroke::NONE,
        );
    }

    response
}

/// Crisp colored pill badge for impact/risk/status indicators.
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 28);
    let stroke = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110);
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(Rounding::same(5.0))
        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(color));
        });
}

/// Visual horizontal score bar (0..=100) for the System Optimization Health Score.
pub fn score_bar(ui: &mut Ui, score_pct: u32, label: &str) {
    let clamped = score_pct.min(100);
    let color = if clamped >= 70 {
        STATUS_SAFE
    } else if clamped >= 35 {
        ACCENT_CYAN
    } else if clamped >= 15 {
        STATUS_ADV
    } else {
        STATUS_EXTREME
    };

    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong().size(13.0));
        ui.label(RichText::new(format!("{clamped}%")).strong().size(15.0).color(color));
    });

    let desired = Vec2::new(ui.available_width().max(120.0), 10.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(
            rect,
            Rounding::same(5.0),
            Color32::from_rgb(30, 36, 46),
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );
        if clamped > 0 {
            let fill_w = rect.width() * (clamped as f32 / 100.0);
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
            ui.painter()
                .rect_filled(fill_rect, Rounding::same(5.0), color);
        }
    }
}
