pub mod app;
pub mod gaming;
mod green_games;
pub mod icons;
pub mod overlay;
pub mod panels;
pub mod shield;
pub mod speake;
pub mod theme;
pub mod widgets;

pub fn run_gui() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GG-OPT — Windows Performance & Optimization Suite")
            .with_decorations(false)
            .with_transparent(false)
            .with_inner_size([1340.0, 840.0])
            .with_min_inner_size([1020.0, 660.0]),
        ..Default::default()
    };
    eframe::run_native(
        "GG-OPT",
        options,
        Box::new(|cc| {
            theme::apply_carbon_theme(&cc.egui_ctx);
            Ok(Box::new(app::GgOptApp::new(cc.egui_ctx.clone())))
        }),
    )
}
