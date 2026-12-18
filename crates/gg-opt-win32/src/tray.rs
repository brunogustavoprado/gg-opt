use crate::to_wide_null;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    ToggleOverlay,
    ExitApp,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct NotifyIconDataW {
    pub cb_size: u32,
    pub hwnd: isize,
    pub u_id: u32,
    pub u_flags: u32,
    pub u_callback_message: u32,
    pub h_icon: isize,
    pub sz_tip: [u16; 128],
    pub dw_state: u32,
    pub dw_state_mask: u32,
    pub sz_info: [u16; 256],
    pub u_timeout_or_version: u32,
    pub sz_info_title: [u16; 64],
    pub dw_info_flags: u32,
    pub guid_item: [u8; 16],
    pub h_balloon_icon: isize,
}

impl Default for NotifyIconDataW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

pub struct SystemTrayService {
    rx: Receiver<TrayAction>,
    #[cfg(windows)]
    tray_hwnd: Arc<std::sync::atomic::AtomicIsize>,
    force_quit: Arc<std::sync::atomic::AtomicBool>,
}

impl SystemTrayService {
    pub fn start(on_wake: Box<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel();
        #[cfg(windows)]
        let tray_hwnd = Arc::new(std::sync::atomic::AtomicIsize::new(0));
        #[cfg(windows)]
        let hwnd_clone = Arc::clone(&tray_hwnd);
        let force_quit = Arc::new(std::sync::atomic::AtomicBool::new(false));
        #[cfg(windows)]
        let quit_clone = Arc::clone(&force_quit);

        #[cfg(windows)]
        std::thread::spawn(move || {
            win_tray::run_tray_loop(tx, hwnd_clone, quit_clone, Arc::from(on_wake));
        });

        #[cfg(not(windows))]
        let _ = (tx, on_wake);

        Self {
            rx,
            #[cfg(windows)]
            tray_hwnd,
            force_quit,
        }
    }

    pub fn try_recv(&self) -> Option<TrayAction> {
        self.rx.try_recv().ok()
    }

