use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Live metrics fed to the lightweight Win32 native FPS overlay.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OverlayMetrics {
    pub fps: u32,
    pub fps_1pct: u32,
    pub frametime_ms: f32,
    pub gpu_pct: u32,
    pub gpu_temp_c: u32,
    pub cpu_pct: u32,
    pub ram_used_gb: f32,
}

type MetricsProvider = Arc<dyn Fn() -> OverlayMetrics + Send + Sync + 'static>;
type VisibilityCallback = Arc<dyn Fn(bool) + Send + Sync + 'static>;

/// Ultra-lightweight Win32 GDI native HUD overlay that runs on its own OS thread,
/// completely independent of the Tauri WebView2 window. Works seamlessly when the
/// main app is minimized or hidden to the system tray, uses 0% 3D GPU, and draws
/// only when text changes (max 4 Hz).
pub struct NativeOverlayService {
    enabled: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    on_toggle: Arc<Mutex<Option<VisibilityCallback>>>,
    #[cfg(windows)]
    hwnd: Arc<std::sync::atomic::AtomicIsize>,
}

impl NativeOverlayService {
    pub fn start(provider: MetricsProvider, on_toggle: Option<VisibilityCallback>) -> Self {
        let enabled = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let on_toggle_arc = Arc::new(Mutex::new(on_toggle));
        #[cfg(windows)]
        let hwnd_store = Arc::new(std::sync::atomic::AtomicIsize::new(0));

        #[cfg(windows)]
        {
            let en_bg = Arc::clone(&enabled);
            let stop_bg = Arc::clone(&stop_flag);
            let toggle_bg = Arc::clone(&on_toggle_arc);
            let hwnd_bg = Arc::clone(&hwnd_store);
            let _ = std::thread::Builder::new()
                .name("gg-opt-native-overlay".to_string())
                .spawn(move || {
                    run_overlay_window_thread(en_bg, stop_bg, provider, toggle_bg, hwnd_bg);
                });
        }

        #[cfg(not(windows))]
        let _ = provider;

        Self {
            enabled,
            stop_flag,
            on_toggle: on_toggle_arc,
            #[cfg(windows)]
            hwnd: hwnd_store,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, on: bool) {
        let prev = self.enabled.swap(on, Ordering::Relaxed);
        if prev != on {
            if let Ok(g) = self.on_toggle.lock() {
                if let Some(cb) = g.as_ref() {
                    cb(on);
                }
            }
        }
        #[cfg(windows)]
        {
            let h = self.hwnd.load(Ordering::Relaxed);
            if h != 0 {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        h as windows_sys::Win32::Foundation::HWND,
                        WM_OVERLAY_SYNC,
                        if on { 1 } else { 0 },
                        0,
                    );
                }
            }
        }
    }

    pub fn toggle(&self) -> bool {
        let next = !self.is_enabled();
        self.set_enabled(next);
        next
    }
}

impl Drop for NativeOverlayService {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        #[cfg(windows)]
        {
            let h = self.hwnd.load(Ordering::Relaxed);
            if h != 0 {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                        h as windows_sys::Win32::Foundation::HWND,
                        windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                        0,
                        0,
                    );
                }
            }
        }
    }
}

#[cfg(windows)]
const WM_OVERLAY_SYNC: u32 = 0x8000 + 42;
#[cfg(windows)]
const WM_HOTKEY: u32 = 0x0312;
#[cfg(windows)]
const HOTKEY_ID_TOGGLE: i32 = 0x4747;
#[cfg(windows)]
const TIMER_ID_REFRESH: usize = 1;
#[cfg(windows)]
const OVERLAY_W: i32 = 430;
#[cfg(windows)]
const OVERLAY_H: i32 = 34;

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn RegisterHotKey(
        hwnd: windows_sys::Win32::Foundation::HWND,
        id: i32,
        fs_modifiers: u32,
        vk: u32,
    ) -> i32;
    fn UnregisterHotKey(hwnd: windows_sys::Win32::Foundation::HWND, id: i32) -> i32;
    fn SetWindowDisplayAffinity(
        hwnd: windows_sys::Win32::Foundation::HWND,
        dw_affinity: u32,
    ) -> i32;
}

