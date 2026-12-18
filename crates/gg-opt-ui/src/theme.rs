use egui::{Color32, FontData, FontDefinitions, FontFamily, Margin, Rounding, Stroke, Style, Visuals};

// "Carbon & Precision" Palette — Linear / Raycast inspired matte dark surface system
pub const BG_CANVAS: Color32 = Color32::from_rgb(14, 15, 18);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(19, 21, 26);
pub const BG_TITLEBAR: Color32 = Color32::from_rgb(20, 22, 28);
pub const BG_SURFACE: Color32 = Color32::from_rgb(24, 27, 34);
pub const BG_SURFACE_ALT: Color32 = Color32::from_rgb(29, 33, 42);
pub const BG_INSET: Color32 = Color32::from_rgb(11, 13, 17);
pub const BG_HOVER: Color32 = Color32::from_rgb(35, 39, 50);

pub const BORDER_HAIRLINE: Color32 = Color32::from_rgb(38, 42, 53);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(56, 62, 78);
pub const BORDER_TOP_SHEEN: Color32 = Color32::from_rgb(64, 70, 86);

pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(94, 114, 255); // Electric Cobalt
pub const ACCENT_PRIMARY_HOVER: Color32 = Color32::from_rgb(118, 135, 255);
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(20, 25, 52, 255);

pub const STATUS_OK: Color32 = Color32::from_rgb(45, 212, 160);     // Mint Emerald
pub const STATUS_WARN: Color32 = Color32::from_rgb(245, 176, 65);   // Warm Amber
pub const STATUS_DANGER: Color32 = Color32::from_rgb(255, 90, 95);  // Signal Coral

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 241, 246);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(174, 181, 194);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(115, 123, 138);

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

pub fn apply_carbon_theme(ctx: &egui::Context) {
    install_native_fonts(ctx);

    let mut style = Style {
        visuals: Visuals::dark(),
        ..Default::default()
    };

    style.visuals.override_text_color = Some(TEXT_PRIMARY);
    style.visuals.window_fill = BG_SURFACE;
    style.visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    style.visuals.window_rounding = Rounding::same(12.0);
    style.visuals.panel_fill = BG_CANVAS;
    style.visuals.faint_bg_color = BG_SURFACE;
    style.visuals.extreme_bg_color = BG_INSET;
    style.visuals.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    };

    style.visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_HAIRLINE);
    style.visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    style.visuals.widgets.inactive.bg_fill = BG_SURFACE_ALT;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_HAIRLINE);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    style.visuals.widgets.inactive.rounding = Rounding::same(7.0);

    style.visuals.widgets.hovered.bg_fill = BG_HOVER;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    style.visuals.widgets.hovered.rounding = Rounding::same(7.0);

    style.visuals.widgets.active.bg_fill = Color32::from_rgb(46, 56, 86);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    style.visuals.widgets.active.rounding = Rounding::same(7.0);

    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(94, 114, 255, 55);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);

    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.5);
    style.spacing.window_margin = Margin::same(16.0);

    ctx.set_style(style);
}