    pub fn is_force_quit(&self) -> bool {
        self.force_quit.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Drop for SystemTrayService {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            use std::sync::atomic::Ordering;
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
            let h = self.tray_hwnd.load(Ordering::Relaxed);
            if h != 0 {
                PostMessageW(h as _, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
mod win_tray {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::mpsc::Sender;
    use windows_sys::Win32::Foundation::{FreeLibrary, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LoadLibraryW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, LoadIconW, PostMessageW,
        PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, ShowWindow,
        TrackPopupMenu, TranslateMessage, IDI_APPLICATION, MF_SEPARATOR, MF_STRING, MSG,
        SW_RESTORE, SW_SHOW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE,
        WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSEXW,
    };

    const WM_TRAY_CALLBACK: u32 = WM_APP + 101;
    const WM_SHOW_EXISTING: u32 = WM_APP + 102;
    const TRAY_WND_CLASS: &str = "GGOPT_TRAY_HIDDEN_WND";
    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_DELETE: u32 = 0x0000_0002;
    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;

    const CMD_OPEN: u32 = 1001;
    const CMD_TOGGLE_HUD: u32 = 1002;
    const CMD_EXIT: u32 = 1003;

    type ShellNotifyFn = unsafe extern "system" fn(u32, *mut NotifyIconDataW) -> i32;

    struct TrayCtx {
        tx: Sender<TrayAction>,
        wake: Arc<dyn Fn() + Send + Sync>,
        force_quit: Arc<std::sync::atomic::AtomicBool>,
        wm_taskbar_created: u32,
        shell_notify: ShellNotifyFn,
        nid: NotifyIconDataW,
    }

    pub fn run_tray_loop(
        tx: Sender<TrayAction>,
        hwnd_store: Arc<AtomicIsize>,
        force_quit: Arc<std::sync::atomic::AtomicBool>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) {
        unsafe {
            let shell_w = to_wide_null("shell32.dll");
            let h_shell = LoadLibraryW(shell_w.as_ptr());
            let notify_fn: Option<ShellNotifyFn> = if !h_shell.is_null() {
                GetProcAddress(h_shell, b"Shell_NotifyIconW\0".as_ptr())
                    .map(|p| std::mem::transmute_copy(&p))
            } else {
                None
            };
            let Some(shell_notify) = notify_fn else {
                if !h_shell.is_null() {
                    FreeLibrary(h_shell);
                }
                return;
            };

            let hinst: HINSTANCE = GetModuleHandleW(std::ptr::null());
            let class_name = to_wide_null(TRAY_WND_CLASS);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: std::mem::size_of::<usize>() as i32,
                hInstance: hinst,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: std::ptr::null_mut(),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                FreeLibrary(h_shell);
                return;
            }
            hwnd_store.store(hwnd as isize, Ordering::Relaxed);

            // Allow non-elevated second launches to signal an elevated tray window via WM_SHOW_EXISTING.
            let user32_w = to_wide_null("user32.dll");
            let h_user32 = LoadLibraryW(user32_w.as_ptr());
            if !h_user32.is_null() {
                type ChangeWindowMessageFilterExFn =
                    unsafe extern "system" fn(HWND, u32, u32, *mut c_void) -> i32;
                if let Some(p) = GetProcAddress(h_user32, b"ChangeWindowMessageFilterEx\0".as_ptr()) {
                    let change_filter: ChangeWindowMessageFilterExFn = std::mem::transmute_copy(&p);
                    const MSGFLT_ALLOW: u32 = 1;
                    change_filter(hwnd, WM_SHOW_EXISTING, MSGFLT_ALLOW, std::ptr::null_mut());
                }
                FreeLibrary(h_user32);
            }

            // Load embedded executable icon (resource ID 1) or fallback to standard app icon
            let mut h_icon = LoadIconW(hinst, 1usize as *const u16);
            if h_icon.is_null() {
                h_icon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
            }

            let mut nid = NotifyIconDataW {
                cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
                hwnd: hwnd as isize,
                u_id: 1,
                u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                u_callback_message: WM_TRAY_CALLBACK,
                h_icon: h_icon as isize,
                ..Default::default()
            };
            let tip = to_wide_null("GG-OPT — Windows Performance & Gaming");
            let copy_len = tip.len().min(nid.sz_tip.len());
            nid.sz_tip[..copy_len].copy_from_slice(&tip[..copy_len]);
            shell_notify(NIM_ADD, &mut nid);

            let taskbar_w = to_wide_null("TaskbarCreated");
            let wm_taskbar_created = RegisterWindowMessageW(taskbar_w.as_ptr());

            let tray_ctx = Box::new(TrayCtx {
                tx,
                wake,
                force_quit,
                wm_taskbar_created,
                shell_notify,
                nid,
            });
            let ctx_ptr = Box::into_raw(tray_ctx);
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                -21, // GWLP_USERDATA
                ctx_ptr as isize,
            );

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let mut ctx_box = Box::from_raw(ctx_ptr);
            shell_notify(NIM_DELETE, &mut ctx_box.nid);
            drop(ctx_box);
            FreeLibrary(h_shell);
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ctx_ptr =
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, -21) as *mut TrayCtx;
        if !ctx_ptr.is_null() {
            let wm_tc = (*ctx_ptr).wm_taskbar_created;
            if wm_tc != 0 && msg == wm_tc {
                let f = (*ctx_ptr).shell_notify;
                f(NIM_ADD, &mut (*ctx_ptr).nid);
                return 0;
            }
        }
        if msg == WM_TRAY_CALLBACK {
            let event = (lparam as u32) & 0xFFFF;
            let ctx_ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, -21)
                as *mut TrayCtx;
            if !ctx_ptr.is_null() {
                let ctx = &*ctx_ptr;
                match event {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                        restore_main_hwnd();
                        let _ = ctx.tx.send(TrayAction::ShowWindow);
                        (ctx.wake)();
                    }
                    WM_RBUTTONUP => {
                        show_context_menu(hwnd, ctx);
                    }
                    _ => {}
                }
            }
            return 0;
        }
        if msg == WM_SHOW_EXISTING {
            let ctx_ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, -21)
                as *mut TrayCtx;
            restore_main_hwnd();
            if !ctx_ptr.is_null() {
                let ctx = &*ctx_ptr;
                let _ = ctx.tx.send(TrayAction::ShowWindow);
                (ctx.wake)();
            }
            return 0;
        }
        if msg == WM_CLOSE {
            DestroyWindow(hwnd);
            return 0;
        }
        if msg == WM_DESTROY {
            PostQuitMessage(0);
            return 0;
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub(super) unsafe fn restore_main_hwnd() {
        let title_w = to_wide_null("GG-OPT — Windows Performance & Optimization Suite");
        let main_hwnd = FindWindowW(std::ptr::null(), title_w.as_ptr());
        if !main_hwnd.is_null() {
            ShowWindow(main_hwnd, SW_SHOW);
            ShowWindow(main_hwnd, SW_RESTORE);
            SetForegroundWindow(main_hwnd);
        }
    }

    pub(super) unsafe fn focus_tray_window() {
        let class_w = to_wide_null(TRAY_WND_CLASS);
        let tray_hwnd = FindWindowW(class_w.as_ptr(), std::ptr::null());
        if !tray_hwnd.is_null() {
            PostMessageW(tray_hwnd, WM_SHOW_EXISTING, 0, 0);
        }
        restore_main_hwnd();
    }

    fn stop_etw_fps_trace() {
        use windows_sys::Win32::System::Diagnostics::Etw::{
            ControlTraceW, CONTROLTRACE_HANDLE, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_PROPERTIES,
        };
        let name_w = to_wide_null("GGOptFpsTrace");
        let prop_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name_w.len() * 2 + 64;
        let mut buf = vec![0u8; prop_size];
        unsafe {
            let props = &mut *(buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
            props.Wnode.BufferSize = prop_size as u32;
            props.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
            let _ = ControlTraceW(
                CONTROLTRACE_HANDLE { Value: 0 },
                name_w.as_ptr(),
                props,
                EVENT_TRACE_CONTROL_STOP,
            );
        }
    }

    unsafe fn show_context_menu(hwnd: HWND, ctx: &TrayCtx) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open_w = to_wide_null("Abrir GG-OPT");
        let hud_w = to_wide_null("Ligar / Desligar Overlay FPS");
        let exit_w = to_wide_null("Sair Completamente");

        AppendMenuW(menu, MF_STRING, CMD_OPEN as usize, open_w.as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_TOGGLE_HUD as usize, hud_w.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, CMD_EXIT as usize, exit_w.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);

        match cmd as u32 {
            CMD_OPEN => {
                restore_main_hwnd();
                let _ = ctx.tx.send(TrayAction::ShowWindow);
                (ctx.wake)();
            }
            CMD_TOGGLE_HUD => {
                let _ = ctx.tx.send(TrayAction::ToggleOverlay);
                (ctx.wake)();
            }
            CMD_EXIT => {
                ctx.force_quit
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                let _ = ctx.tx.send(TrayAction::ExitApp);
                (ctx.wake)();

                let title_w = to_wide_null("GG-OPT — Windows Performance & Optimization Suite");
                let main_hwnd = FindWindowW(std::ptr::null(), title_w.as_ptr());
                if !main_hwnd.is_null() {
                    PostMessageW(main_hwnd, WM_CLOSE, 0, 0);
                }

                // Destroy the tray window immediately so GetMessageW exits and Shell_NotifyIconW(NIM_DELETE) runs cleanly.
                DestroyWindow(hwnd);

                // Fallback watchdog: if eframe/winit does not pump WM_CLOSE while hidden,
                // stop the ETW trace session and terminate the process cleanly.
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    stop_etw_fps_trace();
                    std::process::exit(0);
                });
            }
            _ => {}
        }
    }