#[cfg(windows)]
struct OverlayWinCtx {
    enabled: Arc<AtomicBool>,
    provider: MetricsProvider,
    on_toggle: Arc<Mutex<Option<VisibilityCallback>>>,
    last_text: String,
    visible: bool,
    font: windows_sys::Win32::Graphics::Gdi::HFONT,
}

#[cfg(windows)]
fn format_overlay_line(m: &OverlayMetrics) -> String {
    let mut parts = Vec::with_capacity(5);
    if m.fps > 0 {
        parts.push(format!("FPS {}", m.fps));
        if m.fps_1pct > 0 {
            parts.push(format!("1% {}", m.fps_1pct));
        }
        if m.frametime_ms > 0.1 {
            parts.push(format!("{:.1}ms", m.frametime_ms));
        }
    } else {
        parts.push("FPS --".to_string());
    }
    if m.gpu_temp_c > 0 {
        parts.push(format!("GPU {}% {}C", m.gpu_pct, m.gpu_temp_c));
    } else if m.gpu_pct > 0 {
        parts.push(format!("GPU {}%", m.gpu_pct));
    }
    parts.push(format!("CPU {}%", m.cpu_pct));
    if m.ram_used_gb > 0.1 {
        parts.push(format!("RAM {:.1}G", m.ram_used_gb));
    }
    parts.join("  |  ")
}

