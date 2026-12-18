use egui::{Color32, Painter, Pos2, Rect, Rounding, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Dashboard,
    Exterminator,
    Regedit,
    Processes,
    Cleaner,
    Managers,
    Display,
    Network,
    Catalog,
    Snapshots,
    GpuTuner,
    Gamepad,
    OverlayHud,
    Bolt,
    Shield,
    Check,
}

pub fn draw_icon(painter: &Painter, center: Pos2, size: f32, kind: IconKind, color: Color32) {
    let r = size * 0.44;
    let stroke = Stroke::new((size * 0.105).clamp(1.25, 2.2), color);

    match kind {
        IconKind::Dashboard => {
            let gap = r * 0.18;
            let cell = (r * 2.0 - gap) * 0.5;
            let tl = Pos2::new(center.x - r, center.y - r);
            let tr = Pos2::new(center.x + gap * 0.5, center.y - r);
            let bl = Pos2::new(center.x - r, center.y + gap * 0.5);
            let br = Pos2::new(center.x + gap * 0.5, center.y + gap * 0.5);
            for p in [tl, tr, bl, br] {
                painter.rect_stroke(
                    Rect::from_min_size(p, Vec2::splat(cell)),
                    Rounding::same(2.0),
                    stroke,
                );
            }
        }
        IconKind::Exterminator => {
            painter.circle_stroke(center, r, stroke);
            let d = r * 0.55;
            painter.line_segment(
                [Pos2::new(center.x - d, center.y - d), Pos2::new(center.x + d, center.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x + d, center.y - d), Pos2::new(center.x - d, center.y + d)],
                stroke,
            );
        }
        IconKind::Regedit => {
            // Sliders / Registry tree nodes
            for (dy, knob_x) in [(-r * 0.55, 0.25), (0.0, -0.3), (r * 0.55, 0.4)] {
                let y = center.y + dy;
                painter.line_segment(
                    [Pos2::new(center.x - r, y), Pos2::new(center.x + r, y)],
                    stroke,
                );
                painter.circle_filled(Pos2::new(center.x + r * knob_x, y), size * 0.12, color);
            }
        }
        IconKind::Processes => {
            // Pulse / heartbeat waveform
            let pts = [
                Pos2::new(center.x - r, center.y),
                Pos2::new(center.x - r * 0.45, center.y),
                Pos2::new(center.x - r * 0.18, center.y - r * 0.72),
                Pos2::new(center.x + r * 0.22, center.y + r * 0.72),
                Pos2::new(center.x + r * 0.5, center.y),
                Pos2::new(center.x + r, center.y),
            ];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], stroke);
            }
        }
        IconKind::Cleaner => {
            // Sparkle / sweep diamond
            let pts = [
                Pos2::new(center.x, center.y - r),
                Pos2::new(center.x + r * 0.35, center.y - r * 0.35),
                Pos2::new(center.x + r, center.y),
                Pos2::new(center.x + r * 0.35, center.y + r * 0.35),
                Pos2::new(center.x, center.y + r),
                Pos2::new(center.x - r * 0.35, center.y + r * 0.35),
                Pos2::new(center.x - r, center.y),
                Pos2::new(center.x - r * 0.35, center.y - r * 0.35),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], stroke);
            }
        }
        IconKind::Managers => {
            // Stacked layers
            for dy in [-r * 0.5, 0.0, r * 0.5] {
                let y = center.y + dy;
                painter.line_segment(
                    [Pos2::new(center.x - r, y), Pos2::new(center.x + r, y)],
                    stroke,
                );
            }
        }
        IconKind::Display => {
            // Monitor bezel + stand
            let screen = Rect::from_center_size(
                Pos2::new(center.x, center.y - r * 0.14),
                Vec2::new(r * 2.0, r * 1.35),
            );
            painter.rect_stroke(screen, Rounding::same(2.0), stroke);
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.45, center.y + r * 0.85),
                    Pos2::new(center.x + r * 0.45, center.y + r * 0.85),
                ],
                stroke,
            );
        }
        IconKind::Network => {
            // Signal arcs / node
            painter.circle_filled(Pos2::new(center.x, center.y + r * 0.45), size * 0.11, color);
            for rad in [r * 0.55, r * 0.95] {
                let segs = 10;
                for i in 0..segs {
                    let a0 = -std::f32::consts::PI * 0.8 + (i as f32 / segs as f32) * std::f32::consts::PI * 0.6;
                    let a1 = -std::f32::consts::PI * 0.8 + ((i + 1) as f32 / segs as f32) * std::f32::consts::PI * 0.6;
                    let orig = Pos2::new(center.x, center.y + r * 0.45);
                    painter.line_segment(
                        [
                            Pos2::new(orig.x + rad * a0.cos(), orig.y + rad * a0.sin()),
                            Pos2::new(orig.x + rad * a1.cos(), orig.y + rad * a1.sin()),
                        ],
                        stroke,
                    );
                }
            }
        }
        IconKind::Catalog => {
            let rect = Rect::from_center_size(center, Vec2::new(r * 1.75, r * 1.9));
            painter.rect_stroke(rect, Rounding::same(2.5), stroke);
            for dy in [-r * 0.38, 0.0, r * 0.38] {
                painter.line_segment(
                    [
                        Pos2::new(center.x - r * 0.45, center.y + dy),
                        Pos2::new(center.x + r * 0.45, center.y + dy),
                    ],
                    stroke,
                );
            }
        }
        IconKind::Snapshots => {
            // Clock / rollback circle + hands
            painter.circle_stroke(center, r, stroke);
            painter.line_segment([center, Pos2::new(center.x, center.y - r * 0.55)], stroke);
            painter.line_segment([center, Pos2::new(center.x + r * 0.45, center.y + r * 0.15)], stroke);
        }
        IconKind::GpuTuner => {
            // Dual-fan GPU shroud silhouette
            let shroud = Rect::from_center_size(center, Vec2::new(r * 2.1, r * 1.35));
            painter.rect_stroke(shroud, Rounding::same(2.5), stroke);
            painter.circle_stroke(Pos2::new(center.x - r * 0.44, center.y), r * 0.38, stroke);
            painter.circle_stroke(Pos2::new(center.x + r * 0.44, center.y), r * 0.38, stroke);
            painter.circle_filled(Pos2::new(center.x - r * 0.44, center.y), size * 0.08, color);
            painter.circle_filled(Pos2::new(center.x + r * 0.44, center.y), size * 0.08, color);
        }
        IconKind::Gamepad => {
            // Console controller silhouette
            let body = Rect::from_center_size(center, Vec2::new(r * 2.1, r * 1.25));
            painter.rect_stroke(body, Rounding::same(4.5), stroke);
            // D-pad left
            painter.line_segment(
                [Pos2::new(center.x - r * 0.65, center.y), Pos2::new(center.x - r * 0.28, center.y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(center.x - r * 0.46, center.y - r * 0.19), Pos2::new(center.x - r * 0.46, center.y + r * 0.19)],
                stroke,
            );
            // Face buttons right
            painter.circle_filled(Pos2::new(center.x + r * 0.55, center.y - r * 0.14), size * 0.09, color);
            painter.circle_filled(Pos2::new(center.x + r * 0.32, center.y + r * 0.14), size * 0.09, color);
        }
        IconKind::OverlayHud => {
            // Top-left HUD frame inside screen
            let scr = Rect::from_center_size(center, Vec2::new(r * 2.0, r * 1.5));
            painter.rect_stroke(scr, Rounding::same(2.0), stroke);
            let hud_pill = Rect::from_min_size(
                Pos2::new(scr.left() + r * 0.25, scr.top() + r * 0.25),
                Vec2::new(r * 0.72, r * 0.55),
            );
            painter.rect_filled(hud_pill, Rounding::same(1.5), color);
        }
        IconKind::Bolt => {
            let pts = [
                Pos2::new(center.x + r * 0.15, center.y - r),
                Pos2::new(center.x - r * 0.55, center.y + r * 0.08),
                Pos2::new(center.x + r * 0.05, center.y + r * 0.08),
                Pos2::new(center.x - r * 0.15, center.y + r),
                Pos2::new(center.x + r * 0.55, center.y - r * 0.08),
                Pos2::new(center.x - r * 0.05, center.y - r * 0.08),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], stroke);
            }
        }
        IconKind::Shield => {
            let pts = [
                Pos2::new(center.x, center.y - r),
                Pos2::new(center.x + r * 0.8, center.y - r * 0.65),
                Pos2::new(center.x + r * 0.68, center.y + r * 0.25),
                Pos2::new(center.x, center.y + r),
                Pos2::new(center.x - r * 0.68, center.y + r * 0.25),
                Pos2::new(center.x - r * 0.8, center.y - r * 0.65),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], stroke);
            }
        }
        IconKind::Check => {
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.65, center.y + r * 0.05),
                    Pos2::new(center.x - r * 0.15, center.y + r * 0.55),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.15, center.y + r * 0.55),
                    Pos2::new(center.x + r * 0.72, center.y - r * 0.48),
                ],
                stroke,
            );
        }
    }
}
