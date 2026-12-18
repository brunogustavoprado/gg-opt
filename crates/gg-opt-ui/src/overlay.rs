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
    pub style_version: u32,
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
            style_version: 2,
            enabled: false,
            only_in_games: true,
            hotkey: OverlayHotkey::ShiftF12,
            layout: OverlayLayout::MangoVertical,
            corner: OverlayCorner::TopLeft,
            opacity: 0.0,
            scale: 1.0,
            margin_x: 18,
            margin_y: 16,
            show_fps: true,
            show_1pct_low: false,
            show_frametime_graph: true,
            show_gpu: true,
            show_vram: false,
            show_cpu: true,
            show_ram: false,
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
            Ok(s) => {
                // Ensure legacy files without style_version deserialize as 0 so they migrate cleanly
                #[derive(Deserialize)]
                struct VersionProbe {
                    #[serde(default)]
                    style_version: u32,
                }
                let raw_ver = serde_json::from_str::<VersionProbe>(&s)
                    .map(|p| p.style_version)
                    .unwrap_or(0);
                let mut cfg: OverlayConfig = serde_json::from_str(&s).unwrap_or_default();
                if raw_ver < 2 {
                    cfg.opacity = 0.0;
                    cfg.show_vram = false;
                    cfg.show_ram = false;
                    cfg.show_1pct_low = false;
                    cfg.margin_x = 18;
                    cfg.margin_y = 16;
                    cfg.style_version = 2;
                    let _ = cfg.save();
                }
                cfg
            }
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
                let low_h = if self.show_fps && self.show_1pct_low {
                    18.0
                } else {
                    0.0
                };
                let graph_h = if self.show_frametime_graph { 62.0 } else { 0.0 };
                Vec2::new(290.0 * s, (14.0 + rows.max(1.0) * 24.0 + low_h + graph_h) * s)
            }
            OverlayLayout::MangoHorizontal => Vec2::new(590.0 * s, 32.0 * s),
            OverlayLayout::CompactPill => Vec2::new(224.0 * s, 30.0 * s),
        }
    }
}

// Official MangoHud palette (#2E9762 GPU, #AD64C1 VRAM, #2E97CB CPU, #C26693 RAM, #EB5B5B FPS/API, #1EF024 Frametime)
const MANGO_GPU: Color32 = Color32::from_rgb(0x2E, 0x97, 0x62);
const MANGO_VRAM: Color32 = Color32::from_rgb(0xAD, 0x64, 0xC1);
const MANGO_CPU: Color32 = Color32::from_rgb(0x2E, 0x97, 0xCB);
const MANGO_RAM: Color32 = Color32::from_rgb(0xC2, 0x66, 0x93);
const MANGO_FPS: Color32 = Color32::from_rgb(0xEB, 0x5B, 0x5B);
const MANGO_FT: Color32 = Color32::from_rgb(0x1E, 0xF0, 0x24);
const MANGO_TEXT: Color32 = Color32::WHITE;
const OVERLAY_CHROMA_KEY: Color32 = Color32::from_rgb(1, 0, 1);
#[cfg(windows)]
const OVERLAY_CHROMA_COLORREF: u32 = 0x0001_0001; // RGB(1, 0, 1) as COLORREF 0x00BBGGRR

fn paint_shadow_text(
    painter: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let shadow = Color32::from_rgb(6, 6, 8);
    painter.text(pos + Vec2::new(1.5, 1.5), align, text, font.clone(), shadow);
    painter.text(pos + Vec2::new(0.0, 1.0), align, text, font.clone(), shadow);
    painter.text(pos, align, text, font, color);
}

