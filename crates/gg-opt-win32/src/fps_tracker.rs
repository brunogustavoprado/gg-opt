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

pub fn foreground_window_game(known_game_exes: &[String]) -> Option<String> {
    foreground_window_game_with_pid(known_game_exes).map(|(name, _)| name)
}

/// Returns `(exe_name, pid)` if the foreground window belongs to a known game
/// (from installed library/watchlist) or a non-desktop/non-browser fullscreen app.
pub fn foreground_window_game_with_pid(known_game_exes: &[String]) -> Option<(String, u32)> {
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
            return Some((exe_name, pid));
        }

        // Heuristic: fullscreen exclusive/borderless non-shell app
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut wr) != 0 {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(800);
            let sh = GetSystemMetrics(SM_CYSCREEN).max(600);
            if (wr.right - wr.left) >= sw - 8 && (wr.bottom - wr.top) >= sh - 8 {
                return Some((exe_name, pid));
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

/// Applies stall/freeze decay only when no Present/frame event arrives across >2.2s
/// (exceeds Windows ETW's 1-second kernel buffer flush cadence so steady FPS never oscillates to 1).
pub fn compute_fps_with_stall_decay(frame_deltas_ms: &[f32], stall_elapsed_ms: f32) -> (f32, f32, f32) {
    let (mut fps, mut low1, mut cur_ms) = compute_fps_metrics(frame_deltas_ms);
    if stall_elapsed_ms > 2200.0 {
        if stall_elapsed_ms >= 3500.0 {
            return (0.0, 0.0, stall_elapsed_ms.min(999.9));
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
    #[cfg(windows)]
    trace_handle: Arc<std::sync::atomic::AtomicU64>,
}

struct EtwState {
    target_pid: std::sync::atomic::AtomicU32,
    qpc_freq: f64,
    inner: Mutex<EtwFramesInner>,
}

struct EtwFramesInner {
    active_pid: u32,
    last_qpc: i64,
    last_present: Option<Instant>,
    seq: u64,
    deltas: VecDeque<(Instant, f32)>,
}

impl FpsTrackerService {
    pub fn start() -> Self {
        let snapshot = Arc::new(Mutex::new(FpsSnapshot::default()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let target_pid = Arc::new(std::sync::atomic::AtomicU32::new(0));
        #[cfg(windows)]
        let trace_handle = Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX));

        let etw_state = Arc::new(EtwState {
            target_pid: std::sync::atomic::AtomicU32::new(0),
            qpc_freq: query_qpc_freq(),
            inner: Mutex::new(EtwFramesInner {
                active_pid: 0,
                last_qpc: 0,
                last_present: None,
                seq: 0,
                deltas: VecDeque::with_capacity(240),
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
        let etw_pub = Arc::clone(&etw_state);

        std::thread::spawn(move || {
            run_fps_loop(snap_bg, stop_bg, pid_bg, etw_pub);
        });

        Self {
            snapshot,
            stop_flag,
            target_pid,
            #[cfg(windows)]
            trace_handle,
        }
    }

    pub fn set_target_pid(&self, pid: u32) {
        let prev = self.target_pid.swap(pid, Ordering::Relaxed);
        if prev != pid {
            if let Ok(mut g) = self.snapshot.lock() {
                g.history_ms.clear();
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
        let is_dxgi =
            guid_eq(rec.EventHeader.ProviderId, DXGI_GUID) && matches!(id, 42 | 45 | 55);
        let is_d3d9 = guid_eq(rec.EventHeader.ProviderId, D3D9_GUID) && id == 1;
        if !is_dxgi && !is_d3d9 {
            return;
        }

        let qpc = rec.EventHeader.TimeStamp;
        let now = Instant::now();
        if let Ok(mut g) = state.inner.lock() {
            if g.active_pid != target_pid {
                g.active_pid = target_pid;
                g.last_qpc = qpc;
                g.last_present = Some(now);
                g.deltas.clear();
                return;
            }
            if g.last_qpc > 0 && qpc > g.last_qpc {
                let delta_ms = ((qpc - g.last_qpc) as f64 * 1000.0 / state.qpc_freq) as f32;
                if (0.25..=3000.0).contains(&delta_ms) {
                    if g.deltas.len() >= 240 {
                        g.deltas.pop_front();
                    }
                    g.deltas.push_back((now, delta_ms));
                    g.seq = g.seq.wrapping_add(1);
                }
            }
            g.last_qpc = qpc;
            g.last_present = Some(now);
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
        let rc = StartTraceW(&mut sess_handle, name_w.as_ptr(), props);
        if rc != ERROR_SUCCESS && rc != ERROR_ALREADY_EXISTS {
            return;
        }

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
        let _ = Arc::from_raw(ctx_raw);
        let _ = stop_flag.load(Ordering::Relaxed);
        let _ = ControlTraceW(sess_handle, std::ptr::null(), props, EVENT_TRACE_CONTROL_STOP);
    }
}

fn run_fps_loop(
    snap_bg: Arc<Mutex<FpsSnapshot>>,
    stop_bg: Arc<AtomicBool>,
    target_pid: Arc<std::sync::atomic::AtomicU32>,
    etw_state: Arc<EtwState>,
) {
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
        let mut last_dwm_present = Instant::now();
        let mut dwm_deltas: VecDeque<f32> = VecDeque::with_capacity(90);
        let mut last_publish = Instant::now();
        let mut last_etw_seq = 0u64;

        while !stop_bg.load(Ordering::Relaxed) {
            let pid = target_pid.load(Ordering::Relaxed);
            etw_state.target_pid.store(pid, Ordering::Relaxed);

            let mut now_qpc = 0i64;
            QueryPerformanceCounter(&mut now_qpc);
            let elapsed_ms = ((now_qpc - prev_qpc).max(1) as f64 * 1000.0 / freq_f) as f32;
            prev_qpc = now_qpc;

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
                                if dwm_deltas.len() >= 90 {
                                    dwm_deltas.pop_front();
                                }
                                dwm_deltas.push_back(per_frame_ms);
                            }
                            last_dwm_present = Instant::now();
                        }
                    }
                    prev_frames = Some(cur_frames);
                }
            }

            if last_publish.elapsed() >= Duration::from_millis(65) {
                last_publish = Instant::now();

                // Prefer real per-game DXGI/D3D9 ETW Present timings when targeted and active
                let mut new_etw_samples: Vec<f32> = Vec::new();
                let mut etw_stall_ms = 0.0_f32;
                let etw_metrics = if pid != 0 {
                    etw_state.inner.lock().ok().and_then(|mut g| {
                        let now = Instant::now();
                        while let Some((ts, _)) = g.deltas.front() {
                            if g.deltas.len() > 8 && now.duration_since(*ts) > Duration::from_millis(1800) {
                                g.deltas.pop_front();
                            } else {
                                break;
                            }
                        }
                        if g.active_pid == pid && !g.deltas.is_empty() {
                            let new_cnt = (g.seq.wrapping_sub(last_etw_seq) as usize).min(g.deltas.len());
                            if new_cnt > 0 {
                                let skip = g.deltas.len().saturating_sub(new_cnt);
                                new_etw_samples.extend(g.deltas.iter().skip(skip).map(|(_, ms)| *ms));
                                last_etw_seq = g.seq;
                            }
                            let slice: Vec<f32> = g.deltas.iter().map(|(_, ms)| *ms).collect();
                            etw_stall_ms = g
                                .last_present
                                .map(|lp| lp.elapsed().as_secs_f32() * 1000.0)
                                .unwrap_or(0.0);
                            Some(compute_fps_with_stall_decay(&slice, etw_stall_ms))
                        } else {
                            None
                        }
                    })
                } else {
                    None
                };

                let (fps, low1, cur_ms, source) = if let Some((f, l1, cm)) = etw_metrics {
                    (f, l1, cm, FpsSource::DxgiEtw)
                } else {
                    let slice: Vec<f32> = dwm_deltas.iter().copied().collect();
                    let stall_ms = last_dwm_present.elapsed().as_secs_f32() * 1000.0;
                    let (f, l1, cm) = compute_fps_with_stall_decay(&slice, stall_ms);
                    (f, l1, cm, FpsSource::DwmCompositor)
                };

                if let Ok(mut g) = snap_bg.lock() {
                    g.fps = fps;
                    g.fps_1pct_low = low1;
                    g.frametime_ms = cur_ms;
                    g.source = source;
                    if source == FpsSource::DxgiEtw {
                        for ms in new_etw_samples {
                            if g.history_ms.len() >= 72 {
                                g.history_ms.pop_front();
                            }
                            g.history_ms.push_back(ms);
                        }
                        if etw_stall_ms > 2200.0 && cur_ms > 0.1 {
                            if g.history_ms.len() >= 72 {
                                g.history_ms.pop_front();
                            }
                            g.history_ms.push_back(cur_ms);
                        }
                    } else if cur_ms > 0.1 {
                        if g.history_ms.len() >= 72 {
                            g.history_ms.pop_front();
                        }
                        g.history_ms.push_back(cur_ms);
                    }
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
        let (avg, low1, latest) = compute_fps_metrics(&frames);
        assert!(avg > 110.0 && avg < 120.0);
        assert!(low1 <= 52.0);
        assert!((latest - 20.0).abs() < 0.01);
    }

    #[test]
    fn stutter_decay_drops_fps_when_presents_stall() {
        let frames = vec![8.33_f32; 30]; // ~120 FPS normal
        // Normal 1s ETW kernel buffer flush latency (~950ms) must NOT drop steady FPS to 1
        let (fps_batch, _, _) = compute_fps_with_stall_decay(&frames, 950.0);
        assert!(fps_batch > 115.0);

        // Genuine 2.5s stall drops smoothly
        let (fps_stall, low_stall, ms_stall) = compute_fps_with_stall_decay(&frames, 2500.0);
        assert!((fps_stall - 0.4).abs() < 0.05);
        assert!((low_stall - 0.4).abs() < 0.05);
        assert!((ms_stall - 2500.0).abs() < 0.05);

        // Full >3.5s freeze reports 0 FPS
        let (fps_freeze, _, _) = compute_fps_with_stall_decay(&frames, 3600.0);
        assert_eq!(fps_freeze, 0.0);
    }
}
