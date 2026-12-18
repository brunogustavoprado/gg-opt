pub mod analyzer;
pub mod cloud;
pub mod network;
pub mod persistence;
pub mod quarantine;
pub mod realtime;
pub mod scanner;
pub mod types;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use types::{
    NetConnectionEntry, PersistenceEntry, QuarantineEntry, RealtimeAlert, ScanMode, ScanProgress,
    ShieldConfig, ShieldSnapshot, ThreatFinding, ThreatSeverity,
};

struct ShieldShared {
    findings: Vec<ThreatFinding>,
    quarantine: Vec<QuarantineEntry>,
    persistence: Vec<PersistenceEntry>,
    net_connections: Vec<NetConnectionEntry>,
    honeypot_path: Arc<Mutex<String>>,
    status_log: Vec<String>,
}

pub struct ShieldService {
    config: Arc<Mutex<ShieldConfig>>,
    scan_progress: Arc<Mutex<ScanProgress>>,
    scan_cancel: Arc<AtomicBool>,
    alerts: Arc<Mutex<Vec<RealtimeAlert>>>,
    watcher_active: Arc<AtomicBool>,
    honeypot_armed: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    shared: Arc<Mutex<ShieldShared>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl ShieldService {
    pub fn start(wake: Box<dyn Fn() + Send + Sync>) -> Self {
        let mut cfg = realtime::load_config();
        cfg.c2_hosts_shield_enabled = network::is_c2_hosts_shield_active();

        let config = Arc::new(Mutex::new(cfg));
        let scan_progress = Arc::new(Mutex::new(ScanProgress::default()));
        let scan_cancel = Arc::new(AtomicBool::new(false));
        let alerts = Arc::new(Mutex::new(Vec::new()));
        let watcher_active = Arc::new(AtomicBool::new(false));
        let honeypot_armed = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let honeypot_path = Arc::new(Mutex::new(
            realtime::canary_file_path().to_string_lossy().into_owned(),
        ));
        let wake_arc: Arc<dyn Fn() + Send + Sync> = Arc::from(wake);

        let initial_quarantine = quarantine::list_quarantine();
        let shared = Arc::new(Mutex::new(ShieldShared {
            findings: Vec::new(),
            quarantine: initial_quarantine,
            persistence: Vec::new(),
            net_connections: Vec::new(),
            honeypot_path: Arc::clone(&honeypot_path),
            status_log: vec![
                "GG-SHIELD em espera (desativado por padrão — ative quando desejar).".into(),
            ],
        }));

        // Spawn Real-Time Folder Watcher + Anti-Ransomware Honeypot loop
        {
            let cfg_w = Arc::clone(&config);
            let alerts_w = Arc::clone(&alerts);
            let wa_w = Arc::clone(&watcher_active);
            let hp_w = Arc::clone(&honeypot_armed);
            let hpath_w = Arc::clone(&honeypot_path);
            let stop_w = Arc::clone(&stop_flag);
            let wake_w = Arc::clone(&wake_arc);
            let shared_w = Arc::clone(&shared);
            let on_finding: Arc<dyn Fn(ThreatFinding, bool) -> Option<String> + Send + Sync> =
                Arc::new(move |finding, auto_quarantine| {
                    if auto_quarantine && finding.severity == ThreatSeverity::Critical {
                        match quarantine::quarantine_file(
                            &finding.path,
                            &finding.threat_name,
                            finding.score,
                        ) {
                            Ok(entry) => {
                                if let Ok(mut g) = shared_w.lock() {
                                    g.quarantine = quarantine::list_quarantine();
                                    g.status_log.push(format!(
                                        "Auto-quarentena (.ggq): {}",
                                        entry.file_name
                                    ));
                                }
                                if let Ok(mut c) = cfg_w.lock() {
                                    c.total_threats_neutralized =
                                        c.total_threats_neutralized.saturating_add(1);
                                    let _ = c.save();
                                }
                                return Some(format!(
                                    "Movido automaticamente para quarentena (ID: {})",
                                    entry.id
                                ));
                            }
                            Err(e) => {
                                if let Ok(mut g) = shared_w.lock() {
                                    g.findings.retain(|f| f.id != finding.id);
                                    g.findings.push(finding);
                                    g.status_log
                                        .push(format!("Auto-quarentena falhou: {e}"));
                                }
                                return Some(format!("Auto-quarentena falhou: {e}"));
                            }
                        }
                    }
                    if let Ok(mut g) = shared_w.lock() {
                        g.findings.retain(|f| f.id != finding.id);
                        g.findings.push(finding);
                    }
                    None
                });
            let cfg_loop = Arc::clone(&config);
            std::thread::spawn(move || {
                realtime::start_realtime_loop(
                    cfg_loop,
                    alerts_w,
                    wa_w,
                    hp_w,
                    hpath_w,
                    stop_w,
                    wake_w,
                    on_finding,
                );
            });
        }

        Self {
            config,
            scan_progress,
            scan_cancel,
            alerts,
            watcher_active,
            honeypot_armed,
            stop_flag,
            shared,
            wake: wake_arc,
        }
    }

    fn push_log(&self, msg: impl Into<String>) {
        if let Ok(mut g) = self.shared.lock() {
            g.status_log.push(msg.into());
            if g.status_log.len() > 80 {
                let drop_n = g.status_log.len() - 80;
                g.status_log.drain(0..drop_n);
            }
        }
    }

    pub fn snapshot(&self) -> ShieldSnapshot {
        let config = self
            .config
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();
        let scan_progress = self
            .scan_progress
            .lock()
            .map(|p| p.clone())
            .unwrap_or_default();
        let alerts = self
            .alerts
            .lock()
            .map(|a| a.clone())
            .unwrap_or_default();

        let (findings, quarantine, persistence, net_connections, hp_path, status_log) =
            if let Ok(g) = self.shared.lock() {
                let hpath = g
                    .honeypot_path
                    .lock()
                    .map(|p| p.clone())
                    .unwrap_or_default();
                (
                    g.findings.clone(),
                    g.quarantine.clone(),
                    g.persistence.clone(),
                    g.net_connections.clone(),
                    hpath,
                    g.status_log.clone(),
                )
            } else {
                (Vec::new(), Vec::new(), Vec::new(), Vec::new(), String::new(), Vec::new())
            };

        ShieldSnapshot {
            config,
            scan_progress,
            findings,
            quarantine,
            persistence,
            net_connections,
            alerts,
            watcher_active: self.watcher_active.load(Ordering::Relaxed),
            honeypot_armed: self.honeypot_armed.load(Ordering::Relaxed),
            honeypot_canary_path: hp_path,
            status_log,
        }
    }

    pub fn start_scan(&self, mode: ScanMode, custom_path: Option<PathBuf>) {
        {
            let Ok(mut p) = self.scan_progress.lock() else {
                return;
            };
            if p.running {
                return;
            }
            p.running = true;
            p.mode = Some(mode);
            p.files_scanned = 0;
            p.files_total_est = 0;
            p.threats_found = 0;
            p.suspicious_found = 0;
            p.current_path = "Preparando lista de arquivos...".into();
            p.last_completed_summary = None;
        }
        self.scan_cancel.store(false, Ordering::Relaxed);
        self.push_log(format!("Iniciando {}", mode.label()));

        let cfg = self.config.lock().map(|c| c.clone()).unwrap_or_default();
        let cancel = Arc::clone(&self.scan_cancel);
        let progress = Arc::clone(&self.scan_progress);
        let shared = Arc::clone(&self.shared);
        let cfg_arc = Arc::clone(&self.config);
        let wake = Arc::clone(&self.wake);

        std::thread::spawn(move || {
            let mut results =
                scanner::run_scan(mode, custom_path.as_deref(), &cfg, &cancel, &progress);

            if cfg.cloud_lookup_enabled && !cancel.load(Ordering::Relaxed) {
                for f in results
                    .iter_mut()
                    .filter(|f| f.severity == ThreatSeverity::Critical || f.score >= 45)
                    .take(12)
                {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let verdict = cloud::lookup_hash(&f.sha256, &cfg.virustotal_api_key);
                    if verdict.malicious {
                        f.score = 100;
                        f.severity = ThreatSeverity::Critical;
                    }
                    f.cloud_verdict = Some(verdict);
                }
            }

            let cancelled = cancel.load(Ordering::Relaxed);
            let crit_n = results
                .iter()
                .filter(|r| r.severity == ThreatSeverity::Critical)
                .count();
            let susp_n = results
                .iter()
                .filter(|r| r.severity == ThreatSeverity::Suspicious)
                .count();

            if let Ok(mut p) = progress.lock() {
                let scanned = p.files_scanned;
                p.running = false;
                p.current_path.clear();
                p.last_completed_summary = Some(if cancelled {
                    format!("Varredura cancelada ({scanned} arquivos analisados).")
                } else {
                    format!(
                        "{}: {scanned} arquivos · {crit_n} críticas · {susp_n} suspeitos",
                        mode.label()
                    )
                });
            }

            if let Ok(mut g) = shared.lock() {
                g.findings = results;
                g.status_log.push(format!(
                    "{} concluída ({crit_n} ameaças críticas, {susp_n} suspeitos).",
                    mode.label()
                ));
            }

            if let Ok(mut c) = cfg_arc.lock() {
                c.total_scans_run = c.total_scans_run.saturating_add(1);
                let _ = c.save();
            }
            (wake)();
        });
    }

    pub fn cancel_scan(&self) {
        self.scan_cancel.store(true, Ordering::Relaxed);
        self.push_log("Cancelando varredura em andamento...");
    }

    pub fn trigger_eicar_test(&self) -> Result<PathBuf, String> {
        let p = scanner::create_eicar_test_file()?;
        self.push_log(format!("Arquivo de teste EICAR criado em {}", p.display()));
        self.start_scan(ScanMode::CustomPath, Some(p.clone()));
        Ok(p)
    }

    fn find_finding(&self, finding_id: &str) -> Option<ThreatFinding> {
        self.shared
            .lock()
            .ok()
            .and_then(|g| g.findings.iter().find(|f| f.id == finding_id).cloned())
    }

    pub fn quarantine_threat(&self, finding_id: &str) -> Result<QuarantineEntry, String> {
        let f = self
            .find_finding(finding_id)
            .ok_or_else(|| "Ameaça não encontrada na lista atual.".to_string())?;
        let entry = quarantine::quarantine_file(&f.path, &f.threat_name, f.score)?;
        if let Ok(mut g) = self.shared.lock() {
            g.findings.retain(|item| item.id != finding_id);
            g.quarantine = quarantine::list_quarantine();
            g.status_log
                .push(format!("Quarentenado (.ggq): {}", entry.file_name));
        }
        if let Ok(mut c) = self.config.lock() {
            c.total_threats_neutralized = c.total_threats_neutralized.saturating_add(1);
            let _ = c.save();
        }
        Ok(entry)
    }

    pub fn destroy_threat(&self, finding_id: &str) -> Result<String, String> {
        let f = self
            .find_finding(finding_id)
            .ok_or_else(|| "Ameaça não encontrada na lista atual.".to_string())?;
        let msg = quarantine::destroy_threat_process_and_quarantine(
            &f.path,
            &f.threat_name,
            f.score,
        )?;
        if let Ok(mut g) = self.shared.lock() {
            g.findings.retain(|item| item.id != finding_id);
            g.quarantine = quarantine::list_quarantine();
            g.status_log.push(msg.clone());
        }
        if let Ok(mut c) = self.config.lock() {
            c.total_threats_neutralized = c.total_threats_neutralized.saturating_add(1);
            let _ = c.save();
        }
        Ok(msg)
    }

    pub fn restore_from_quarantine(&self, entry_id: &str) -> Result<PathBuf, String> {
        let restored = quarantine::restore_file(entry_id)?;
        let restored_str = restored.to_string_lossy().into_owned();
        if let Ok(mut c) = self.config.lock() {
            if !c
                .exclusions
                .iter()
                .any(|e| e.eq_ignore_ascii_case(&restored_str))
            {
                c.exclusions.push(restored_str);
                let _ = c.save();
            }
        }
        if let Ok(mut g) = self.shared.lock() {
            g.quarantine = quarantine::list_quarantine();
            g.status_log
                .push(format!("Restaurado e excluído: {}", restored.display()));
        }
        Ok(restored)
    }

    pub fn shred_quarantine(&self, entry_id: &str) -> Result<(), String> {
        quarantine::shred_quarantined_file(entry_id)?;
        if let Ok(mut g) = self.shared.lock() {
            g.quarantine = quarantine::list_quarantine();
            g.status_log
                .push("Arquivo destruído definitivamente (shredding).".into());
        }
        Ok(())
    }

    pub fn query_cloud_for_finding(&self, finding_id: &str) {
        let Some(f) = self.find_finding(finding_id) else {
            return;
        };
        let vt_key = self
            .config
            .lock()
            .map(|c| c.virustotal_api_key.clone())
            .unwrap_or_default();
        let shared = Arc::clone(&self.shared);
        let wake = Arc::clone(&self.wake);
        let fid = finding_id.to_string();
        std::thread::spawn(move || {
            let verdict = cloud::lookup_hash(&f.sha256, &vt_key);
            if let Ok(mut g) = shared.lock() {
                if let Some(item) = g.findings.iter_mut().find(|x| x.id == fid) {
                    if verdict.malicious {
                        item.score = 100;
                        item.severity = ThreatSeverity::Critical;
                    }
                    item.cloud_verdict = Some(verdict.clone());
                }
                g.status_log
                    .push(format!("Cloud ({}): {}", verdict.provider, verdict.summary));
            }
            (wake)();
        });
    }

    pub fn allow_and_exclude_finding(&self, finding_id: &str) {
        if let Some(f) = self.find_finding(finding_id) {
            let p_str = f.path.to_string_lossy().into_owned();
            if let Ok(mut c) = self.config.lock() {
                if !c.exclusions.iter().any(|e| e.eq_ignore_ascii_case(&p_str)) {
                    c.exclusions.push(p_str.clone());
                    let _ = c.save();
                }
            }
            if let Ok(mut g) = self.shared.lock() {
                g.findings.retain(|x| x.id != finding_id);
                g.status_log
                    .push(format!("Adicionado às exclusões: {p_str}"));
            }
        }
    }

    pub fn refresh_persistence(&self) {
        let shared = Arc::clone(&self.shared);
        let wake = Arc::clone(&self.wake);
        std::thread::spawn(move || {
            let entries = persistence::scan_persistence();
            let count = entries.len();
            if let Ok(mut g) = shared.lock() {
                g.persistence = entries;
                g.status_log
                    .push(format!("Auditoria de persistência: {count} entradas."));
            }
            (wake)();
        });
    }

    pub fn remove_persistence_entry(&self, entry_id: &str) -> Result<String, String> {
        let entry = self
            .shared
            .lock()
            .ok()
            .and_then(|g| g.persistence.iter().find(|e| e.id == entry_id).cloned())
            .ok_or_else(|| "Entrada de persistência não encontrada.".to_string())?;
        let msg = persistence::remove_persistence(&entry)?;
        if let Ok(mut g) = self.shared.lock() {
            g.persistence.retain(|e| e.id != entry_id);
            g.status_log.push(msg.clone());
        }
        Ok(msg)
    }

    pub fn refresh_network(&self) {
        let shared = Arc::clone(&self.shared);
        let wake = Arc::clone(&self.wake);
        std::thread::spawn(move || {
            let conns = network::scan_active_tcp_connections();
            let susp = conns.iter().filter(|c| c.suspicious).count();
            if let Ok(mut g) = shared.lock() {
                g.net_connections = conns;
                if susp > 0 {
                    g.status_log
                        .push(format!("Monitor de rede: {susp} conexão(ões) suspeita(s)."));
                }
            }
            (wake)();
        });
    }

    pub fn kill_pid(&self, pid: u32) -> Result<(), String> {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Threading::{
                OpenProcess, TerminateProcess, PROCESS_TERMINATE,
            };
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                return Err(format!("Não foi possível abrir PID {pid} (execute como Admin)."));
            }
            let ok = TerminateProcess(h, 1);
            CloseHandle(h);
            if ok == 0 {
                return Err(format!("Falha ao encerrar PID {pid}."));
            }
        }
        #[cfg(not(windows))]
        let _ = pid;
        self.push_log(format!("Processo PID {pid} encerrado."));
        self.refresh_network();
        Ok(())
    }

    pub fn toggle_c2_hosts_shield(&self, enable: bool) -> Result<(), String> {
        if enable {
            let count = network::apply_c2_hosts_shield()?;
            self.push_log(format!(
                "Escudo Hosts C2/Mineração ativado ({count} domínios bloqueados)."
            ));
        } else {
            network::revert_c2_hosts_shield()?;
            self.push_log("Escudo Hosts C2/Mineração revertido.");
        }
        if let Ok(mut c) = self.config.lock() {
            c.c2_hosts_shield_enabled = network::is_c2_hosts_shield_active();
            let _ = c.save();
        }
        Ok(())
    }

    pub fn update_config(&self, f: impl FnOnce(&mut ShieldConfig)) {
        if let Ok(mut c) = self.config.lock() {
            f(&mut c);
            let _ = c.save();
        }
    }

    pub fn dismiss_alert(&self, alert_id: &str) {
        if let Ok(mut list) = self.alerts.lock() {
            if let Some(a) = list.iter_mut().find(|a| a.id == alert_id) {
                a.handled = true;
            }
        }
    }
}

impl Drop for ShieldService {
    fn drop(&mut self) {
        self.scan_cancel.store(true, Ordering::Relaxed);
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}
