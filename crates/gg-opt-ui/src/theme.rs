use egui::{Color32, Rounding, Stroke, Style, Visuals};

pub const BG_PRIMARY: Color32 = Color32::from_rgb(13, 17, 23);
pub const BG_CARD: Color32 = Color32::from_rgb(22, 27, 34);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(16, 20, 27);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 54, 61);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0, 229, 255);
pub const STATUS_SAFE: Color32 = Color32::from_rgb(0, 230, 118);
pub const STATUS_ADV: Color32 = Color32::from_rgb(255, 179, 0);
pub const STATUS_EXTREME: Color32 = Color32::from_rgb(255, 61, 87);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(139, 148, 158);

pub fn apply_obsidian_theme(ctx: &egui::Context) {
    let mut style = Style {
        visuals: Visuals::dark(),
        ..Default::default()
    };

    style.visuals.window_fill = BG_PRIMARY;
    style.visuals.panel_fill = BG_PRIMARY;
    style.visuals.faint_bg_color = BG_CARD;
    style.visuals.extreme_bg_color = Color32::from_rgb(9, 12, 17);

    style.visuals.widgets.noninteractive.bg_fill = BG_CARD;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    style.visuals.widgets.noninteractive.rounding = Rounding::same(6.0);

    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(30, 36, 46);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    style.visuals.widgets.inactive.rounding = Rounding::same(6.0);

    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 46, 58);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_CYAN);
    style.visuals.widgets.hovered.rounding = Rounding::same(6.0);

    style.visuals.widgets.active.bg_fill = Color32::from_rgb(0, 90, 110);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_CYAN);
    style.visuals.widgets.active.rounding = Rounding::same(6.0);

    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0, 229, 255, 50);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_CYAN);

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);

    ctx.set_style(style);
}
