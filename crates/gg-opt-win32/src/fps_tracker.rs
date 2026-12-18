use crate::to_wide_null;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OverlayHotkey {
    ShiftF12,
    AltF12,
    F11,
    F10,
    CtrlShiftO,
}

impl OverlayHotkey {
    pub fn all() -> &'static [OverlayHotkey] {
        &[
            OverlayHotkey::ShiftF12,
            OverlayHotkey::AltF12,
            OverlayHotkey::F11,
            OverlayHotkey::F10,
            OverlayHotkey::CtrlShiftO,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            OverlayHotkey::ShiftF12 => "Shift + F12",
            OverlayHotkey::AltF12 => "Alt + F12",
            OverlayHotkey::F11 => "F11",
            OverlayHotkey::F10 => "F10",
            OverlayHotkey::CtrlShiftO => "Ctrl + Shift + O",
        }
    }
}

pub fn poll_hotkey_edge(hotkey: OverlayHotkey, was_down: &mut bool) -> bool {
    #[cfg(windows)]
    unsafe {
        use std::sync::OnceLock;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

        type AsyncKeyFn = unsafe extern "system" fn(i32) -> i16;
        static KEY_FN: OnceLock<Option<AsyncKeyFn>> = OnceLock::new();
        let f_opt = *KEY_FN.get_or_init(|| {
            let dll = to_wide_null("user32.dll");
            let h = LoadLibraryW(dll.as_ptr());
            if h.is_null() {
                None
            } else {
                GetProcAddress(h, b"GetAsyncKeyState\0".as_ptr())
                    .map(|p| std::mem::transmute_copy(&p))
            }
        });
        let Some(get_key) = f_opt else {
            return false;
        };
        let is_down = |vk: i32| -> bool { (get_key(vk) as u16 & 0x8000) != 0 };

        const VK_SHIFT: i32 = 0x10;
        const VK_CONTROL: i32 = 0x11;
        const VK_MENU: i32 = 0x12;
        const VK_F10: i32 = 0x79;
        const VK_F11: i32 = 0x7A;
        const VK_F12: i32 = 0x7B;
        const VK_O: i32 = 0x4F;

        let combo_down = match hotkey {
            OverlayHotkey::ShiftF12 => is_down(VK_SHIFT) && is_down(VK_F12),
            OverlayHotkey::AltF12 => is_down(VK_MENU) && is_down(VK_F12),
            OverlayHotkey::F11 => is_down(VK_F11),
            OverlayHotkey::F10 => is_down(VK_F10),
            OverlayHotkey::CtrlShiftO => is_down(VK_CONTROL) && is_down(VK_SHIFT) && is_down(VK_O),
        };
        let rising = combo_down && !*was_down;
        *was_down = combo_down;
        rising
    }
    #[cfg(not(windows))]
    {
        let _ = (hotkey, was_down);
        false
    }
}

/// Returns the foreground game `.exe` if the active window belongs to a known game
/// (from installed library/watchlist) or a non-desktop/non-browser fullscreen app.
pub fn foreground_window_game(known_game_exes: &[String]) -> Option<String> {
    #[cfg(windows)]
    unsafe {
        use std::ffi::c_void;
        use std::sync::OnceLock;
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId,
            SM_CXSCREEN, SM_CYSCREEN,
        };

        type OpenProcFn = unsafe extern "system" fn(u32, i32, u32) -> *mut c_void;
        type QueryImgFn = unsafe extern "system" fn(*mut c_void, u32, *mut u16, *mut u32) -> i32;
        type CloseFn = unsafe extern "system" fn(*mut c_void) -> i32;

        static K32: OnceLock<(Option<OpenProcFn>, Option<QueryImgFn>, Option<CloseFn>)> =
            OnceLock::new();
        let (open_p, query_p, close_h) = *K32.get_or_init(|| {
            let dll = to_wide_null("kernel32.dll");
            let h = LoadLibraryW(dll.as_ptr());
            if h.is_null() {
                (None, None, None)
            } else {
                (
                    GetProcAddress(h, b"OpenProcess\0".as_ptr())
                        .map(|p| std::mem::transmute_copy(&p)),
                    GetProcAddress(h, b"QueryFullProcessImageNameW\0".as_ptr())
                        .map(|p| std::mem::transmute_copy(&p)),
                    GetProcAddress(h, b"CloseHandle\0".as_ptr())
                        .map(|p| std::mem::transmute_copy(&p)),
                )
            }
        });

        let (Some(open_proc), Some(query_img), Some(close_handle)) = (open_p, query_p, close_h)
        else {
            return None;
        };

        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return None;
        }

        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        let h_proc = open_proc(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h_proc.is_null() {
            return None;
        }

        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = query_img(h_proc, 0, buf.as_mut_ptr(), &mut len);
        close_handle(h_proc);
        if ok == 0 || len == 0 {
            return None;
        }

        let full_path = String::from_utf16_lossy(&buf[..len as usize]);
        let exe_name = std::path::Path::new(&full_path)
            .file_name()
            .and_then(|n| n.to_str())?
            .to_string();
        let low = exe_name.to_lowercase();

        const IGNORED: &[&str] = &[
            "explorer.exe",
            "searchhost.exe",
            "shellexperiencehost.exe",
            "startmenuexperiencehost.exe",
            "applicationframehost.exe",
            "dwm.exe",
            "lockapp.exe",
            "taskmgr.exe",
            "cmd.exe",
            "powershell.exe",
            "pwsh.exe",
            "windowsterminal.exe",
            "code.exe",
            "devenv.exe",
            "chrome.exe",
            "msedge.exe",
            "firefox.exe",
            "brave.exe",
            "opera.exe",
            "vivaldi.exe",
            "discord.exe",
            "spotify.exe",
            "steam.exe",
            "steamwebhelper.exe",
            "epicgameslauncher.exe",
            "riotclientux.exe",
            "gg-opt.exe",
        ];
        if IGNORED.iter().any(|x| *x == low) {
            return None;
        }

        if known_game_exes
            .iter()
            .any(|g| !g.trim().is_empty() && g.trim().eq_ignore_ascii_case(&low))
        {
            return Some(exe_name);
        }

        // Heuristic: fullscreen exclusive/borderless non-shell app
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut wr) != 0 {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(800);
            let sh = GetSystemMetrics(SM_CYSCREEN).max(600);
            if (wr.right - wr.left) >= sw - 8 && (wr.bottom - wr.top) >= sh - 8 {
                return Some(exe_name);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = known_game_exes;
        None
    }
}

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
