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
        let was_tapped = |vk: i32| -> bool { (get_key(vk) as u16 & 0x8001) != 0 };

        const VK_SHIFT: i32 = 0x10;
        const VK_CONTROL: i32 = 0x11;
        const VK_MENU: i32 = 0x12;
        const VK_F10: i32 = 0x79;
        const VK_F11: i32 = 0x7A;
        const VK_F12: i32 = 0x7B;
        const VK_O: i32 = 0x4F;

        let combo_down = match hotkey {
            OverlayHotkey::ShiftF12 => is_down(VK_SHIFT) && was_tapped(VK_F12),
            OverlayHotkey::AltF12 => is_down(VK_MENU) && was_tapped(VK_F12),
            OverlayHotkey::F11 => was_tapped(VK_F11),
            OverlayHotkey::F10 => was_tapped(VK_F10),
            OverlayHotkey::CtrlShiftO => is_down(VK_CONTROL) && is_down(VK_SHIFT) && was_tapped(VK_O),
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

pub fn foreground_window_game(known_game_exes: &[String]) -> Option<String> {
    foreground_window_game_with_pid(known_game_exes).map(|(name, _)| name)
}

/// Returns `(exe_name, pid)` if the foreground window belongs to a known game
/// (from installed library/watchlist) or a non-desktop/non-browser fullscreen app.
pub fn foreground_window_game_with_pid(known_game_exes: &[String]) -> Option<(String, u32)> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, GetWindowRect, GWL_STYLE, WS_CAPTION,
        };

        let (hwnd, exe_name, pid) = foreground_exe_and_pid()?;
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
            "screenclippinghost.exe",
            "snippingtool.exe",
            "screensketch.exe",
            "sharex.exe",
            "lightshot.exe",
            "greenshot.exe",
            "gyazo.exe",
            "gamebar.exe",
            "gamebarpresencewriter.exe",
            "textinputhost.exe",
        ];
        if IGNORED.iter().any(|x| *x == low) {
            return None;
        }

        if known_game_exes
            .iter()
            .any(|g| !g.trim().is_empty() && g.trim().eq_ignore_ascii_case(&low))
        {
            return Some((exe_name, pid));
        }

        // Heuristic: fullscreen exclusive/borderless non-shell app on its actual monitor
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut wr) != 0 {
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            if (style & WS_CAPTION) != 0 {
                return None;
            }
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0 {
                let mr = mi.rcMonitor;
                let mw = (mr.right - mr.left).max(800);
                let mh = (mr.bottom - mr.top).max(600);
                if wr.left <= mr.left + 4
                    && wr.top <= mr.top + 4
                    && (wr.right - wr.left) >= mw - 8
                    && (wr.bottom - wr.top) >= mh - 8
                {
                    return Some((exe_name, pid));
                }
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

pub fn is_screen_capture_or_lock_foreground() -> bool {
    #[cfg(windows)]
    {
        if let Some((_hwnd, exe_name, _pid)) = foreground_exe_and_pid() {
            let low = exe_name.to_lowercase();
            return matches!(
                low.as_str(),
                "screenclippinghost.exe"
                    | "snippingtool.exe"
                    | "screensketch.exe"
                    | "lockapp.exe"
                    | "sharex.exe"
                    | "lightshot.exe"
                    | "greenshot.exe"
                    | "gyazo.exe"
            );
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Returns `(exe_name, pid)` for any foreground non-shell application
/// so windowed games/apps still bind a real PID to ETW when `only_in_games == false`.
pub fn foreground_any_app_pid() -> Option<(String, u32)> {
    #[cfg(windows)]
    {
        let (_hwnd, exe_name, pid) = foreground_exe_and_pid()?;
        let low = exe_name.to_lowercase();
        const SHELL_IGNORED: &[&str] = &[
            "gg-opt.exe",
            "explorer.exe",
            "dwm.exe",
            "searchhost.exe",
            "shellexperiencehost.exe",
            "startmenuexperiencehost.exe",
            "lockapp.exe",
            "screenclippinghost.exe",
            "snippingtool.exe",
            "screensketch.exe",
            "sharex.exe",
            "lightshot.exe",
            "greenshot.exe",
            "gyazo.exe",
            "gamebar.exe",
            "gamebarpresencewriter.exe",
            "textinputhost.exe",
        ];
        if SHELL_IGNORED.iter().any(|x| *x == low) {
            return None;
        }
        Some((exe_name, pid))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn foreground_exe_and_pid() -> Option<(windows_sys::Win32::Foundation::HWND, String, u32)> {
    unsafe {
        use std::ffi::c_void;
        use std::sync::OnceLock;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId,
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
        Some((hwnd, exe_name, pid))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpsSource {
    DxgiEtw,
    DxgKrnlEtw,
    DwmCompositor,
}

impl FpsSource {
    pub fn label(self) -> &'static str {
        match self {
            FpsSource::DxgiEtw => "DXGI PRESENT",
            FpsSource::DxgKrnlEtw => "DXGKRNL PRESENT",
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
            history_ms: VecDeque::with_capacity(96),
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

    (avg_fps, low_1pct_fps, avg_ms)
}

/// Applies stall/freeze decay when no Present/frame event arrives across >600ms
/// (enabled by active 50ms ETW buffer flushing), dropping to 0 FPS on >=2.0s stalls.
pub fn compute_fps_with_stall_decay(frame_deltas_ms: &[f32], stall_elapsed_ms: f32) -> (f32, f32, f32) {
    let (mut fps, mut low1, mut cur_ms) = compute_fps_metrics(frame_deltas_ms);
    if stall_elapsed_ms > 600.0 {
        if stall_elapsed_ms >= 2000.0 {
            return (0.0, 0.0, 0.0);
        }
        let stall_fps = (1000.0 / stall_elapsed_ms).clamp(0.0, 2000.0);
        fps = if fps > 0.0 { fps.min(stall_fps) } else { stall_fps };
        low1 = if low1 > 0.0 { low1.min(stall_fps) } else { stall_fps };
        cur_ms = stall_elapsed_ms;
    }
    (fps, low1, cur_ms)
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
    target_pid: Arc<std::sync::atomic::AtomicU32>,
    active_consumer: Arc<AtomicBool>,
    #[cfg(windows)]
    trace_handle: Arc<std::sync::atomic::AtomicU64>,
}

struct EtwState {
    target_pid: std::sync::atomic::AtomicU32,
    sess_handle: std::sync::atomic::AtomicU64,
    etw_active: AtomicBool,
    qpc_freq: f64,
    inner: Mutex<EtwFramesInner>,
}

#[derive(Default)]
struct FrameStream {
    last_qpc: i64,
    last_present: Option<Instant>,
    seq: u64,
    deltas: VecDeque<(Instant, f32)>,
}

impl FrameStream {
    fn reset(&mut self) {
        self.last_qpc = 0;
        self.last_present = None;
        self.deltas.clear();
    }

    fn record(&mut self, qpc: i64, now: Instant, qpc_freq: f64) {
        if self.last_qpc > 0 && qpc > self.last_qpc {
            let delta_ms = ((qpc - self.last_qpc) as f64 * 1000.0 / qpc_freq) as f32;
            if delta_ms < 0.5 {
                return;
            }
            if delta_ms <= 3000.0 {
                if self.deltas.len() >= 320 {
                    self.deltas.pop_front();
                }
                self.deltas.push_back((now, delta_ms));
                self.seq = self.seq.wrapping_add(1);
            }
        }
        self.last_qpc = qpc;
        self.last_present = Some(now);
    }

    fn prune_old(&mut self, now: Instant, max_age: Duration) {
        while let Some((ts, _)) = self.deltas.front() {
            if now.duration_since(*ts) > max_age {
                self.deltas.pop_front();
            } else {
                break;
            }
        }
    }

    fn is_recent(&self, now: Instant, max_age: Duration) -> bool {
        self.last_present
            .map(|lp| now.saturating_duration_since(lp) <= max_age)
            .unwrap_or(false)
            && !self.deltas.is_empty()
    }
}

struct EtwFramesInner {
    active_pid: u32,
    dxgi: FrameStream,
    dxgkrnl: FrameStream,
}

impl FpsTrackerService {
    pub fn start() -> Self {
        let snapshot = Arc::new(Mutex::new(FpsSnapshot::default()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let target_pid = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let active_consumer = Arc::new(AtomicBool::new(false));
        #[cfg(windows)]
        let trace_handle = Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX));

        let etw_state = Arc::new(EtwState {
            target_pid: std::sync::atomic::AtomicU32::new(0),
            sess_handle: std::sync::atomic::AtomicU64::new(0),
            etw_active: AtomicBool::new(false),
            qpc_freq: query_qpc_freq(),
            inner: Mutex::new(EtwFramesInner {
                active_pid: 0,
                dxgi: FrameStream {
                    deltas: VecDeque::with_capacity(320),
                    ..Default::default()
                },
                dxgkrnl: FrameStream {
                    deltas: VecDeque::with_capacity(320),
                    ..Default::default()
                },
            }),
        });

        #[cfg(windows)]
        {
            let etw_bg = Arc::clone(&etw_state);
            let stop_etw = Arc::clone(&stop_flag);
            let th_bg = Arc::clone(&trace_handle);
            std::thread::spawn(move || {
                run_dxgi_etw_consumer(etw_bg, stop_etw, th_bg);
            });
        }

        let snap_bg = Arc::clone(&snapshot);
        let stop_bg = Arc::clone(&stop_flag);
        let pid_bg = Arc::clone(&target_pid);
        let active_bg = Arc::clone(&active_consumer);
        let etw_pub = Arc::clone(&etw_state);

        std::thread::spawn(move || {
            run_fps_loop(snap_bg, stop_bg, pid_bg, active_bg, etw_pub);
        });

        Self {
            snapshot,
            stop_flag,
            target_pid,
            active_consumer,
            #[cfg(windows)]
            trace_handle,
        }
    }

    pub fn set_active(&self, active: bool) {
        self.active_consumer.store(active, Ordering::Relaxed);
    }

    pub fn set_target_pid(&self, pid: u32) {
        let prev = self.target_pid.swap(pid, Ordering::Relaxed);
        if prev != pid {
            if let Ok(mut g) = self.snapshot.lock() {
                g.history_ms.clear();
                g.fps = 0.0;
                g.fps_1pct_low = 0.0;
                g.frametime_ms = 0.0;
            }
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
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Diagnostics::Etw::{
                CloseTrace, ControlTraceW, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_PROPERTIES,
                PROCESSTRACE_HANDLE,
            };
            let h = self.trace_handle.swap(u64::MAX, Ordering::Relaxed);
            if h != u64::MAX {
                let _ = CloseTrace(PROCESSTRACE_HANDLE { Value: h });
            }
            let name_w = to_wide_null("GGOptFpsTrace");
            let prop_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name_w.len() * 2 + 64;
            let mut buf = vec![0u8; prop_size];
            let props = &mut *(buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
            props.Wnode.BufferSize = prop_size as u32;
            props.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
            let _ = ControlTraceW(
                windows_sys::Win32::System::Diagnostics::Etw::CONTROLTRACE_HANDLE { Value: 0 },
                name_w.as_ptr(),
                props,
                EVENT_TRACE_CONTROL_STOP,
            );
        }
    }
}

fn query_qpc_freq() -> f64 {
    #[cfg(windows)]
    unsafe {
        let mut f = 1i64;
        windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&mut f);
        (f.max(1)) as f64
    }
    #[cfg(not(windows))]
    {
        10_000_000.0
    }
}

#[cfg(windows)]
fn flush_etw_session(sess_handle: u64) {
    if sess_handle == 0 {
        return;
    }
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Etw::{
            ControlTraceW, CONTROLTRACE_HANDLE, EVENT_TRACE_CONTROL_FLUSH, EVENT_TRACE_PROPERTIES,
            WNODE_FLAG_TRACED_GUID,
        };
        let mut buf = [0u64; 128];
        let buf_bytes = buf.len() * std::mem::size_of::<u64>();
        let props = &mut *(buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
        props.Wnode.BufferSize = buf_bytes as u32;
        props.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        props.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE { Value: sess_handle },
            std::ptr::null(),
            props,
            EVENT_TRACE_CONTROL_FLUSH,
        );
    }
}

#[cfg(windows)]
fn run_dxgi_etw_consumer(
    etw_state: Arc<EtwState>,
    stop_flag: Arc<AtomicBool>,
    trace_handle_store: Arc<std::sync::atomic::AtomicU64>,
) {
    use windows_sys::core::GUID;
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_SUCCESS};
    use windows_sys::Win32::System::Diagnostics::Etw::{
        CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW,
        CONTROLTRACE_HANDLE, EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD,
        EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES,
        EVENT_TRACE_REAL_TIME_MODE, PROCESSTRACE_HANDLE, PROCESS_TRACE_MODE_EVENT_RECORD,
        PROCESS_TRACE_MODE_REAL_TIME, TRACE_LEVEL_INFORMATION, WNODE_FLAG_TRACED_GUID,
    };

    const DXGI_GUID: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
    const D3D9_GUID: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);
    const DXGKRNL_GUID: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);

    #[inline]
    fn guid_eq(a: GUID, b: GUID) -> bool {
        a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
    }

    unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
        if record.is_null() {
            return;
        }
        let rec = &*record;
        let ctx_ptr = rec.UserContext as *const EtwState;
        if ctx_ptr.is_null() {
            return;
        }
        let state = &*ctx_ptr;
        let target_pid = state.target_pid.load(Ordering::Relaxed);
        if target_pid == 0 || rec.EventHeader.ProcessId != target_pid {
            return;
        }

        let id = rec.EventHeader.EventDescriptor.Id;
        let prov = rec.EventHeader.ProviderId;
        let is_dxgi_or_d3d9 = (guid_eq(prov, DXGI_GUID) && matches!(id, 42 | 55))
            || (guid_eq(prov, D3D9_GUID) && id == 1);
        let is_dxgkrnl = guid_eq(prov, DXGKRNL_GUID) && id == 184;
        if !is_dxgi_or_d3d9 && !is_dxgkrnl {
            return;
        }

        let qpc = rec.EventHeader.TimeStamp;
        let now = Instant::now();
        if let Ok(mut g) = state.inner.try_lock() {
            if g.active_pid != target_pid {
                g.active_pid = target_pid;
                g.dxgi.reset();
                g.dxgkrnl.reset();
            }
            if is_dxgi_or_d3d9 {
                g.dxgi.record(qpc, now, state.qpc_freq);
            } else {
                g.dxgkrnl.record(qpc, now, state.qpc_freq);
            }
        }
    }

    unsafe {
        let mut name_w = to_wide_null("GGOptFpsTrace");
        let prop_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name_w.len() * 2 + 64;
        let mut prop_buf = vec![0u8; prop_size];

        // Clean any stale leftover session
        {
            let props = &mut *(prop_buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
            props.Wnode.BufferSize = prop_size as u32;
            props.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
            let _ = ControlTraceW(
                CONTROLTRACE_HANDLE { Value: 0 },
                name_w.as_ptr(),
                props,
                EVENT_TRACE_CONTROL_STOP,
            );
        }

        prop_buf.fill(0);
        let props = &mut *(prop_buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
        props.Wnode.BufferSize = prop_size as u32;
        props.Wnode.ClientContext = 1; // QPC timestamps
        props.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        props.BufferSize = 8; // Small 8KB buffers flush quickly across kernel ETW boundaries
        props.MinimumBuffers = 2;
        props.MaximumBuffers = 16;
        props.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        props.FlushTimer = 1;
        props.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;

        let mut sess_handle = CONTROLTRACE_HANDLE { Value: 0 };
        let mut rc = StartTraceW(&mut sess_handle, name_w.as_ptr(), props);
        if rc == ERROR_ALREADY_EXISTS {
            let _ = ControlTraceW(
                CONTROLTRACE_HANDLE { Value: 0 },
                name_w.as_ptr(),
                props,
                EVENT_TRACE_CONTROL_STOP,
            );
            std::ptr::write_bytes(prop_buf.as_mut_ptr(), 0, prop_size);
            let props_reset = &mut *(prop_buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
            props_reset.Wnode.BufferSize = prop_size as u32;
            props_reset.Wnode.ClientContext = 1;
            props_reset.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            props_reset.BufferSize = 8;
            props_reset.MinimumBuffers = 2;
            props_reset.MaximumBuffers = 16;
            props_reset.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
            props_reset.FlushTimer = 1;
            props_reset.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
            sess_handle = CONTROLTRACE_HANDLE { Value: 0 };
            rc = StartTraceW(&mut sess_handle, name_w.as_ptr(), props_reset);
        }
        if rc != ERROR_SUCCESS || sess_handle.Value == 0 {
            return;
        }
        etw_state
            .sess_handle
            .store(sess_handle.Value, Ordering::Relaxed);
        etw_state.etw_active.store(true, Ordering::Relaxed);

        let _ = EnableTraceEx2(
            sess_handle,
            &DXGI_GUID,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            TRACE_LEVEL_INFORMATION as u8,
            0,
            0,
            0,
            std::ptr::null(),
        );
        let _ = EnableTraceEx2(
            sess_handle,
            &D3D9_GUID,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            TRACE_LEVEL_INFORMATION as u8,
            0,
            0,
            0,
            std::ptr::null(),
        );
        let _ = EnableTraceEx2(
            sess_handle,
            &DXGKRNL_GUID,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            TRACE_LEVEL_INFORMATION as u8,
            0x40,
            0,
            0,
            std::ptr::null(),
        );

        let ctx_raw = Arc::into_raw(Arc::clone(&etw_state));
        let mut logfile: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
        logfile.LoggerName = name_w.as_mut_ptr();
        logfile.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        logfile.Anonymous2.EventRecordCallback = Some(on_event);
        logfile.Context = ctx_raw as *mut _;

        let trace_h = OpenTraceW(&mut logfile);
        if trace_h.Value != u64::MAX && trace_h.Value != 0 {
            trace_handle_store.store(trace_h.Value, Ordering::Relaxed);
            let handles = [trace_h];
            let _ = ProcessTrace(handles.as_ptr(), 1, std::ptr::null(), std::ptr::null());
            let old = trace_handle_store.swap(u64::MAX, Ordering::Relaxed);
            if old != u64::MAX {
                let _ = CloseTrace(PROCESSTRACE_HANDLE { Value: old });
            }
        }
        etw_state.etw_active.store(false, Ordering::Relaxed);
        etw_state.sess_handle.store(0, Ordering::Relaxed);
        let _ = Arc::from_raw(ctx_raw);
        let _ = stop_flag.load(Ordering::Relaxed);
        let _ = ControlTraceW(sess_handle, std::ptr::null(), props, EVENT_TRACE_CONTROL_STOP);
    }
}

fn run_fps_loop(
    snap_bg: Arc<Mutex<FpsSnapshot>>,
    stop_bg: Arc<AtomicBool>,
    target_pid: Arc<std::sync::atomic::AtomicU32>,
    active_consumer: Arc<AtomicBool>,
    etw_state: Arc<EtwState>,
) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows_sys::Win32::System::Performance::QueryPerformanceFrequency;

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

        let mut prev_vblank_qpc: u64 = 0;
        let mut prev_c_refresh: u64 = 0;
        let mut last_dwm_present = Instant::now();
        let mut dwm_deltas: VecDeque<f32> = VecDeque::with_capacity(96);
        let mut last_flush = Instant::now();
        let mut last_graph_tick = Instant::now();
        let mut last_metrics_tick = Instant::now() - Duration::from_millis(300);
        let mut last_dxgi_seq = 0u64;
        let mut last_dxgkrnl_seq = 0u64;
        let mut cached_metrics: (f32, f32, f32, FpsSource) =
            (0.0, 0.0, 0.0, FpsSource::DwmCompositor);
        let mut prev_pid = 0u32;
        let mut pid_bound_at = Instant::now();
        let mut etw_seen_for_pid = false;

        while !stop_bg.load(Ordering::Relaxed) {
            let pid = target_pid.load(Ordering::Relaxed);
            let consumer_on = active_consumer.load(Ordering::Relaxed);
            if pid == 0 && !consumer_on {
                etw_state.target_pid.store(0, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            etw_state.target_pid.store(pid, Ordering::Relaxed);
            if pid != prev_pid {
                prev_pid = pid;
                pid_bound_at = Instant::now();
                etw_seen_for_pid = false;
                prev_c_refresh = 0;
                prev_vblank_qpc = 0;
                dwm_deltas.clear();
                last_dwm_present = Instant::now();
                cached_metrics = (0.0, 0.0, 0.0, FpsSource::DxgiEtw);
                last_metrics_tick = Instant::now() - Duration::from_millis(300);
            }

            let etw_active = etw_state.etw_active.load(Ordering::Relaxed);

            // Calm 250ms ETW buffer flush cuts kernel trace lag without causing micro-stutters
            if pid != 0 && etw_active && last_flush.elapsed() >= Duration::from_millis(250) {
                last_flush = Instant::now();
                let sh = etw_state.sess_handle.load(Ordering::Relaxed);
                if sh != 0 {
                    flush_etw_session(sh);
                }
            }

            let etw_fallback_to_dwm =
                pid != 0 && etw_active && !etw_seen_for_pid && pid_bound_at.elapsed() >= Duration::from_millis(1500);

            // DWM composition fallback when ETW is inactive, no PID is bound, or OpenGL/launcher PID produces no ETW frames
            if (!etw_active || pid == 0 || etw_fallback_to_dwm) && get_timing.is_some() {
                if let Some(timing_fn) = get_timing {
                    let mut info: DwmTimingInfo = std::mem::zeroed();
                    info.cb_size = std::mem::size_of::<DwmTimingInfo>() as u32;
                    let mut hr = timing_fn(0, &mut info);
                    if hr != 0 {
                        info.cb_size = 284;
                        hr = timing_fn(0, &mut info);
                    }
                    if hr == 0 {
                        if prev_c_refresh > 0
                            && info.c_refresh > prev_c_refresh
                            && info.qpc_vblank > prev_vblank_qpc
                        {
                            let df = info.c_refresh - prev_c_refresh;
                            let dq = info.qpc_vblank - prev_vblank_qpc;
                            let per_frame_ms =
                                ((dq as f64 * 1000.0 / freq_f) / df as f64) as f32;
                            if per_frame_ms.is_finite() {
                                let clamped = per_frame_ms.clamp(0.4, 250.0);
                                for _ in 0..df.min(8) {
                                    if dwm_deltas.len() >= 96 {
                                        dwm_deltas.pop_front();
                                    }
                                    dwm_deltas.push_back(clamped);
                                }
                                last_dwm_present = Instant::now();
                            }
                        }
                        prev_c_refresh = info.c_refresh;
                        prev_vblank_qpc = info.qpc_vblank;
                    }
                }
            }

            // ~22Hz (45ms) calm MangoHud graph pacing (~4.3s over 96 points) + 4Hz (250ms) numeric cadence
            if last_graph_tick.elapsed() >= Duration::from_millis(45) {
                last_graph_tick = Instant::now();
                let due_metrics = last_metrics_tick.elapsed() >= Duration::from_millis(250);
                if due_metrics {
                    last_metrics_tick = Instant::now();
                }

                let mut graph_bucket_sample: Option<f32> = None;

                if pid != 0 && etw_active {
                    if let Ok(mut g) = etw_state.inner.lock() {
                        let now = Instant::now();
                        g.dxgi.prune_old(now, Duration::from_millis(2500));
                        g.dxgkrnl.prune_old(now, Duration::from_millis(2500));

                        let use_dxgi = g.active_pid == pid
                            && g.dxgi.is_recent(now, Duration::from_millis(1200));
                        let use_dxgkrnl = !use_dxgi
                            && g.active_pid == pid
                            && g.dxgkrnl.is_recent(now, Duration::from_millis(1200));

                        let (active_source, chosen) = if use_dxgi {
                            (FpsSource::DxgiEtw, Some((&mut g.dxgi, &mut last_dxgi_seq)))
                        } else if use_dxgkrnl {
                            (
                                FpsSource::DxgKrnlEtw,
                                Some((&mut g.dxgkrnl, &mut last_dxgkrnl_seq)),
                            )
                        } else if g.active_pid == pid && !g.dxgi.deltas.is_empty() {
                            (FpsSource::DxgiEtw, Some((&mut g.dxgi, &mut last_dxgi_seq)))
                        } else if g.active_pid == pid && !g.dxgkrnl.deltas.is_empty() {
                            (
                                FpsSource::DxgKrnlEtw,
                                Some((&mut g.dxgkrnl, &mut last_dxgkrnl_seq)),
                            )
                        } else {
                            (FpsSource::DxgiEtw, None)
                        };

                        if let Some((stream, last_seq)) = chosen {
                            etw_seen_for_pid = true;
                            let avail = (stream.seq.wrapping_sub(*last_seq) as usize)
                                .min(stream.deltas.len());
                            if avail > 0 {
                                let skip = stream.deltas.len().saturating_sub(avail);
                                let mut sum = 0.0_f32;
                                let mut peak = 0.0_f32;
                                let mut cnt = 0usize;
                                for (_, ms) in stream.deltas.iter().skip(skip) {
                                    sum += *ms;
                                    if *ms > peak {
                                        peak = *ms;
                                    }
                                    cnt += 1;
                                }
                                *last_seq = stream.seq;
                                if cnt > 0 {
                                    let avg = sum / cnt as f32;
                                    graph_bucket_sample = Some(if peak > avg * 1.35 {
                                        peak
                                    } else {
                                        avg
                                    });
                                }
                            }

                            if due_metrics {
                                let stall_ms = stream
                                    .last_present
                                    .map(|lp| lp.elapsed().as_secs_f32() * 1000.0)
                                    .unwrap_or(9999.0);
                                let win_500: Vec<f32> = stream
                                    .deltas
                                    .iter()
                                    .filter(|(ts, _)| {
                                        now.saturating_duration_since(*ts)
                                            <= Duration::from_millis(500)
                                    })
                                    .map(|(_, ms)| *ms)
                                    .collect();
                                let avg_slice: Vec<f32> = if win_500.len() >= 3 {
                                    win_500
                                } else {
                                    stream.deltas.iter().map(|(_, ms)| *ms).collect()
                                };
                                let win_2000: Vec<f32> = stream
                                    .deltas
                                    .iter()
                                    .filter(|(ts, _)| {
                                        now.saturating_duration_since(*ts)
                                            <= Duration::from_millis(2000)
                                    })
                                    .map(|(_, ms)| *ms)
                                    .collect();

                                let (fps, _, avg_ms) =
                                    compute_fps_with_stall_decay(&avg_slice, stall_ms);
                                let (_, mut low1, _) =
                                    compute_fps_with_stall_decay(&win_2000, stall_ms);
                                if low1 > fps {
                                    low1 = fps;
                                }
                                cached_metrics = (fps, low1, avg_ms, active_source);
                            }
                        } else if due_metrics && !etw_fallback_to_dwm {
                            cached_metrics = (0.0, 0.0, 0.0, active_source);
                        } else if due_metrics && etw_fallback_to_dwm {
                            let slice: Vec<f32> = dwm_deltas.iter().copied().collect();
                            let stall_ms = last_dwm_present.elapsed().as_secs_f32() * 1000.0;
                            let (f, l1, cm) = compute_fps_with_stall_decay(&slice, stall_ms);
                            cached_metrics = (f, l1, cm, FpsSource::DwmCompositor);
                        }
                    }
                } else if due_metrics {
                    let slice: Vec<f32> = dwm_deltas.iter().copied().collect();
                    let stall_ms = last_dwm_present.elapsed().as_secs_f32() * 1000.0;
                    let (f, l1, cm) = compute_fps_with_stall_decay(&slice, stall_ms);
                    cached_metrics = (f, l1, cm, FpsSource::DwmCompositor);
                }

                if let Ok(mut g) = snap_bg.lock() {
                    g.fps = cached_metrics.0;
                    g.fps_1pct_low = cached_metrics.1;
                    g.frametime_ms = cached_metrics.2;
                    g.source = cached_metrics.3;
                    if pid != 0 && etw_active && !etw_fallback_to_dwm {
                        if let Some(ms) = graph_bucket_sample {
                            if g.history_ms.len() >= 96 {
                                g.history_ms.pop_front();
                            }
                            g.history_ms.push_back(ms);
                        }
                    } else if let Some(&last_dwm) = dwm_deltas.back() {
                        if g.history_ms.len() >= 96 {
                            g.history_ms.pop_front();
                        }
                        g.history_ms.push_back(last_dwm);
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(80));
        }

        if !h_dwm.is_null() {
            FreeLibrary(h_dwm);
        }
    }

    #[cfg(not(windows))]
    {
        let _ = (target_pid, etw_state);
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
        let (avg, low1, avg_ms) = compute_fps_metrics(&frames);
        assert!(avg > 110.0 && avg < 120.0);
        assert!(low1 <= 52.0);
        let expected_ms = 1000.0 / avg;
        assert!((avg_ms - expected_ms).abs() < 0.05);
    }

    #[test]
    fn stutter_decay_drops_fps_when_presents_stall() {
        let frames = vec![8.33_f32; 30]; // ~120 FPS normal
        // Normal <500ms interval with active 50ms ETW flush must NOT drop steady FPS
        let (fps_batch, _, _) = compute_fps_with_stall_decay(&frames, 450.0);
        assert!(fps_batch > 115.0);

        // Genuine 1.0s stall drops smoothly to ~1.0 FPS
        let (fps_stall, low_stall, ms_stall) = compute_fps_with_stall_decay(&frames, 1000.0);
        assert!((fps_stall - 1.0).abs() < 0.05);
        assert!((low_stall - 1.0).abs() < 0.05);
        assert!((ms_stall - 1000.0).abs() < 0.05);

        // Full >=2.0s freeze reports 0 FPS and 0ms
        let (fps_freeze, _, ms_freeze) = compute_fps_with_stall_decay(&frames, 2100.0);
        assert_eq!(fps_freeze, 0.0);
        assert_eq!(ms_freeze, 0.0);
    }
}
