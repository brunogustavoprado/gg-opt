use egui::{Color32, FontData, FontDefinitions, FontFamily, Rounding, Stroke, Style, Visuals};

pub const BG_PRIMARY: Color32 = Color32::from_rgb(11, 15, 22);
pub const BG_CARD: Color32 = Color32::from_rgb(20, 26, 35);
pub const BG_CARD_ALT: Color32 = Color32::from_rgb(26, 34, 46);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(15, 19, 27);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(44, 52, 64);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0, 229, 255);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(56, 139, 253);
pub const STATUS_SAFE: Color32 = Color32::from_rgb(0, 230, 118);
pub const STATUS_ADV: Color32 = Color32::from_rgb(255, 179, 0);
pub const STATUS_EXTREME: Color32 = Color32::from_rgb(255, 61, 87);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(139, 148, 158);

pub fn install_native_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut changed = false;

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), FontData::from_owned(bytes));
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoe_ui".to_owned());
        }
        changed = true;
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), FontData::from_owned(bytes));
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "consolas".to_owned());
        }
        changed = true;
    }

    if changed {
        ctx.set_fonts(fonts);
    }
}

pub fn apply_obsidian_theme(ctx: &egui::Context) {
    install_native_fonts(ctx);

    let mut style = Style {
        visuals: Visuals::dark(),
        ..Default::default()
    };

    style.visuals.window_fill = BG_PRIMARY;
    style.visuals.panel_fill = BG_PRIMARY;
    style.visuals.faint_bg_color = BG_CARD;
    style.visuals.extreme_bg_color = Color32::from_rgb(8, 11, 16);

    style.visuals.widgets.noninteractive.bg_fill = BG_CARD;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    style.visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(28, 35, 47);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    style.visuals.widgets.inactive.rounding = Rounding::same(7.0);

    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(36, 46, 62);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_CYAN);
    style.visuals.widgets.hovered.rounding = Rounding::same(7.0);

    style.visuals.widgets.active.bg_fill = Color32::from_rgb(0, 92, 114);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_CYAN);
    style.visuals.widgets.active.rounding = Rounding::same(7.0);

    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0, 229, 255, 55);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_CYAN);

    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(11.0, 6.0);

    ctx.set_style(style);
}
