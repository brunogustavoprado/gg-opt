pub mod app;
pub mod theme;

pub fn run_gui() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GG-OPT v1.0 — Native Windows System Optimizer")
            .with_inner_size([1240.0, 800.0])
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "GG-OPT",
        options,
        Box::new(|cc| {
            theme::apply_obsidian_theme(&cc.egui_ctx);
            Ok(Box::new(app::GgOptApp::new()))
        }),
    )
}