pub fn draw_mangohud_contents(
    ui: &mut Ui,
    cfg: &OverlayConfig,
    snap: &TelemetrySnapshot,
    fps: &FpsSnapshot,
) {
    let s = cfg.scale.clamp(0.75, 1.6);
    let bg = if cfg.opacity > 0.01 {
        let bg_alpha = (cfg.opacity.clamp(0.0, 0.92) * 255.0).round() as u8;
        Color32::from_rgba_unmultiplied(2, 2, 2, bg_alpha)
    } else {
        Color32::TRANSPARENT
    };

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
        .inner_margin(if cfg.layout == OverlayLayout::MangoVertical {
            Margin::ZERO
        } else {
            Margin::symmetric(9.0 * s, 6.0 * s)
        })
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
                let target_size = cfg.estimated_size();
                let alloc_w = ui.available_width().max(target_size.x);
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(alloc_w, target_size.y),
                    Sense::hover(),
                );
                let painter = ui.painter_at(rect);

                let font_main = FontId::monospace(21.0 * s);
                let font_sup = FontId::monospace(11.0 * s);
                let font_sub = FontId::monospace(13.5 * s);
                let font_ft_hdr = FontId::monospace(14.5 * s);

                let col1_x = rect.left() + 6.0 * s;
                let col2_right_x = rect.left() + 178.0 * s;
                let col3_right_x = rect.right() - 6.0 * s;
                let mut y = rect.top() + 4.0 * s;
                let row_h = 24.0 * s;

                if cfg.show_gpu {
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col1_x, y),
                        Align2::LEFT_TOP,
                        "GPU",
                        font_main.clone(),
                        MANGO_GPU,
                    );
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col2_right_x, y),
                        Align2::RIGHT_TOP,
                        &format!("{gpu_load}%"),
                        font_main.clone(),
                        MANGO_TEXT,
                    );
                    let sec = if gpu_temp > 0 {
                        format!("{gpu_temp}°C")
                    } else if gpu_pwr > 0.5 {
                        format!("{gpu_pwr:.0}W")
                    } else {
                        String::new()
                    };
                    if !sec.is_empty() {
                        paint_shadow_text(
                            &painter,
                            Pos2::new(col3_right_x, y),
                            Align2::RIGHT_TOP,
                            &sec,
                            font_main.clone(),
                            MANGO_TEXT,
                        );
                    }
                    y += row_h;
                }

                if cfg.show_vram && (vram_total_gb > 0.1 || vram_used_gb > 0.05 || gpu_clk > 0) {
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col1_x, y),
                        Align2::LEFT_TOP,
                        "VRAM",
                        font_main.clone(),
                        MANGO_VRAM,
                    );
                    if vram_used_gb > 0.05 || vram_total_gb > 0.1 {
                        paint_shadow_text(
                            &painter,
                            Pos2::new(col2_right_x, y),
                            Align2::RIGHT_TOP,
                            &format!("{vram_used_gb:.1}G"),
                            font_main.clone(),
                            MANGO_TEXT,
                        );
                    }
                    if gpu_clk > 0 {
                        paint_shadow_text(
                            &painter,
                            Pos2::new(col3_right_x, y),
                            Align2::RIGHT_TOP,
                            &format!("{gpu_clk}MHz"),
                            font_main.clone(),
                            MANGO_TEXT,
                        );
                    }
                    y += row_h;
                }

                if cfg.show_cpu {
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col1_x, y),
                        Align2::LEFT_TOP,
                        "CPU",
                        font_main.clone(),
                        MANGO_CPU,
                    );
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col2_right_x, y),
                        Align2::RIGHT_TOP,
                        &format!("{:.0}%", snap.cpu_usage_pct),
                        font_main.clone(),
                        MANGO_TEXT,
                    );
                    y += row_h;
                }

                if cfg.show_ram {
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col1_x, y),
                        Align2::LEFT_TOP,
                        "RAM",
                        font_main.clone(),
                        MANGO_RAM,
                    );
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col2_right_x, y),
                        Align2::RIGHT_TOP,
                        &format!("{:.1}G", snap.ram_used_gb),
                        font_main.clone(),
                        MANGO_TEXT,
                    );
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col3_right_x, y),
                        Align2::RIGHT_TOP,
                        &format!("/{:.0}G", snap.ram_total_gb),
                        font_main.clone(),
                        MANGO_TEXT,
                    );
                    y += row_h;
                }

                if cfg.show_fps {
                    let api_tag = match fps.source {
                        gg_opt_win32::fps_tracker::FpsSource::DxgiEtw => "DX",
                        gg_opt_win32::fps_tracker::FpsSource::DxgKrnlEtw => "VK",
                        gg_opt_win32::fps_tracker::FpsSource::DwmCompositor => "FPS",
                    };
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col1_x, y),
                        Align2::LEFT_TOP,
                        api_tag,
                        font_main.clone(),
                        MANGO_FPS,
                    );

                    let fps_unit_w = ui.fonts(|f| {
                        f.layout_no_wrap("FPS".into(), font_sup.clone(), MANGO_TEXT)
                            .size()
                            .x
                    });
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col2_right_x - fps_unit_w - 2.0 * s, y),
                        Align2::RIGHT_TOP,
                        &format!("{:.0}", fps.fps),
                        font_main.clone(),
                        MANGO_TEXT,
                    );
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col2_right_x, y + 2.0 * s),
                        Align2::RIGHT_TOP,
                        "FPS",
                        font_sup.clone(),
                        MANGO_TEXT,
                    );

                    let ms_unit_w = ui.fonts(|f| {
                        f.layout_no_wrap("ms".into(), font_sup.clone(), MANGO_TEXT)
                            .size()
                            .x
                    });
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col3_right_x - ms_unit_w - 2.0 * s, y),
                        Align2::RIGHT_TOP,
                        &format!("{:.1}", fps.frametime_ms),
                        font_main.clone(),
                        MANGO_TEXT,
                    );
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col3_right_x, y + 2.0 * s),
                        Align2::RIGHT_TOP,
                        "ms",
                        font_sup,
                        MANGO_TEXT,
                    );
                    y += row_h;

                    if cfg.show_1pct_low {
                        paint_shadow_text(
                            &painter,
                            Pos2::new(col1_x, y + 1.0 * s),
                            Align2::LEFT_TOP,
                            "1% Low",
                            font_sub.clone(),
                            MANGO_FPS,
                        );
                        paint_shadow_text(
                            &painter,
                            Pos2::new(col3_right_x, y + 1.0 * s),
                            Align2::RIGHT_TOP,
                            &format!("{:.0} FPS", fps.fps_1pct_low),
                            font_sub,
                            MANGO_TEXT,
                        );
                        y += 18.0 * s;
                    }
                }

                if cfg.show_frametime_graph {
                    y += 4.0 * s;
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col1_x, y),
                        Align2::LEFT_TOP,
                        "Frametime",
                        font_ft_hdr.clone(),
                        MANGO_FPS,
                    );
                    paint_shadow_text(
                        &painter,
                        Pos2::new(col3_right_x, y),
                        Align2::RIGHT_TOP,
                        &format!("{:.1} ms", fps.frametime_ms),
                        font_ft_hdr,
                        MANGO_TEXT,
                    );
                    y += 20.0 * s;
                    let graph_rect = egui::Rect::from_min_max(
                        Pos2::new(col1_x, y),
                        Pos2::new(col3_right_x, (y + 34.0 * s).min(rect.bottom() - 2.0 * s)),
                    );
                    paint_frametime_wave(&painter, graph_rect, &fps.history_ms);
                }
            }
        });
}

