use egui::{Align2, Color32, FontId, Margin, Pos2, Rounding, Sense, Stroke, Ui, Vec2};
use gg_opt_telemetry::TelemetrySnapshot;
pub use gg_opt_win32::fps_tracker::{FpsSnapshot, OverlayHotkey};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OverlayLayout {
    MangoVertical,
    MangoHorizontal,
    CompactPill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OverlayCorner {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl OverlayCorner {
    pub fn label(self) -> &'static str {
        match self {
            OverlayCorner::TopLeft => "Superior Esquerdo",
            OverlayCorner::TopCenter => "Superior Centro",
            OverlayCorner::TopRight => "Superior Direito",
            OverlayCorner::BottomLeft => "Inferior Esquerdo",
            OverlayCorner::BottomRight => "Inferior Direito",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    pub enabled: bool,
    pub only_in_games: bool,
    pub hotkey: OverlayHotkey,
    pub layout: OverlayLayout,
    pub corner: OverlayCorner,
    pub opacity: f32,
    pub scale: f32,
    pub margin_x: i32,
    pub margin_y: i32,
    pub show_fps: bool,
    pub show_1pct_low: bool,
    pub show_frametime_graph: bool,
    pub show_gpu: bool,
    pub show_vram: bool,
    pub show_cpu: bool,
    pub show_ram: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            only_in_games: true,
            hotkey: OverlayHotkey::ShiftF12,
            layout: OverlayLayout::MangoVertical,
            corner: OverlayCorner::TopLeft,
            opacity: 0.45,
            scale: 1.0,
            margin_x: 16,
            margin_y: 16,
            show_fps: true,
            show_1pct_low: true,
            show_frametime_graph: true,
            show_gpu: true,
            show_vram: true,
            show_cpu: true,
            show_ram: true,
        }
    }
}

impl OverlayConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("GG-OPT").join("overlay_config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    pub fn estimated_size(&self) -> Vec2 {
        let s = self.scale.clamp(0.75, 1.6);
        match self.layout {
            OverlayLayout::MangoVertical => {
                let mut rows = 0.0_f32;
                if self.show_gpu {
                    rows += 1.0;
                }
                if self.show_vram {
                    rows += 1.0;
                }
                if self.show_cpu {
                    rows += 1.0;
                }
                if self.show_ram {
                    rows += 1.0;
                }
                if self.show_fps {
                    rows += 1.0;
                }
                let graph_h = if self.show_frametime_graph { 42.0 } else { 0.0 };
                Vec2::new(236.0 * s, (12.0 + rows.max(1.0) * 19.0 + graph_h) * s)
            }
            OverlayLayout::MangoHorizontal => Vec2::new(590.0 * s, 32.0 * s),
            OverlayLayout::CompactPill => Vec2::new(224.0 * s, 30.0 * s),
        }
    }
}

// Official MangoHud palette (#020202 bg, #2E9762 GPU, #AD64C1 VRAM, #2E97CB CPU, #C26693 RAM, #EB5B5B FPS/API, #00FF00 Frametime)
const MANGO_GPU: Color32 = Color32::from_rgb(0x2E, 0x97, 0x62);
const MANGO_VRAM: Color32 = Color32::from_rgb(0xAD, 0x64, 0xC1);
const MANGO_CPU: Color32 = Color32::from_rgb(0x2E, 0x97, 0xCB);
const MANGO_RAM: Color32 = Color32::from_rgb(0xC2, 0x66, 0x93);
const MANGO_FPS: Color32 = Color32::from_rgb(0xEB, 0x5B, 0x5B);
const MANGO_FT: Color32 = Color32::from_rgb(0x00, 0xFF, 0x00);
const MANGO_TEXT: Color32 = Color32::WHITE;
const MANGO_MUTED: Color32 = Color32::from_rgb(200, 206, 216);

