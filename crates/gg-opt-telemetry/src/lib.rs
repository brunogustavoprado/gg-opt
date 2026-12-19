use gg_opt_win32::gpu_tuner::{
    FanControlMode, FanCurveConfig, GpuOcProfile, GpuTelemetry, GpuTunerEngine,
};
use gg_opt_win32::memory_timer::{
    get_memory_status, purge_memory_list, query_timer_resolution, set_timer_resolution,
    MemoryCleanCommand,
};
use gg_opt_win32::process::{list_processes, set_process_priority, ProcessPriority};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GgOptConfig {
    pub islc_enabled: bool,
    pub islc_threshold_mb: u32,
    pub probalance_enabled: bool,
    pub timer_lock_enabled: bool,
    pub game_boost_enabled: bool,
    pub game_watchlist: Vec<String>,
}

impl Default for GgOptConfig {
    fn default() -> Self {
        Self {
            islc_enabled: false,
            islc_threshold_mb: 2048,
            probalance_enabled: false,
            timer_lock_enabled: false,
            game_boost_enabled: false,
            game_watchlist: vec![
                "cs2.exe".to_string(),
                "valorant-win64-shipping.exe".to_string(),
                "fortniteclient-win64-shipping.exe".to_string(),
                "cod.exe".to_string(),
                "r5apex.exe".to_string(),
                "gta5.exe".to_string(),
                "cyberpunk2077.exe".to_string(),
                "overwatch.exe".to_string(),
                "rainbowsix.exe".to_string(),
            ],
        }
    }
}

impl GgOptConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("GG-OPT").join("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        match std::fs::read_to_string(path) {
            Ok(contents) => serde_json::from_str(&contents).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }
}

#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub cpu_usage_pct: f32,
    pub ram_used_gb: f32,
    pub ram_avail_gb: f32,
    pub ram_total_gb: f32,
    pub ram_load_pct: u32,
    pub timer_res_ms: f32,
    pub process_count: usize,
    pub islc_purges: u64,
    pub probalance_restraints: u64,
    pub active_game: Option<String>,
    pub game_boosts_triggered: u64,
    pub history_cpu: VecDeque<f64>,
    pub history_ram: VecDeque<f64>,
    pub gpu: Option<GpuTelemetry>,
    pub history_gpu_temp: VecDeque<f64>,
    pub history_gpu_clock: VecDeque<f64>,
    pub history_gpu_power: VecDeque<f64>,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            cpu_usage_pct: 0.0,
            ram_used_gb: 0.0,
            ram_avail_gb: 0.0,
            ram_total_gb: 0.0,
            ram_load_pct: 0,
            timer_res_ms: 15.625,
            process_count: 0,
            islc_purges: 0,
            probalance_restraints: 0,
            active_game: None,
            game_boosts_triggered: 0,
            history_cpu: VecDeque::with_capacity(60),
            history_ram: VecDeque::with_capacity(60),
            gpu: None,
            history_gpu_temp: VecDeque::with_capacity(60),
            history_gpu_clock: VecDeque::with_capacity(60),
            history_gpu_power: VecDeque::with_capacity(60),
        }
    }
}

pub struct DaemonControls {
    pub islc_enabled: AtomicBool,
    pub islc_free_threshold_mb: AtomicU32,
    pub probalance_enabled: AtomicBool,
    pub timer_lock_enabled: AtomicBool,
    pub game_boost_enabled: AtomicBool,
    pub gpu_fan_daemon_enabled: AtomicBool,
    pub active_gpu_idx: AtomicU32,
    pub auto_game_oc_enabled: AtomicBool,
    pub stock_restore_needed: AtomicBool,
    pub ui_or_overlay_active: AtomicBool,
    pub stop_flag: AtomicBool,
    watchlist: Mutex<Vec<String>>,
    gpu_fan_curve: Mutex<FanCurveConfig>,
    auto_game_oc_profile: Mutex<Option<GpuOcProfile>>,
}

impl Default for DaemonControls {
    fn default() -> Self {
        Self {
            islc_enabled: AtomicBool::new(false),
            islc_free_threshold_mb: AtomicU32::new(2048),
            probalance_enabled: AtomicBool::new(false),
            timer_lock_enabled: AtomicBool::new(false),
            game_boost_enabled: AtomicBool::new(false),
            gpu_fan_daemon_enabled: AtomicBool::new(false),
            active_gpu_idx: AtomicU32::new(0),
            auto_game_oc_enabled: AtomicBool::new(false),
            stock_restore_needed: AtomicBool::new(false),
            ui_or_overlay_active: AtomicBool::new(true),
            stop_flag: AtomicBool::new(false),
            watchlist: Mutex::new(GgOptConfig::default().game_watchlist),
            gpu_fan_curve: Mutex::new(FanCurveConfig::default()),
            auto_game_oc_profile: Mutex::new(None),
        }
    }
}