#[cfg(windows)]
fn run_overlay_window_thread(
    enabled: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    provider: MetricsProvider,
    on_toggle: Arc<Mutex<Option<VisibilityCallback>>>,
    hwnd_store: Arc<std::sync::atomic::AtomicIsize>,
) {
    use crate::to_wide_null;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontW, DeleteObject, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DEFAULT_PITCH,
        FF_DONTCARE, OUT_DEFAULT_PRECIS,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer,
        RegisterClassExW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, TranslateMessage, GWLP_USERDATA, HWND_TOPMOST, LWA_ALPHA, MSG,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, WNDCLASSEXW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide_null("GGOptNativeFpsOverlay");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(overlay_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let ex_style = WS_EX_TOPMOST
            | WS_EX_TRANSPARENT
            | WS_EX_LAYERED
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;

        let title = to_wide_null("GG-OPT FPS");
        let hwnd: HWND = CreateWindowExW(
            ex_style,
            cls_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            18,
            18,
            OVERLAY_W,
            OVERLAY_H,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        // Semi-transparent obsidian bar (no DWM blur, 0% 3D GPU cost)
        let _ = SetLayeredWindowAttributes(hwnd, 0, 226, LWA_ALPHA);
        // Exclude FPS overlay from Windows screenshots (Win+Shift+S / WDA_EXCLUDEFROMCAPTURE = 0x11)
        let _ = SetWindowDisplayAffinity(hwnd, 0x0000_0011);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            18,
            18,
            OVERLAY_W,
            OVERLAY_H,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        );
        ShowWindow(hwnd, SW_HIDE);

        let font_name = to_wide_null("Consolas");
        let font = CreateFontW(
            -14,
            0,
            0,
            0,
            700, // FW_BOLD
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            0,
            CLEARTYPE_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            font_name.as_ptr(),
        );

        let ctx = Box::new(OverlayWinCtx {
            enabled,
            provider,
            on_toggle,
            last_text: "FPS --  |  CPU 0%".to_string(),
            visible: false,
            font,
        });
        let ctx_ptr = Box::into_raw(ctx);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);
        hwnd_store.store(hwnd as isize, Ordering::Relaxed);

        // Global hotkey: Alt + F9 (MOD_ALT = 0x0001, VK_F9 = 0x78)
        let _ = RegisterHotKey(hwnd, HOTKEY_ID_TOGGLE, 0x0001, 0x78);

        let mut msg: MSG = std::mem::zeroed();
        while !stop_flag.load(Ordering::Relaxed) && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnregisterHotKey(hwnd, HOTKEY_ID_TOGGLE);
        let _ = KillTimer(hwnd, TIMER_ID_REFRESH);
        hwnd_store.store(0, Ordering::Relaxed);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
        let boxed = Box::from_raw(ctx_ptr);
        if !boxed.font.is_null() {
            DeleteObject(boxed.font as _);
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn overlay_wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
        InvalidateRect, Rectangle, SelectObject, SetBkMode, SetTextColor, DT_LEFT, DT_SINGLELINE,
        DT_VCENTER, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetClientRect, GetWindowLongPtrW, KillTimer, PostQuitMessage, SetTimer,
        SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_PAINT,
        WM_TIMER,
    };

    let ctx_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayWinCtx;

    match msg {
        WM_OVERLAY_SYNC => {
            if !ctx_ptr.is_null() {
                let ctx = &mut *ctx_ptr;
                let want_on = wparam != 0;
                if want_on && !ctx.visible {
                    ctx.visible = true;
                    let m = (ctx.provider)();
                    ctx.last_text = format_overlay_line(&m);
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                    SetTimer(hwnd, TIMER_ID_REFRESH, 250, None);
                } else if !want_on && ctx.visible {
                    ctx.visible = false;
                    let _ = KillTimer(hwnd, TIMER_ID_REFRESH);
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
            0
        }
        WM_HOTKEY => {
            if wparam as i32 == HOTKEY_ID_TOGGLE && !ctx_ptr.is_null() {
                let ctx = &mut *ctx_ptr;
                let next = !ctx.enabled.load(Ordering::Relaxed);
                ctx.enabled.store(next, Ordering::Relaxed);
                if let Ok(g) = ctx.on_toggle.lock() {
                    if let Some(cb) = g.as_ref() {
                        cb(next);
                    }
                }
                overlay_wnd_proc(hwnd, WM_OVERLAY_SYNC, if next { 1 } else { 0 }, 0);
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ID_REFRESH && !ctx_ptr.is_null() {
                let ctx = &mut *ctx_ptr;
                if !ctx.enabled.load(Ordering::Relaxed) {
                    ctx.visible = false;
                    let _ = KillTimer(hwnd, TIMER_ID_REFRESH);
                    ShowWindow(hwnd, SW_HIDE);
                    return 0;
                }
                let m = (ctx.provider)();
                let next_text = format_overlay_line(&m);
                if next_text != ctx.last_text {
                    ctx.last_text = next_text;
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() && !ctx_ptr.is_null() {
                let ctx = &*ctx_ptr;
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut rc);

                // Obsidian background #0B0914 (BGR: 0x14090B) + violet border #7C3AED (BGR: 0xED3A7C)
                let bg_brush = CreateSolidBrush(0x0014_090B);
                let border_pen = CreatePen(PS_SOLID as i32, 1, 0x00ED_3A7C);
                FillRect(hdc, &rc, bg_brush);
                let old_pen = SelectObject(hdc, border_pen as _);
                let old_brush = SelectObject(hdc, bg_brush as _);
                Rectangle(hdc, rc.left, rc.top, rc.right, rc.bottom);

                // Left accent bar #8B5CF6 (BGR: 0xF65C8B)
                let accent_brush = CreateSolidBrush(0x00F6_5C8B);
                let accent_rc = RECT {
                    left: 1,
                    top: 1,
                    right: 4,
                    bottom: rc.bottom - 1,
                };
                FillRect(hdc, &accent_rc, accent_brush);

                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, 0x00F5_F3FF); // Crisp off-white
                let old_font = if !ctx.font.is_null() {
                    SelectObject(hdc, ctx.font as _)
                } else {
                    std::ptr::null_mut()
                };

                let mut text_rc = RECT {
                    left: 12,
                    top: 0,
                    right: rc.right - 8,
                    bottom: rc.bottom,
                };
                let wide: Vec<u16> = ctx.last_text.encode_utf16().collect();
                DrawTextW(
                    hdc,
                    wide.as_ptr(),
                    wide.len() as i32,
                    &mut text_rc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );

                if !old_font.is_null() {
                    SelectObject(hdc, old_font);
                }
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
                DeleteObject(accent_brush as _);
                DeleteObject(border_pen as _);
                DeleteObject(bg_brush as _);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