pub fn draw_mangohud_contents(
    ui: &mut Ui,
    cfg: &OverlayConfig,
    snap: &TelemetrySnapshot,
    fps: &FpsSnapshot,
) {
    let s = cfg.scale.clamp(0.75, 1.6);
    let bg_alpha = (cfg.opacity.clamp(0.0, 0.92) * 255.0).round() as u8;
    let bg = Color32::from_rgba_unmultiplied(2, 2, 2, bg_alpha);

    let gpu_load = snap.gpu.as_ref().map(|g| g.gpu_load_pct).unwrap_or(0);
    let gpu_temp = snap.gpu.as_ref().map(|g| g.temp_c).unwrap_or(0);
    let gpu_pwr = snap.gpu.as_ref().map(|g| g.power_w).unwrap_or(0.0);
    let gpu_clk = snap.gpu.as_ref().map(|g| g.core_clock_mhz).unwrap_or(0);
    let vram_used_gb = snap
        .gpu
        .as_ref()
        .map(|g| g.vram_used_mb as f32 / 1024.0)
        .unwrap_or(0.0);
    let vram_total_gb = snap
        .gpu
        .as_ref()
        .map(|g| g.vram_total_mb as f32 / 1024.0)
        .unwrap_or(0.0);

    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(2.0 * s))
        .inner_margin(Margin::symmetric(9.0 * s, 6.0 * s))
        .show(ui, |ui| match cfg.layout {
            OverlayLayout::CompactPill => {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0 * s;
                    ui.label(
                        egui::RichText::new(format!("{:.0} FPS", fps.fps))
                            .font(FontId::monospace(14.5 * s))
                            .strong()
                            .color(MANGO_FPS),
                    );
                    ui.label(
                        egui::RichText::new(format!("{:.1} ms", fps.frametime_ms))
                            .font(FontId::monospace(12.5 * s))
                            .color(MANGO_TEXT),
                    );
                    if cfg.show_gpu {
                        ui.label(
                            egui::RichText::new(format!("GPU {gpu_temp}°C"))
                                .font(FontId::monospace(12.5 * s))
                                .color(MANGO_GPU),
                        );
                    }
                });
            }
            OverlayLayout::MangoHorizontal => {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0 * s;
                    if cfg.show_gpu {
                        ui.label(
                            egui::RichText::new(format!("GPU {gpu_load}% {gpu_temp}°C {gpu_pwr:.0}W"))
                                .font(FontId::monospace(12.5 * s))
                                .strong()
                                .color(MANGO_GPU),
                        );
                    }
                    if cfg.show_cpu {
                        ui.label(
                            egui::RichText::new(format!("CPU {:.0}%", snap.cpu_usage_pct))
                                .font(FontId::monospace(12.5 * s))
                                .strong()
                                .color(MANGO_CPU),
                        );
                    }
                    if cfg.show_ram {
                        ui.label(
                            egui::RichText::new(format!("RAM {:.1}G", snap.ram_used_gb))
                                .font(FontId::monospace(12.5 * s))
                                .strong()
                                .color(MANGO_RAM),
                        );
                    }
                    if cfg.show_fps {
                        ui.label(
                            egui::RichText::new(format!(
                                "{:.0} FPS ({:.1}ms)",
                                fps.fps, fps.frametime_ms
                            ))
                            .font(FontId::monospace(13.0 * s))
                            .strong()
                            .color(MANGO_FPS),
                        );
                    }
                    if cfg.show_frametime_graph {
                        draw_frametime_spark(ui, &fps.history_ms, Vec2::new(96.0 * s, 20.0 * s));
                    }
                });
            }
            OverlayLayout::MangoVertical => {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0 * s;

                    if cfg.show_gpu {
                        let mut g_parts = vec![format!("{gpu_load:>3}%")];
                        if gpu_temp > 0 {
                            g_parts.push(format!("{gpu_temp:>2}°C"));
                        }
                        if gpu_pwr > 0.5 {
                            g_parts.push(format!("{gpu_pwr:>3.0}W"));
                        }
                        hud_row(ui, s, "GPU", MANGO_GPU, &g_parts.join("  "));
                    }
                    if cfg.show_vram && (vram_total_gb > 0.1 || vram_used_gb > 0.05 || gpu_clk > 0) {
                        let vram_txt = if vram_total_gb > 0.1 && gpu_clk > 0 {
                            format!("{vram_used_gb:.1}/{vram_total_gb:.0}G  {gpu_clk:>4}MHz")
                        } else if vram_total_gb > 0.1 {
                            format!("{vram_used_gb:.1}/{vram_total_gb:.0}G")
                        } else if vram_used_gb > 0.05 && gpu_clk > 0 {
                            format!("{vram_used_gb:.1}G  {gpu_clk:>4}MHz")
                        } else if vram_used_gb > 0.05 {
                            format!("{vram_used_gb:.1} GB")
                        } else {
                            format!("{gpu_clk:>4} MHz")
                        };
                        hud_row(ui, s, "VRAM", MANGO_VRAM, &vram_txt);
                    }
                    if cfg.show_cpu {
                        hud_row(
                            ui,
                            s,
                            "CPU",
                            MANGO_CPU,
                            &format!("{:>3.0}%", snap.cpu_usage_pct),
                        );
                    }
                    if cfg.show_ram {
                        hud_row(
                            ui,
                            s,
                            "RAM",
                            MANGO_RAM,
                            &format!("{:.1} / {:.0} GB", snap.ram_used_gb, snap.ram_total_gb),
                        );
                    }
                    if cfg.show_fps {
                        let api_tag = match fps.source {
                            gg_opt_win32::fps_tracker::FpsSource::DxgiEtw => "DX",
                            gg_opt_win32::fps_tracker::FpsSource::DxgKrnlEtw => "VK/GL",
                            gg_opt_win32::fps_tracker::FpsSource::DwmCompositor => "FPS",
                        };
                        let val = if cfg.show_1pct_low {
                            format!(
                                "{:>3.0} FPS  1%:{:>3.0}  {:>4.1}ms",
                                fps.fps, fps.fps_1pct_low, fps.frametime_ms
                            )
                        } else {
                            format!("{:>3.0} FPS  {:>4.1}ms", fps.fps, fps.frametime_ms)
                        };
                        hud_row(ui, s, api_tag, MANGO_FPS, &val);
                    }

                    if cfg.show_frametime_graph {
                        ui.add_space(2.0 * s);
                        draw_frametime_spark(
                            ui,
                            &fps.history_ms,
                            Vec2::new(ui.available_width().max(210.0 * s), 34.0 * s),
                        );
                    }
                });
            }
        });
}