impl DaemonControls {
    pub fn set_gpu_fan_curve(&self, curve: FanCurveConfig) {
        if let Ok(mut g) = self.gpu_fan_curve.lock() {
            *g = curve;
        }
    }

    pub fn get_gpu_fan_curve(&self) -> FanCurveConfig {
        self.gpu_fan_curve
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn set_auto_game_oc_profile(&self, profile: Option<GpuOcProfile>) {
        if let Ok(mut g) = self.auto_game_oc_profile.lock() {
            *g = profile;
        }
    }

    pub fn get_auto_game_oc_profile(&self) -> Option<GpuOcProfile> {
        self.auto_game_oc_profile
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }
    pub fn get_watchlist(&self) -> Vec<String> {
        self.watchlist
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn set_watchlist(&self, list: Vec<String>) {
        if let Ok(mut guard) = self.watchlist.lock() {
            *guard = list;
        }
    }

    pub fn export_config(&self) -> GgOptConfig {
        GgOptConfig {
            islc_enabled: self.islc_enabled.load(Ordering::Relaxed),
            islc_threshold_mb: self.islc_free_threshold_mb.load(Ordering::Relaxed),
            probalance_enabled: self.probalance_enabled.load(Ordering::Relaxed),
            timer_lock_enabled: self.timer_lock_enabled.load(Ordering::Relaxed),
            game_boost_enabled: self.game_boost_enabled.load(Ordering::Relaxed),
            game_watchlist: self.get_watchlist(),
        }
    }

    pub fn apply_config(&self, cfg: &GgOptConfig) {
        self.islc_enabled.store(cfg.islc_enabled, Ordering::Relaxed);
        self.islc_free_threshold_mb
            .store(cfg.islc_threshold_mb, Ordering::Relaxed);
        self.probalance_enabled
            .store(cfg.probalance_enabled, Ordering::Relaxed);
        self.timer_lock_enabled
            .store(cfg.timer_lock_enabled, Ordering::Relaxed);
        self.game_boost_enabled
            .store(cfg.game_boost_enabled, Ordering::Relaxed);
        self.set_watchlist(cfg.game_watchlist.clone());
    }
}

pub struct TelemetryService {
    snapshot: Arc<Mutex<TelemetrySnapshot>>,
    pub controls: Arc<DaemonControls>,
    pub gpu_engine: GpuTunerEngine,
}

impl TelemetryService {
    pub fn start() -> Self {
        let snapshot = Arc::new(Mutex::new(TelemetrySnapshot::default()));
        let controls = Arc::new(DaemonControls::default());
        let gpu_engine = GpuTunerEngine::detect();
        let cfg = GgOptConfig::load();
        controls.apply_config(&cfg);

        let snap_bg = Arc::clone(&snapshot);
        let ctrl_bg = Arc::clone(&controls);
        let gpu_bg = gpu_engine.clone();

        std::thread::spawn(move || {
            let mut prev_idle = 0u64;
            let mut prev_kernel = 0u64;
            let mut prev_user = 0u64;
            let mut last_islc: Option<Instant> = None;
            let mut timer_locked = false;
            let mut game_timer_active = false;
            let mut prev_boost_game: Option<String> = None;
            let mut pre_game_fan_curve: Option<FanCurveConfig> = None;
            let mut pre_game_fan_enabled: Option<bool> = None;
            let mut pre_game_oc_gpu_idx: Option<u32> = None;
            let mut last_fan_temp = 0.0_f32;
            let mut last_fan_eval_pct = u32::MAX;
            let mut last_sent_fan_pct = u32::MAX;
            let mut last_sent_fan_mode: Option<FanControlMode> = None;

            // Seed CPU GetSystemTimes baseline immediately so frame 1 never displays 0%
            let _ = sample_cpu_usage(&mut prev_idle, &mut prev_kernel, &mut prev_user);
            std::thread::sleep(Duration::from_millis(150));

            let mut tick_idx: u64 = 0;
            while !ctrl_bg.stop_flag.load(Ordering::Relaxed) {
                tick_idx = tick_idx.wrapping_add(1);
                let ui_active = ctrl_bg.ui_or_overlay_active.load(Ordering::Relaxed);
                let boost_on = ctrl_bg.game_boost_enabled.load(Ordering::Relaxed);
                let pb_on = ctrl_bg.probalance_enabled.load(Ordering::Relaxed);
                let islc_on = ctrl_bg.islc_enabled.load(Ordering::Relaxed);
                let fan_on = ctrl_bg.gpu_fan_daemon_enabled.load(Ordering::Relaxed);

                if !ui_active && !boost_on && !pb_on && !islc_on && !fan_on {
                    std::thread::sleep(Duration::from_millis(2000));
                    continue;
                }

                let cpu_pct = sample_cpu_usage(&mut prev_idle, &mut prev_kernel, &mut prev_user);
                let mem = get_memory_status();
                let ram_total_gb = mem.total_phys_bytes as f32 / (1024.0 * 1024.0 * 1024.0);
                let ram_avail_gb = mem.avail_phys_bytes as f32 / (1024.0 * 1024.0 * 1024.0);
                let ram_avail_mb = mem.avail_phys_bytes / (1024 * 1024);
                let ram_used_gb = (mem.total_phys_bytes.saturating_sub(mem.avail_phys_bytes)) as f32
                    / (1024.0 * 1024.0 * 1024.0);

                let need_procs = boost_on || (pb_on && cpu_pct > 75.0) || (ui_active && tick_idx % 3 == 1);
                let processes = if need_procs { list_processes() } else { Vec::new() };
                let proc_count = if need_procs {
                    processes.len()
                } else {
                    snap_bg.lock().map(|g| g.process_count).unwrap_or(0)
                };

                let detected_game = if boost_on && !processes.is_empty() {
                    let watchlist = ctrl_bg.get_watchlist();
                    processes.iter().find_map(|p| {
                        if watchlist.iter().any(|w| {
                            let trimmed = w.trim();
                            !trimmed.is_empty() && p.name.eq_ignore_ascii_case(trimmed)
                        }) {
                            Some(p.name.clone())
                        } else {
                            None
                        }
                    })
                } else {
                    None
                };

                // Auto-Game Boost + Auto-Game OC lifecycle
                let gpu_idx = ctrl_bg.active_gpu_idx.load(Ordering::Relaxed);
                let mut boost_inc = 0u64;
                if boost_on {
                    if let Some(ref game_name) = detected_game {
                        if prev_boost_game.is_none() {
                            let _ = purge_memory_list(MemoryCleanCommand::PurgeStandbyList);
                            let _ = restrain_noisy_updaters(&processes);
                            let _ = set_timer_resolution(5000, true);
                            game_timer_active = true;
                            boost_inc = 1;
                            if ctrl_bg.auto_game_oc_enabled.load(Ordering::Relaxed) {
                                if let Some(prof) = ctrl_bg.get_auto_game_oc_profile() {
                                    let saved_curve = ctrl_bg.get_gpu_fan_curve();
                                    let saved_enabled = ctrl_bg.gpu_fan_daemon_enabled.load(Ordering::Relaxed);
                                    if gpu_bg.apply_profile(gpu_idx, &prof).is_ok() {
                                        pre_game_fan_curve = Some(saved_curve);
                                        pre_game_fan_enabled = Some(saved_enabled);
                                        pre_game_oc_gpu_idx = Some(gpu_idx);
                                        ctrl_bg.stock_restore_needed.store(true, Ordering::Relaxed);
                                        ctrl_bg.set_gpu_fan_curve(prof.fan_curve);
                                        ctrl_bg.gpu_fan_daemon_enabled.store(true, Ordering::Relaxed);
                                        last_sent_fan_pct = u32::MAX;
                                        last_fan_eval_pct = u32::MAX;
                                        last_fan_temp = 0.0;
                                    }
                                }
                            }
                        }
                        prev_boost_game = Some(game_name.clone());
                    } else {
                        if game_timer_active {
                            if !ctrl_bg.timer_lock_enabled.load(Ordering::Relaxed) {
                                let _ = set_timer_resolution(5000, false);
                            }
                            game_timer_active = false;
                        }
                        if ctrl_bg.stock_restore_needed.swap(false, Ordering::Relaxed) {
                            let restore_idx = pre_game_oc_gpu_idx.take().unwrap_or(gpu_idx);
                            let _ = gpu_bg.reset_stock(restore_idx);
                            if let Some(prev_curve) = pre_game_fan_curve.take() {
                                ctrl_bg.set_gpu_fan_curve(prev_curve);
                            }
                            if let Some(prev_enabled) = pre_game_fan_enabled.take() {
                                ctrl_bg.gpu_fan_daemon_enabled.store(prev_enabled, Ordering::Relaxed);
                            } else {
                                ctrl_bg.gpu_fan_daemon_enabled.store(false, Ordering::Relaxed);
                            }
                            last_sent_fan_pct = u32::MAX;
                            last_sent_fan_mode = None;
                            last_fan_eval_pct = u32::MAX;
                            last_fan_temp = 0.0;
                        }
                        prev_boost_game = None;
                    }
                } else {
                    if game_timer_active {
                        if !ctrl_bg.timer_lock_enabled.load(Ordering::Relaxed) {
                            let _ = set_timer_resolution(5000, false);
                        }
                        game_timer_active = false;
                    }
                    if ctrl_bg.stock_restore_needed.swap(false, Ordering::Relaxed) {
                        let restore_idx = pre_game_oc_gpu_idx.take().unwrap_or(gpu_idx);
                        let _ = gpu_bg.reset_stock(restore_idx);
                        if let Some(prev_curve) = pre_game_fan_curve.take() {
                            ctrl_bg.set_gpu_fan_curve(prev_curve);
                        }
                        if let Some(prev_enabled) = pre_game_fan_enabled.take() {
                            ctrl_bg.gpu_fan_daemon_enabled.store(prev_enabled, Ordering::Relaxed);
                        } else {
                            ctrl_bg.gpu_fan_daemon_enabled.store(false, Ordering::Relaxed);
                        }
                        last_sent_fan_pct = u32::MAX;
                        last_sent_fan_mode = None;
                        last_fan_eval_pct = u32::MAX;
                        last_fan_temp = 0.0;
                    }
                    prev_boost_game = None;
                }

                // Live GPU Telemetry & Dynamic Fan Curve Daemon (skip when UI/overlay hidden and fan daemon off)
                let gpu_snap = if ui_active || fan_on {
                    gpu_bg.poll_telemetry(gpu_idx)
                } else {
                    None
                };
                if ctrl_bg.gpu_fan_daemon_enabled.load(Ordering::Relaxed) {
                    if let Some(ref g) = gpu_snap {
                        let curve = ctrl_bg.get_gpu_fan_curve();
                        match curve.mode {
                            FanControlMode::AutoDriver => {
                                if last_sent_fan_mode != Some(FanControlMode::AutoDriver) {
                                    let _ = gpu_bg.apply_fan_target(gpu_idx, FanControlMode::AutoDriver, 0);
                                    last_sent_fan_mode = Some(FanControlMode::AutoDriver);
                                    last_sent_fan_pct = u32::MAX;
                                    last_fan_eval_pct = u32::MAX;
                                    last_fan_temp = 0.0;
                                }
                            }
                            FanControlMode::CustomCurve | FanControlMode::FixedManual => {
                                let target_pct = curve.evaluate(
                                    g.temp_c as f32,
                                    &mut last_fan_temp,
                                    &mut last_fan_eval_pct,
                                );
                                if target_pct != last_sent_fan_pct || last_sent_fan_mode != Some(curve.mode)
                                {
                                    if gpu_bg
                                        .apply_fan_target(gpu_idx, curve.mode, target_pct)
                                        .is_ok()
                                    {
                                        last_sent_fan_pct = target_pct;
                                        last_sent_fan_mode = Some(curve.mode);
                                    }
                                }
                            }
                        }
                    }
                } else {
                    last_sent_fan_mode = None;
                    last_sent_fan_pct = u32::MAX;
                    last_fan_eval_pct = u32::MAX;
                    last_fan_temp = 0.0;
                }

                // Timer resolution lock daemon
                let want_timer = ctrl_bg.timer_lock_enabled.load(Ordering::Relaxed);
                if want_timer && !timer_locked {
                    let _ = set_timer_resolution(5000, true);
                    timer_locked = true;
                } else if !want_timer && timer_locked {
                    if !game_timer_active {
                        let _ = set_timer_resolution(5000, false);
                    }
                    timer_locked = false;
                }

                let timer_ms = query_timer_resolution()
                    .map(|t| t.current_ms)
                    .unwrap_or(15.625);

                let mut islc_inc = 0u64;
                if ctrl_bg.islc_enabled.load(Ordering::Relaxed)
                    && last_islc
                        .map(|t| t.elapsed() >= Duration::from_secs(5))
                        .unwrap_or(true)
                {
                    let thresh = ctrl_bg.islc_free_threshold_mb.load(Ordering::Relaxed) as u64;
                    if ram_avail_mb < thresh
                        && purge_memory_list(MemoryCleanCommand::PurgeStandbyList).is_ok()
                    {
                        islc_inc = 1;
                        last_islc = Some(Instant::now());
                    }
                }

                let mut pb_inc = 0u64;
                if pb_on && cpu_pct > 75.0 {
                    pb_inc = restrain_noisy_updaters(&processes);
                }

                if let Ok(mut guard) = snap_bg.lock() {
                    guard.cpu_usage_pct = cpu_pct;
                    guard.ram_used_gb = ram_used_gb;
                    guard.ram_avail_gb = ram_avail_gb;
                    guard.ram_total_gb = ram_total_gb;
                    guard.ram_load_pct = mem.memory_load_pct;
                    guard.timer_res_ms = timer_ms;
                    guard.process_count = proc_count;
                    guard.islc_purges += islc_inc;
                    guard.probalance_restraints += pb_inc;
                    guard.active_game = detected_game;
                    guard.game_boosts_triggered += boost_inc;

                    if guard.history_cpu.len() >= 60 {
                        guard.history_cpu.pop_front();
                    }
                    guard.history_cpu.push_back(cpu_pct as f64);

                    if guard.history_ram.len() >= 60 {
                        guard.history_ram.pop_front();
                    }
                    guard.history_ram.push_back(mem.memory_load_pct as f64);

                    if let Some(ref g) = gpu_snap {
                        if guard.history_gpu_temp.len() >= 60 {
                            guard.history_gpu_temp.pop_front();
                        }
                        guard.history_gpu_temp.push_back(g.temp_c as f64);

                        if guard.history_gpu_clock.len() >= 60 {
                            guard.history_gpu_clock.pop_front();
                        }
                        guard.history_gpu_clock.push_back(g.core_clock_mhz as f64);

                        if guard.history_gpu_power.len() >= 60 {
                            guard.history_gpu_power.pop_front();
                        }
                        guard.history_gpu_power.push_back(g.power_w as f64);
                    }
                    guard.gpu = gpu_snap;
                }

                std::thread::sleep(Duration::from_millis(1000));
            }
        });

        Self {
            snapshot,
            controls,
            gpu_engine,
        }
    }

    pub fn latest(&self) -> TelemetrySnapshot {
        self.snapshot
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

impl Drop for TelemetryService {
    fn drop(&mut self) {
        self.controls.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn restrain_noisy_updaters(processes: &[gg_opt_win32::process::ProcessEntry]) -> u64 {
    let targets = [
        "tiworker.exe",
        "trustedinstaller.exe",
        "searchindexer.exe",
        "compattelrunner.exe",
        "onedrive.exe",
    ];
    let mut count = 0;
    for p in processes {
        if targets.iter().any(|t| p.name.eq_ignore_ascii_case(t))
            && set_process_priority(p.pid, ProcessPriority::BelowNormal).is_ok()
        {
            count += 1;
        }
    }
    count
}

fn sample_cpu_usage(prev_idle: &mut u64, prev_kernel: &mut u64, prev_user: &mut u64) -> f32 {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetSystemTimes;

        let mut idle: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return 0.0;
        }
        let to_u64 = |ft: FILETIME| ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
        let i = to_u64(idle);
        let k = to_u64(kernel);
        let u = to_u64(user);

        if *prev_kernel == 0 && *prev_user == 0 {
            *prev_idle = i;
            *prev_kernel = k;
            *prev_user = u;
            return 0.0;
        }

        let di = i.saturating_sub(*prev_idle);
        let dk = k.saturating_sub(*prev_kernel);
        let du = u.saturating_sub(*prev_user);
        *prev_idle = i;
        *prev_kernel = k;
        *prev_user = u;

        let total = dk + du;
        if total == 0 {
            0.0
        } else {
            (((total.saturating_sub(di)) as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (prev_idle, prev_kernel, prev_user);
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_json_round_trip() {
        let mut cfg = GgOptConfig::default();
        assert!(!cfg.islc_enabled);
        assert_eq!(cfg.islc_threshold_mb, 2048);
        assert!(!cfg.probalance_enabled);
        assert!(!cfg.timer_lock_enabled);
        assert!(!cfg.game_boost_enabled);
        assert_eq!(cfg.game_watchlist.len(), 9);

        cfg.islc_enabled = true;
        cfg.islc_threshold_mb = 4096;
        cfg.probalance_enabled = true;
        cfg.timer_lock_enabled = true;
        cfg.game_boost_enabled = true;
        cfg.game_watchlist.push("eldenring.exe".to_string());

        let json = serde_json::to_string_pretty(&cfg).expect("serialize GgOptConfig");
        let parsed: GgOptConfig = serde_json::from_str(&json).expect("deserialize GgOptConfig");
        assert_eq!(parsed, cfg);

        let controls = DaemonControls::default();
        controls.apply_config(&parsed);
        assert_eq!(controls.export_config(), parsed);
    }
}
