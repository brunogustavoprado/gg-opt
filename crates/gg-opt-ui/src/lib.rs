pub mod app;
pub mod icons;
pub mod panels;
pub mod theme;
pub mod widgets;

pub fn run_gui() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GG-OPT — Windows Performance & Optimization Suite")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1040.0, 680.0]),
        ..Default::default()
    };
    eframe::run_native(
        "GG-OPT",
        options,
        Box::new(|cc| {
            theme::apply_carbon_theme(&cc.egui_ctx);
            Ok(Box::new(app::GgOptApp::new()))
        }),
    )
}