fn hud_row(ui: &mut Ui, scale: f32, tag: &str, tag_col: Color32, value: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(44.0 * scale, 16.0 * scale),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(tag)
                        .font(FontId::monospace(12.5 * scale))
                        .strong()
                        .color(tag_col),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .font(FontId::monospace(12.5 * scale))
                    .strong()
                    .color(MANGO_TEXT),
            );
        });
    });
}

fn draw_frametime_spark(ui: &mut Ui, history: &std::collections::VecDeque<f32>, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);

    // Subtle baseline matching MangoHud frametime strip (no heavy box or borders)
    let mid_y = rect.center().y;
    painter.line_segment(
        [Pos2::new(rect.left(), mid_y), Pos2::new(rect.right(), mid_y)],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
    );

    if history.len() < 2 {
        return;
    }
    let n = history.len();
    let mut sorted: Vec<f32> = history.iter().copied().filter(|v| v.is_finite()).collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p95_or_peak = sorted
        .get((sorted.len().saturating_mul(95) / 100).min(sorted.len().saturating_sub(1)))
        .copied()
        .unwrap_or(16.6);
    let max_ms = if p95_or_peak <= 22.0 {
        25.0_f32
    } else if p95_or_peak <= 30.0 {
        33.3_f32
    } else if p95_or_peak <= 46.0 {
        50.0_f32
    } else {
        100.0_f32
    };

    let pts: Vec<(Pos2, f32)> = history
        .iter()
        .enumerate()
        .map(|(i, ms)| {
            let tx = i as f32 / (n - 1).max(1) as f32;
            let ty = (*ms / max_ms).clamp(0.05, 0.94);
            let p = Pos2::new(
                rect.left() + 1.0 + tx * (rect.width() - 2.0),
                rect.bottom() - 2.0 - ty * (rect.height() - 4.0),
            );
            (p, *ms)
        })
        .collect();

    for w in pts.windows(2) {
        let ms = w[1].1;
        let col = if ms <= 25.0 {
            MANGO_FT
        } else if ms <= 40.0 {
            Color32::from_rgb(255, 196, 48)
        } else {
            MANGO_FPS
        };
        painter.line_segment([w[0].0, w[1].0], Stroke::new(1.5_f32, col));
    }

    if let Some((_, ms)) = pts.last() {
        painter.text(
            Pos2::new(rect.right() - 2.0, rect.top() + 6.0),
            Align2::RIGHT_CENTER,
            format!("{ms:.1} ms"),
            FontId::monospace(9.5),
            MANGO_MUTED,
        );
    }
}

