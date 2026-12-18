use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ThreatSeverity {
    Clean,
    Suspicious,
    Critical,
}

impl ThreatSeverity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clean => "Limpo",
            Self::Suspicious => "Suspeito",
            Self::Critical => "Ameaça Crítica",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthenticodeStatus {
    TrustedMicrosoft,
    ValidSigned(String),
    Unsigned,
    InvalidOrTampered,
    NotExecutable,
}

impl AuthenticodeStatus {
    pub fn label(&self) -> String {
        match self {
            Self::TrustedMicrosoft => "Assinado (Microsoft)".into(),
            Self::ValidSigned(signer) => format!("Assinado ({signer})"),
            Self::Unsigned => "Sem Assinatura Digital".into(),
            Self::InvalidOrTampered => "Assinatura Inválida / Adulterada".into(),
            Self::NotExecutable => "Script / Documento".into(),
        }
    }

    pub fn is_trusted(&self) -> bool {
        matches!(self, Self::TrustedMicrosoft | Self::ValidSigned(_))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreatFinding {
    pub id: String,
    pub path: PathBuf,
    pub file_name: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub score: u8,
    pub severity: ThreatSeverity,
    pub threat_name: String,
    pub reasons: Vec<String>,
    pub authenticode: AuthenticodeStatus,
    pub max_entropy: f32,
    pub amsi_flagged: bool,
    pub cloud_verdict: Option<CloudVerdict>,
    pub detected_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanMode {
    Quick,
    Full,
    CustomPath,
    MemoryAndNet,
}

impl ScanMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Quick => "Varredura Relâmpago",
            Self::Full => "Varredura Completa",
            Self::CustomPath => "Pasta / Arquivo",
            Self::MemoryAndNet => "Memória & Rede",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanProgress {
    pub running: bool,
    pub mode: Option<ScanMode>,
    pub files_scanned: u64,
    pub files_total_est: u64,
    pub threats_found: u64,
    pub suspicious_found: u64,
    pub current_path: String,
    pub last_completed_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineEntry {
    pub id: String,
    pub original_path: String,
    pub file_name: String,
    pub sha256: String,
    pub threat_name: String,
    pub score: u8,
    pub original_size: u64,
    pub quarantined_at: String,
    pub vault_file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersistenceKind {
    RegistryRun,
    WinlogonHijack,
    IfeoHijack,
    StartupFile,
    ScheduledTask,
    SuspiciousService,
    WmiSubscription,
}

impl PersistenceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::RegistryRun => "Registro Run/RunOnce",
            Self::WinlogonHijack => "Winlogon Shell/Userinit",
            Self::IfeoHijack => "IFEO Debugger Hijack",
            Self::StartupFile => "Pasta Inicializar",
            Self::ScheduledTask => "Tarefa Agendada",
            Self::SuspiciousService => "Serviço Suspeito",
            Self::WmiSubscription => "WMI Fileless",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistenceEntry {
    pub id: String,
    pub kind: PersistenceKind,
    pub name: String,
    pub location: String,
    pub command: String,
    pub binary_path: Option<String>,
    pub risk_score: u8,
    pub risk_reason: String,
    pub signed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetConnectionEntry {
    pub pid: u32,
    pub process_name: String,
    pub exe_path: String,
    pub local_addr: String,
    pub remote_ip: String,
    pub remote_port: u16,
    pub state: String,
    pub suspicious: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudVerdict {
    pub provider: String,
    pub malicious: bool,
    pub family: Option<String>,
    pub detections: Option<(u32, u32)>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealtimeAlert {
    pub id: String,
    pub title: String,
    pub details: String,
    pub path: Option<PathBuf>,
    pub pid: Option<u32>,
    pub score: u8,
    pub timestamp: String,
    pub is_ransomware_canary: bool,
    pub handled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ShieldConfig {
    pub realtime_enabled: bool,
    pub ransomware_honeypot_enabled: bool,
    pub auto_quarantine_critical: bool,
    pub cloud_lookup_enabled: bool,
    pub virustotal_api_key: String,
    pub exclude_game_folders: bool,
    pub exclusions: Vec<String>,
    pub c2_hosts_shield_enabled: bool,
    pub total_scans_run: u64,
    pub total_threats_neutralized: u64,
}

impl Default for ShieldConfig {
    fn default() -> Self {
        Self {
            realtime_enabled: false,
            ransomware_honeypot_enabled: false,
            auto_quarantine_critical: false,
            cloud_lookup_enabled: true,
            virustotal_api_key: String::new(),
            exclude_game_folders: true,
            exclusions: Vec::new(),
            c2_hosts_shield_enabled: false,
            total_scans_run: 0,
            total_threats_neutralized: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShieldSnapshot {
    pub config: ShieldConfig,
    pub scan_progress: ScanProgress,
    pub findings: Vec<ThreatFinding>,
    pub quarantine: Vec<QuarantineEntry>,
    pub persistence: Vec<PersistenceEntry>,
    pub net_connections: Vec<NetConnectionEntry>,
    pub alerts: Vec<RealtimeAlert>,
    pub watcher_active: bool,
    pub honeypot_armed: bool,
    pub honeypot_canary_path: String,
    pub status_log: Vec<String>,
}
