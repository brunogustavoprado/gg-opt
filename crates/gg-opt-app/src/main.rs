#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cloud_db;
mod profile;
mod tauri_backend;

use gg_opt_core::{ProfileTier, Tweak};
use gg_opt_sysinfo::detect_system_context;
use gg_opt_tweaks::{all_tweaks, tweaks_for_profile};
use std::env;

fn attach_parent_console_if_cli() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn try_relaunch_elevated() -> bool {
    #[cfg(windows)]
    unsafe {
        use gg_opt_win32::to_wide_null;
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

        let Ok(exe) = env::current_exe() else {
            return false;
        };
        let shell32_w = to_wide_null("shell32.dll");
        let hmod = LoadLibraryW(shell32_w.as_ptr());
        if hmod.is_null() {
            return false;
        }
        let Some(proc) = GetProcAddress(hmod, b"ShellExecuteW\0".as_ptr()) else {
            return false;
        };
        type ShellExecuteWFn = unsafe extern "system" fn(
            HWND,
            *const u16,
            *const u16,
            *const u16,
            *const u16,
            i32,
        ) -> isize;
        let shell_exec: ShellExecuteWFn = std::mem::transmute(proc);

        let verb = to_wide_null("runas");
        let file = to_wide_null(&exe.to_string_lossy());
        let params = to_wide_null("--no-elevate");
        const SW_SHOWNORMAL: i32 = 1;
        let rc = shell_exec(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
        rc > 32
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn print_tweaks(tweaks: &[Box<dyn Tweak>]) {
    println!("GG-OPT Catalog ({} tools):", tweaks.len());
    for t in tweaks {
        let m = t.meta();
        println!(
            "  #{:02} [{}] [{}] {} - {}",
            m.number,
            m.category.title(),
            m.risk.label(),
            m.name,
            m.summary
        );
    }
}

fn main() {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let no_elevate = raw_args.iter().any(|a| a == "--no-elevate");
    let args: Vec<String> = raw_args
        .into_iter()
        .filter(|a| a != "--no-elevate")
        .collect();

    if !args.is_empty() {
        attach_parent_console_if_cli();

        if args.iter().any(|a| a == "--version" || a == "-V") {
            println!(concat!("gg-opt ", env!("CARGO_PKG_VERSION")));
            return;
        }
        if args.iter().any(|a| a == "--list") {
            let tweaks = all_tweaks();
            print_tweaks(&tweaks);
            return;
        }
        if args.iter().any(|a| a == "--audit") {
            let ctx = detect_system_context();
            let tweaks = all_tweaks();
            println!(
                "System: Win{} Build {} | RAM {} GB | GPU {} | Admin {}",
                if ctx.is_win11 { "11" } else { "10" },
                ctx.os_build,
                ctx.total_ram_gb,
                ctx.gpu_vendor.label(),
                ctx.is_admin
            );
            for t in tweaks {
                let m = t.meta();
                let st = t.detect(&ctx);
                println!("  #{:02} [{}] {}", m.number, st.label(), m.name);
            }
            return;
        }
        if let Some(pos) = args.iter().position(|a| a == "--profile") {
            let Some(name) = args.get(pos + 1) else {
                eprintln!("Usage: gg-opt --profile <safe|gamer|pro-linux-minimal|extreme> --dry-run");
                std::process::exit(2);
            };
            let Some(profile) = ProfileTier::from_cli(name) else {
                eprintln!("Unknown profile: {name}");
                std::process::exit(2);
            };
            let dry_run = args.iter().any(|a| a == "--dry-run");
            let ctx = detect_system_context();
            let tweaks = tweaks_for_profile(profile);
            println!(
                "Profile '{}' ({} tools) dry_run={}:",
                profile.label(),
                tweaks.len(),
                dry_run
            );
            for t in tweaks {
                let m = t.meta();
                println!("== #{:02} {} ==", m.number, m.name);
                for item in t.plan_apply(&ctx) {
                    println!("   {} : {} -> {}", item.target, item.before, item.after);
                }
            }
            if !dry_run {
                println!("Refusing to mutate OS without --dry-run from CLI; use GUI to review & apply safely.");
            }
            return;
        }

        println!("GG-OPT CLI flags:");
        println!("  --list                     List all 56 optimization tools");
        println!("  --audit                    Detect current state of all tools");
        println!("  --profile <name> --dry-run Preview diffs for safe|gamer|pro-linux-minimal|extreme");
        println!("  --no-elevate               Launch GUI without UAC prompt (read-only mode)");
        println!("  --version                  Show version");
        return;
    }

    let mut instance_guard = match gg_opt_win32::tray::acquire_single_instance() {
        Some(g) => Some(g),
        None => {
            gg_opt_win32::tray::focus_existing_instance();
            return;
        }
    };

    if !no_elevate && !gg_opt_win32::is_elevated() {
        drop(instance_guard.take());
        if try_relaunch_elevated() {
            return;
        }
        instance_guard = match gg_opt_win32::tray::acquire_single_instance() {
            Some(g) => Some(g),
            None => {
                gg_opt_win32::tray::focus_existing_instance();
                return;
            }
        };
    }

    let _keep_single_instance = instance_guard;
    if let Err(e) = tauri_backend::run_tauri_app() {
        eprintln!("Failed to start GG-OPT GUI: {e}");
        std::process::exit(1);
    }
}