pub fn show_mangohud_viewport(
    ctx: &egui::Context,
    cfg: &OverlayConfig,
    snap: &TelemetrySnapshot,
    fps: &FpsSnapshot,
) {
    if !cfg.enabled {
        return;
    }
    let size = cfg.estimated_size();
    let (screen_w, screen_h) = primary_screen_size();
    let mx = cfg.margin_x as f32;
    let my = cfg.margin_y as f32;
    let pos = match cfg.corner {
        OverlayCorner::TopLeft => Pos2::new(mx, my),
        OverlayCorner::TopCenter => Pos2::new(((screen_w - size.x) * 0.5).max(0.0), my),
        OverlayCorner::TopRight => Pos2::new((screen_w - size.x - mx).max(0.0), my),
        OverlayCorner::BottomLeft => Pos2::new(mx, (screen_h - size.y - my - 48.0).max(0.0)),
        OverlayCorner::BottomRight => Pos2::new(
            (screen_w - size.x - mx).max(0.0),
            (screen_h - size.y - my - 48.0).max(0.0),
        ),
    };

    let vp_id = egui::ViewportId::from_hash_of("gg_opt_mangohud_overlay");
    let builder = egui::ViewportBuilder::default()
        .with_title("GG-OPT FPS Overlay")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_taskbar(false)
        .with_inner_size(size)
        .with_position(pos);

    let cfg_clone = cfg.clone();
    let snap_clone = snap.clone();
    let fps_clone = fps.clone();
    ctx.show_viewport_immediate(vp_id, builder, move |ov_ctx, _class| {
        ov_ctx.request_repaint_after(std::time::Duration::from_millis(33));
        ov_ctx.style_mut(|st| {
            st.visuals.panel_fill = Color32::TRANSPARENT;
            st.visuals.window_fill = Color32::TRANSPARENT;
            st.visuals.extreme_bg_color = Color32::TRANSPARENT;
            st.spacing.window_margin = Margin::ZERO;
        });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin::ZERO),
            )
            .show(ov_ctx, |ui| {
                ui.set_min_size(size);
                draw_mangohud_contents(ui, &cfg_clone, &snap_clone, &fps_clone);
            });
    });
}

pub fn close_mangohud_viewport(ctx: &egui::Context) {
    let vp_id = egui::ViewportId::from_hash_of("gg_opt_mangohud_overlay");
    ctx.send_viewport_cmd_to(vp_id, egui::ViewportCommand::Close);
}

fn primary_screen_size() -> (f32, f32) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
        };
        let w = GetSystemMetrics(SM_CXSCREEN).max(1280) as f32;
        let h = GetSystemMetrics(SM_CYSCREEN).max(720) as f32;
        (w, h)
    }
    #[cfg(not(windows))]
    {
        (1920.0, 1080.0)
    }
}
