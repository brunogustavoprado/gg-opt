use crate::to_wide_null;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpsSource {
    DxgiEtw,
    DwmCompositor,
}

impl FpsSource {
    pub fn label(self) -> &'static str {
        match self {
            FpsSource::DxgiEtw => "DXGI PRESENT",
            FpsSource::DwmCompositor => "DWM COMPOSITOR",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FpsSnapshot {
    pub fps: f32,
    pub fps_1pct_low: f32,
    pub frametime_ms: f32,
    pub history_ms: VecDeque<f32>,
    pub source: FpsSource,
}

impl Default for FpsSnapshot {
    fn default() -> Self {
        Self {
            fps: 0.0,
            fps_1pct_low: 0.0,
            frametime_ms: 0.0,
            history_ms: VecDeque::with_capacity(72),
            source: FpsSource::DwmCompositor,
        }
    }
}

pub fn compute_fps_metrics(frame_deltas_ms: &[f32]) -> (f32, f32, f32) {
    if frame_deltas_ms.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let valid: Vec<f32> = frame_deltas_ms
        .iter()
        .copied()
        .filter(|ms| ms.is_finite() && *ms > 0.1)
        .collect();
    if valid.is_empty() {
        return (0.0, 0.0, 0.0);
    }

    let n = valid.len();
    let sum: f32 = valid.iter().sum();
    let avg_ms = (sum / n as f32).max(0.1);
    let avg_fps = (1000.0 / avg_ms).clamp(0.0, 2000.0);

    let mut slowest = valid.clone();
    slowest.sort_by(|a, b| b.total_cmp(a));
    let low_count = ((n as f32 * 0.01).ceil() as usize).max(1).min(n);
    let low_avg_ms: f32 = slowest[..low_count].iter().sum::<f32>() / low_count as f32;
    let low_1pct_fps = (1000.0 / low_avg_ms.max(0.1)).clamp(0.0, avg_fps);

    let latest_ms = *valid.last().unwrap_or(&avg_ms);
    (avg_fps, low_1pct_fps, latest_ms)
}

#[repr(C, packed(1))]
#[derive(Debug, Copy, Clone)]
pub struct UnsignedRatio {
    pub ui_numerator: u32,
    pub ui_denominator: u32,
}

#[repr(C, packed(1))]
#[derive(Copy, Clone)]
pub struct DwmTimingInfo {
    pub cb_size: u32,
    pub rate_refresh: UnsignedRatio,
    pub qpc_refresh_period: u64,
    pub rate_compose: UnsignedRatio,
    pub qpc_vblank: u64,
    pub c_refresh: u64,
    pub c_dx_refresh: u32,
    pub qpc_compose: u64,
    pub c_frame: u64,
    pub c_dx_present: u32,
    pub c_refresh_frame: u64,
    pub c_frame_submitted: u64,
    pub c_dx_present_submitted: u32,
    pub c_frame_confirmed: u64,
    pub c_dx_present_confirmed: u32,
    pub c_refresh_confirmed: u64,
    pub c_dx_refresh_confirmed: u32,
    pub c_frames_late: u64,
    pub c_frames_outstanding: u32,
    pub c_frame_displayed: u64,
    pub qpc_frame_displayed: u64,
    pub c_refresh_frame_displayed: u64,
    pub c_frame_complete: u64,
    pub qpc_frame_complete: u64,
    pub c_frame_pending: u64,
    pub qpc_frame_pending: u64,
    pub c_frames_displayed: u64,
    pub c_frames_complete: u64,
    pub c_frames_pending: u64,
    pub c_frames_available: u64,
    pub c_frames_dropped: u64,
    pub c_frames_missed: u64,
    pub c_refresh_next_displayed: u64,
    pub c_refresh_next_presented: u64,
    pub c_refreshes_displayed: u64,
    pub c_refreshes_presented: u64,
    pub c_refresh_started: u64,
    pub c_pixels_received: u64,
    pub c_pixels_drawn: u64,
    pub c_buffers_empty: u64,
}

pub struct FpsTrackerService {
    snapshot: Arc<Mutex<FpsSnapshot>>,
    stop_flag: Arc<AtomicBool>,
}

impl FpsTrackerService {
    pub fn start() -> Self {
        let snapshot = Arc::new(Mutex::new(FpsSnapshot::default()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let snap_bg = Arc::clone(&snapshot);
        let stop_bg = Arc::clone(&stop_flag);

        std::thread::spawn(move || {
            run_fps_loop(snap_bg, stop_bg);
        });

        Self {
            snapshot,
            stop_flag,
        }
    }

    pub fn latest(&self) -> FpsSnapshot {
        self.snapshot
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

impl Drop for FpsTrackerService {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn run_fps_loop(snap_bg: Arc<Mutex<FpsSnapshot>>, stop_bg: Arc<AtomicBool>) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows_sys::Win32::System::Performance::{
            QueryPerformanceCounter, QueryPerformanceFrequency,
        };

        let dwm_w = to_wide_null("dwmapi.dll");
        let h_dwm = LoadLibraryW(dwm_w.as_ptr());
        let get_timing: Option<unsafe extern "system" fn(isize, *mut DwmTimingInfo) -> i32> =
            if !h_dwm.is_null() {
                GetProcAddress(h_dwm, b"DwmGetCompositionTimingInfo\0".as_ptr())
                    .map(|p| std::mem::transmute_copy(&p))
            } else {
                None
            };

        let mut qpc_freq = 1i64;
        QueryPerformanceFrequency(&mut qpc_freq);
        let freq_f = (qpc_freq.max(1)) as f64;

        let mut prev_qpc = 0i64;
        QueryPerformanceCounter(&mut prev_qpc);
        let mut prev_frames: Option<u64> = None;
        let mut deltas: VecDeque<f32> = VecDeque::with_capacity(120);
        let mut last_publish = Instant::now();

        while !stop_bg.load(Ordering::Relaxed) {
            let mut now_qpc = 0i64;
            QueryPerformanceCounter(&mut now_qpc);
            let elapsed_ms = ((now_qpc - prev_qpc).max(1) as f64 * 1000.0 / freq_f) as f32;
            prev_qpc = now_qpc;

            let mut pushed_real = false;
            if let Some(timing_fn) = get_timing {
                let mut info: DwmTimingInfo = std::mem::zeroed();
                info.cb_size = std::mem::size_of::<DwmTimingInfo>() as u32;
                let mut hr = timing_fn(0, &mut info);
                if hr != 0 {
                    info.cb_size = 284;
                    hr = timing_fn(0, &mut info);
                }
                if hr == 0 {
                    let cur_frames = info.c_refreshes_presented.max(info.c_frame);
                    if let Some(pf) = prev_frames {
                        let df = cur_frames.saturating_sub(pf);
                        if df > 0 && df <= 32 {
                            let per_frame_ms = (elapsed_ms / df as f32).clamp(0.4, 250.0);
                            for _ in 0..df.min(8) {
                                if deltas.len() >= 120 {
                                    deltas.pop_front();
                                }
                                deltas.push_back(per_frame_ms);
                            }
                            pushed_real = true;
                        }
                    }
                    prev_frames = Some(cur_frames);
                }
            }

            if !pushed_real && deltas.is_empty() {
                // Seed clean baseline when idle before first presented delta arrives
                deltas.push_back(elapsed_ms.clamp(1.0, 33.3));
            }

            if last_publish.elapsed() >= Duration::from_millis(80) {
                last_publish = Instant::now();
                let slice: Vec<f32> = deltas.iter().copied().collect();
                let (fps, low1, cur_ms) = compute_fps_metrics(&slice);
                if let Ok(mut g) = snap_bg.lock() {
                    g.fps = fps;
                    g.fps_1pct_low = low1;
                    g.frametime_ms = cur_ms;
                    g.source = FpsSource::DwmCompositor;
                    if g.history_ms.len() >= 72 {
                        g.history_ms.pop_front();
                    }
                    g.history_ms.push_back(cur_ms);
                }
            }

            std::thread::sleep(Duration::from_millis(12));
        }

        if !h_dwm.is_null() {
            FreeLibrary(h_dwm);
        }
    }

    #[cfg(not(windows))]
    {
        while !stop_bg.load(Ordering::Relaxed) {
            if let Ok(mut g) = snap_bg.lock() {
                g.fps = 60.0;
                g.fps_1pct_low = 58.0;
                g.frametime_ms = 16.6;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[allow(dead_code)]
fn _keep_helpers() {
    let _ = to_wide_null("");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dwm_timing_info_packed_size_matches_win32() {
        assert_eq!(std::mem::size_of::<DwmTimingInfo>(), 292);
    }

    #[test]
    fn compute_fps_metrics_calculates_avg_and_1pct_low() {
        let mut frames = vec![8.33_f32; 98]; // ~120 FPS
        frames.push(20.0_f32); // 50 FPS spike
        frames.push(20.0_f32);
        let (avg, low1, latest) = compute_fps_metrics(&frames);
        assert!(avg > 110.0 && avg < 120.0);
        assert!(low1 <= 52.0);
        assert!((latest - 20.0).abs() < 0.01);
    }
}