fn draw_frametime_spark(ui: &mut Ui, history: &std::collections::VecDeque<f32>, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    paint_frametime_wave(&painter, rect, history);
}

fn paint_frametime_wave(
    painter: &egui::Painter,
    rect: egui::Rect,
    history: &std::collections::VecDeque<f32>,
) {
    if history.len() < 2 || rect.width() <= 4.0 || rect.height() <= 4.0 {
        return;
    }
    let mut vals: Vec<f32> = history.iter().copied().filter(|v| v.is_finite()).collect();
    if vals.len() < 2 {
        return;
    }
    let mut sorted = vals.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let med = sorted[sorted.len() / 2].max(1.0);
    let min_ms = (med * 0.55).max(0.0);
    let max_ms = (med * 1.65).max(min_ms + 8.0);
    let span = (max_ms - min_ms).max(1.0);

    let n = vals.len();
    let pts: Vec<Pos2> = vals
        .drain(..)
        .enumerate()
        .map(|(i, ms)| {
            let tx = i as f32 / (n - 1).max(1) as f32;
            let ty = ((ms - min_ms) / span).clamp(0.06, 0.94);
            Pos2::new(
                rect.left() + tx * rect.width(),
                rect.bottom() - ty * rect.height(),
            )
        })
        .collect();

    let shadow_pts: Vec<Pos2> = pts.iter().map(|p| *p + Vec2::new(1.0, 1.0)).collect();
    painter.add(egui::Shape::line(
        shadow_pts,
        Stroke::new(2.0_f32, Color32::from_rgb(6, 6, 8)),
    ));
    painter.add(egui::Shape::line(pts, Stroke::new(1.8_f32, MANGO_FT)));
}