    #[allow(dead_code)]
    fn _unused_void(_: *mut c_void) {}
}

pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: isize,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.handle != 0 {
            unsafe {
                let _ = windows_sys::Win32::Foundation::CloseHandle(self.handle as _);
            }
        }
    }
}

/// Acquires the process-wide single-instance mutex (`Local\GG_OPT_SINGLE_INSTANCE_MUTEX`).
/// Returns `None` if another GG-OPT instance is already running.
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{
            CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS,
        };
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let name_w = to_wide_null("Local\\GG_OPT_SINGLE_INSTANCE_MUTEX");
        let handle = CreateMutexW(std::ptr::null(), 0, name_w.as_ptr());
        let err = GetLastError();
        if handle.is_null() {
            if err == ERROR_ACCESS_DENIED {
                return None;
            }
            return Some(SingleInstanceGuard { handle: 0 });
        }
        if err == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(SingleInstanceGuard {
            handle: handle as isize,
        })
    }
    #[cfg(not(windows))]
    {
        Some(SingleInstanceGuard {})
    }
}

/// Signals an existing GG-OPT instance to restore from tray and come to the foreground.
pub fn focus_existing_instance() {
    #[cfg(windows)]
    unsafe {
        win_tray::focus_tray_window();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notify_icon_data_w_size_matches_win32() {
        #[cfg(target_pointer_width = "64")]
        assert_eq!(std::mem::size_of::<NotifyIconDataW>(), 976);
    }

    #[test]
    fn single_instance_guard_prevents_second_acquire_until_dropped() {
        let g1 = acquire_single_instance();
        assert!(g1.is_some(), "expected first acquire_single_instance to succeed");
        assert!(
            acquire_single_instance().is_none(),
            "expected second acquire_single_instance to fail while first guard is held"
        );
        drop(g1);
        let g2 = acquire_single_instance();
        assert!(g2.is_some(), "expected acquire_single_instance to succeed after drop");
    }
}