#[cfg(windows)]
static OVERLAY_WND_CACHE: std::sync::OnceLock<std::sync::Mutex<(isize, u16)>> =
    std::sync::OnceLock::new();

static OVERLAY_GEOM_CACHE: std::sync::OnceLock<std::sync::Mutex<Option<(Pos2, Vec2)>>> =
    std::sync::OnceLock::new();

#[cfg(windows)]
fn apply_overlay_win32_transparency(opacity: f32) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

    type GetWindowLongFn = unsafe extern "system" fn(HWND, i32) -> i32;
    type SetWindowLongFn = unsafe extern "system" fn(HWND, i32, i32) -> i32;
    type SetLayeredFn = unsafe extern "system" fn(HWND, u32, u8, u32) -> i32;
    type SetWindowPosFn = unsafe extern "system" fn(HWND, HWND, i32, i32, i32, i32, u32) -> i32;
    type SetDisplayAffinityFn = unsafe extern "system" fn(HWND, u32) -> i32;

    static USER32_FNS: OnceLock<(
        Option<GetWindowLongFn>,
        Option<SetWindowLongFn>,
        Option<SetLayeredFn>,
        Option<SetWindowPosFn>,
        Option<SetDisplayAffinityFn>,
    )> = OnceLock::new();
    let (get_wl, set_wl, set_layered, set_pos, set_affinity) = unsafe {
        *USER32_FNS.get_or_init(|| {
            let dll: Vec<u16> = "user32.dll\0".encode_utf16().collect();
            let h = LoadLibraryW(dll.as_ptr());
            if h.is_null() {
                (None, None, None, None, None)
            } else {
                (
                    GetProcAddress(h, b"GetWindowLongW\0".as_ptr())
                        .map(|p| std::mem::transmute_copy(&p)),
                    GetProcAddress(h, b"SetWindowLongW\0".as_ptr())
                        .map(|p| std::mem::transmute_copy(&p)),
                    GetProcAddress(h, b"SetLayeredWindowAttributes\0".as_ptr())
                        .map(|p| std::mem::transmute_copy(&p)),
                    GetProcAddress(h, b"SetWindowPos\0".as_ptr())
                        .map(|p| std::mem::transmute_copy(&p)),
                    GetProcAddress(h, b"SetWindowDisplayAffinity\0".as_ptr())
                        .map(|p| std::mem::transmute_copy(&p)),
                )
            }
        })
    };

    let (Some(get_wl), Some(set_wl), Some(set_layered)) = (get_wl, set_wl, set_layered) else {
        return;
    };

    let title_w: Vec<u16> = "GG-OPT FPS Overlay\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title_w.as_ptr()) };
    if hwnd.is_null() {
        return;
    }

    let mode_key: u16 = if opacity <= 0.01 { 0 } else { 1 };

    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const LWA_COLORKEY: u32 = 0x0000_0001;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const SWP_NOACTIVATE_FRAME: u32 = 0x0001 | 0x0002 | 0x0004 | 0x0010 | 0x0020;
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;
    let required_flags = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

    let cache = OVERLAY_WND_CACHE.get_or_init(|| std::sync::Mutex::new((0, u16::MAX)));
    if let Ok(mut guard) = cache.lock() {
        let cur_flags = unsafe { get_wl(hwnd, GWL_EXSTYLE) as u32 };
        if guard.0 == hwnd as isize
            && guard.1 == mode_key
            && (cur_flags & required_flags) == required_flags
        {
            return;
        }
        *guard = (hwnd as isize, mode_key);
    }

    unsafe {
        let cur = get_wl(hwnd, GWL_EXSTYLE) as u32;
        let desired = cur | required_flags;
        if cur != desired {
            set_wl(hwnd, GWL_EXSTYLE, desired as i32);
            if let Some(sp) = set_pos {
                let _ = sp(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOACTIVATE_FRAME);
            }
        }
        if let Some(sa) = set_affinity {
            let _ = sa(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        if mode_key == 0 {
            set_layered(hwnd, OVERLAY_CHROMA_COLORREF, 255, LWA_COLORKEY);
        } else {
            set_layered(hwnd, 0, 255, LWA_ALPHA);
        }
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
    let ppp = ctx.pixels_per_point().max(1.0);
    let (phys_w, phys_h) = primary_screen_size();
    let (screen_w, screen_h) = (phys_w / ppp, phys_h / ppp);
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

    let geom_cache = OVERLAY_GEOM_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut g) = geom_cache.lock() {
        let changed = match *g {
            Some((prev_p, prev_s)) => (prev_p - pos).length_sq() > 0.5 || (prev_s - size).length_sq() > 0.5,
            None => false,
        };
        if changed {
            ctx.send_viewport_cmd_to(vp_id, egui::ViewportCommand::OuterPosition(pos));
            ctx.send_viewport_cmd_to(vp_id, egui::ViewportCommand::InnerSize(size));
        }
        *g = Some((pos, size));
    }

    let cfg_clone = cfg.clone();
    let snap_clone = snap.clone();
    let fps_clone = fps.clone();
    ctx.show_viewport_immediate(vp_id, builder, move |ov_ctx, _class| {
        ov_ctx.request_repaint_after(std::time::Duration::from_millis(33));
        #[cfg(windows)]
        apply_overlay_win32_transparency(cfg_clone.opacity);

        let panel_fill = if cfg_clone.opacity <= 0.01 {
            OVERLAY_CHROMA_KEY
        } else {
            Color32::TRANSPARENT
        };
        ov_ctx.style_mut(|st| {
            st.visuals.panel_fill = panel_fill;
            st.visuals.window_fill = panel_fill;
            st.visuals.extreme_bg_color = panel_fill;
            st.spacing.window_margin = Margin::ZERO;
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(panel_fill).inner_margin(Margin::ZERO))
            .show(ov_ctx, |ui| {
                ui.set_min_size(size);
                draw_mangohud_contents(ui, &cfg_clone, &snap_clone, &fps_clone);
            });
    });
}

pub fn close_mangohud_viewport(ctx: &egui::Context) {
    let vp_id = egui::ViewportId::from_hash_of("gg_opt_mangohud_overlay");
    ctx.send_viewport_cmd_to(vp_id, egui::ViewportCommand::Close);
    #[cfg(windows)]
    if let Some(c) = OVERLAY_WND_CACHE.get() {
        if let Ok(mut g) = c.lock() {
            *g = (0, u16::MAX);
        }
    }
    if let Some(c) = OVERLAY_GEOM_CACHE.get() {
        if let Ok(mut g) = c.lock() {
            *g = None;
        }
    }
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
