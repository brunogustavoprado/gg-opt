use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const SUPABASE_SCHEMA_SQL: &str = include_str!("../../../supabase_speake_schema.sql");

// ============================================================================
// Core Data Models & Persistence (100% Cloud: Supabase + TURN Relay)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoiseSuppressionLevel {
    Off,
    Low,
    Medium,
    High,
}

impl NoiseSuppressionLevel {
    pub fn all() -> &'static [Self] {
        &[Self::Off, Self::Low, Self::Medium, Self::High]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Desligada",
            Self::Low => "Baixa",
            Self::Medium => "Média",
            Self::High => "Alta (Máx)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceInputMode {
    VoiceActivity,
    PushToTalk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PttKey {
    V,
    LeftAlt,
    CapsLock,
    Mouse4,
    Mouse5,
    F9,
}

impl PttKey {
    pub fn all() -> &'static [Self] {
        &[
            Self::V,
            Self::LeftAlt,
            Self::CapsLock,
            Self::Mouse4,
            Self::Mouse5,
            Self::F9,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::V => "Tecla V",
            Self::LeftAlt => "Alt Esquerdo",
            Self::CapsLock => "Caps Lock",
            Self::Mouse4 => "Mouse 4 (Lateral)",
            Self::Mouse5 => "Mouse 5 (Lateral)",
            Self::F9 => "F9",
        }
    }

    pub fn vk(self) -> i32 {
        match self {
            Self::V => 0x56,
            Self::LeftAlt => 0xA4,
            Self::CapsLock => 0x14,
            Self::Mouse4 => 0x05,
            Self::Mouse5 => 0x06,
            Self::F9 => 0x78,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceQuality {
    LowLatency16k,
    Balanced24k,
    Studio48k,
}

impl VoiceQuality {
    pub fn all() -> &'static [Self] {
        &[Self::LowLatency16k, Self::Balanced24k, Self::Studio48k]
    }

    pub fn sample_rate(self) -> u32 {
        match self {
            Self::LowLatency16k => 16_000,
            Self::Balanced24k => 24_000,
            Self::Studio48k => 48_000,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::LowLatency16k => "16 kHz (Econômico)",
            Self::Balanced24k => "24 kHz (Balanceado)",
            Self::Studio48k => "48 kHz (Estúdio)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    pub input_device_id: Option<u32>,
    pub output_device_id: Option<u32>,
    pub input_gain_pct: f32,
    pub output_volume_pct: f32,
    pub input_mode: VoiceInputMode,
    pub vad_threshold_db: f32,
    pub ptt_key: PttKey,
    pub ptt_release_delay_ms: u32,
    pub noise_suppression: NoiseSuppressionLevel,
    pub high_pass_filter: bool,
    pub echo_cancellation: bool,
    pub auto_gain_control: bool,
    pub compressor_limiter: bool,
    pub quality: VoiceQuality,
    pub jitter_buffer_ms: u32,
    pub call_sounds: bool,
    pub muted: bool,
    pub deafened: bool,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            input_device_id: None,
            output_device_id: None,
            input_gain_pct: 100.0,
            output_volume_pct: 100.0,
            input_mode: VoiceInputMode::VoiceActivity,
            vad_threshold_db: -48.0,
            ptt_key: PttKey::V,
            ptt_release_delay_ms: 180,
            noise_suppression: NoiseSuppressionLevel::Medium,
            high_pass_filter: true,
            echo_cancellation: true,
            auto_gain_control: true,
            compressor_limiter: true,
            quality: VoiceQuality::Balanced24k,
            jitter_buffer_ms: 60,
            call_sounds: true,
            muted: false,
            deafened: false,
        }
    }
}

const DEFAULT_SUPABASE_URL: &str = "https://gzpyombzlkmmzzxpfhgd.supabase.co";
const DEFAULT_SUPABASE_KEY: &str = "sb_publishable_ryJeFYLb4XmA50UjdV8QrA_lbKSXgOZ";
const DEFAULT_TURN_SERVER: &str = "turn.cloudflare.com:3478";
const DEFAULT_CF_TURN_KEY_ID: &str = "8c36b3eb48dd0796a478925fdeba53be";
const DEFAULT_CF_TURN_API_TOKEN: &str =
    "k1AYw2s-tI3QeWpHiSX966U76CkY9Qm6WrQ28aJ26AM-xkFgF6gwOjEWBJjAuWC8lScZeA2ixmiAusIn2dd0MI4XIpqf2LAujpP8sP-7HTfZPB";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudConfig {
    pub supabase_url: String,
    pub supabase_anon_key: String,
    pub turn_server: String,
    pub turn_username: String,
    pub turn_credential: String,
    pub cf_turn_key_id: String,
    pub cf_turn_api_token: String,
}

impl Default for CloudConfig {
    fn default() -> Self {
        Self {
            supabase_url: DEFAULT_SUPABASE_URL.to_string(),
            supabase_anon_key: DEFAULT_SUPABASE_KEY.to_string(),
            turn_server: DEFAULT_TURN_SERVER.to_string(),
            turn_username: String::new(),
            turn_credential: String::new(),
            cf_turn_key_id: DEFAULT_CF_TURN_KEY_ID.to_string(),
            cf_turn_api_token: DEFAULT_CF_TURN_API_TOKEN.to_string(),
        }
    }
}

pub fn build_supabase_headers(key: &str, upsert: bool) -> String {
    let trimmed = key.trim();
    let mut hdrs = format!("apikey: {trimmed}\r\nContent-Type: application/json\r\n");
    if trimmed.starts_with("eyJ") {
        hdrs.push_str(&format!("Authorization: Bearer {trimmed}\r\n"));
    }
    if upsert {
        hdrs.push_str("Prefer: resolution=merge-duplicates,return=minimal\r\n");
    }
    hdrs
}

impl CloudConfig {
    pub fn is_supabase_configured(&self) -> bool {
        !self.supabase_url.trim().is_empty() && !self.supabase_anon_key.trim().is_empty()
    }

    pub fn is_cf_turn_configured(&self) -> bool {
        !self.cf_turn_key_id.trim().is_empty() && !self.cf_turn_api_token.trim().is_empty()
    }

    pub fn is_turn_configured(&self) -> bool {
        self.is_cf_turn_configured() || !self.turn_server.trim().is_empty()
    }
}

pub fn parse_cloudflare_turn_response(body: &str) -> Result<(String, String, String), String> {
    let val: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| format!("JSON inválido do Cloudflare TURN: {e}"))?;
    let Some(ice) = val.get("iceServers") else {
        return Err("Resposta Cloudflare sem campo 'iceServers'".into());
    };
    let candidates: Vec<&serde_json::Value> = if let Some(arr) = ice.as_array() {
        arr.iter().collect()
    } else if ice.is_object() {
        vec![ice]
    } else {
        Vec::new()
    };

    for entry in candidates {
        let user = entry
            .get("username")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let pass = entry
            .get("credential")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if user.is_empty() || pass.is_empty() {
            continue;
        }
        let mut urls: Vec<&str> = Vec::new();
        if let Some(arr) = entry.get("urls").and_then(|v| v.as_array()) {
            for u in arr {
                if let Some(s) = u.as_str() {
                    urls.push(s);
                }
            }
        } else if let Some(s) = entry.get("urls").and_then(|v| v.as_str()) {
            urls.push(s);
        } else if let Some(s) = entry.get("url").and_then(|v| v.as_str()) {
            urls.push(s);
        }

        let pick = urls
            .iter()
            .copied()
            .find(|u| u.starts_with("turn:") && u.contains("transport=udp"))
            .or_else(|| {
                urls.iter()
                    .copied()
                    .find(|u| u.starts_with("turn:") && !u.contains("transport=tcp"))
            })
            .or_else(|| urls.iter().copied().find(|u| u.starts_with("turn:")));

        let host_port = pick
            .and_then(|u| {
                let rest = u.strip_prefix("turn:")?;
                let hp = rest.split('?').next().unwrap_or(rest).trim();
                if hp.is_empty() { None } else { Some(hp.to_string()) }
            })
            .unwrap_or_else(|| DEFAULT_TURN_SERVER.to_string());

        return Ok((host_port, user.to_string(), pass.to_string()));
    }

    Err("Cloudflare TURN não retornou credenciais válidas".into())
}

#[cfg(windows)]
fn fetch_cloudflare_turn_credentials(
    key_id: &str,
    api_token: &str,
) -> Result<(String, String, String), String> {
    let key = key_id.trim();
    let tok = api_token.trim();
    if key.is_empty() || tok.is_empty() {
        return Err("Cloudflare TURN Key ID ou API Token vazio".into());
    }
    let url =
        format!("https://rtc.live.cloudflare.com/v1/turn/keys/{key}/credentials/generate-ice-servers");
    let hdrs = format!("Authorization: Bearer {tok}\r\nContent-Type: application/json\r\n");
    let (status, body) = winhttp_request("POST", &url, &hdrs, Some(r#"{"ttl":86400}"#))?;
    if !(200..=299).contains(&status) {
        return Err(format!("HTTP {status} ao gerar credenciais Cloudflare TURN"));
    }
    parse_cloudflare_turn_response(&body)
}

#[cfg(not(windows))]
fn fetch_cloudflare_turn_credentials(
    _key_id: &str,
    _api_token: &str,
) -> Result<(String, String, String), String> {
    Err("Cloudflare TURN fetch disponível apenas no Windows".into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub id: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: u64,
    pub outgoing: bool,
    pub sender: String,
    pub text: String,
    pub timestamp: String,
    pub delivered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendRequest {
    pub tag: String,
    pub name: String,
    pub incoming: bool,
    pub created_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakeFriend {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default = "default_friend_vol")]
    pub volume_pct: f32,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
    #[serde(skip)]
    pub unread: u32,
    #[serde(skip)]
    pub online: bool,
    #[serde(skip)]
    pub last_seen_ms: i64,
    #[serde(skip)]
    pub relay_addr: String,
}

fn default_friend_vol() -> f32 {
    100.0
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallState {
    Idle,
    OutgoingRing {
        friend_id: String,
        started_at: Instant,
    },
    IncomingRing {
        friend_id: String,
        friend_name: String,
        from_tag: String,
        relay_addr: String,
        started_at: Instant,
    },
    Active {
        friend_id: String,
        friend_name: String,
        peer_tag: String,
        peer_relay_addr: String,
        started_at: Instant,
    },
}

impl Default for CallState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeakePersistState {
    pub display_name: String,
    pub user_tag: String,
    pub last_msg_id: i64,
    pub last_sig_id: i64,
    #[serde(default)]
    pub voice_cfg_version: u32,
    pub friends: Vec<SpeakeFriend>,
    #[serde(default)]
    pub friend_requests: Vec<FriendRequest>,
    pub voice_cfg: VoiceConfig,
    pub cloud_cfg: CloudConfig,
}

#[inline]
pub fn tags_eq(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn read_machine_hwid() -> String {
    #[cfg(windows)]
    if let Ok(Some(crate::registry::RegValue::Sz(guid))) = crate::registry::read_value(
        crate::registry::RegHive::Hklm,
        r"SOFTWARE\Microsoft\Cryptography",
        "MachineGuid",
    ) {
        let trimmed = guid.trim();
        if !trimmed.is_empty() {
            return trimmed.to_ascii_lowercase();
        }
    }
    let comp = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "GGOPT-PC".into());
    let proc_id = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default();
    format!("{comp}|{proc_id}").to_ascii_lowercase()
}

pub fn generate_discriminator_from_hwid(hwid: &str) -> u16 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in hwid.trim().as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    (1000 + (h % 9000)) as u16
}

fn make_user_tag(prefix: &str, _existing_tag: &str) -> String {
    let clean_prefix: String = prefix
        .trim()
        .chars()
        .filter(|c| !matches!(c, '#' | '@' | '/' | '\\' | '"' | ','))
        .take(24)
        .collect();
    let base = if clean_prefix.is_empty() {
        "Player".to_string()
    } else {
        clean_prefix
    };
    let disc = generate_discriminator_from_hwid(&read_machine_hwid());
    format!("{base}#{disc}")
}

impl Default for SpeakePersistState {
    fn default() -> Self {
        let user = std::env::var("USERNAME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Player".to_string());
        let user_tag = make_user_tag(&user, "");
        Self {
            display_name: user,
            user_tag,
            last_msg_id: 0,
            last_sig_id: 0,
            voice_cfg_version: 1,
            friends: Vec::new(),
            friend_requests: Vec::new(),
            voice_cfg: VoiceConfig::default(),
            cloud_cfg: CloudConfig::default(),
        }
    }
}

impl SpeakePersistState {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("GG-OPT").join("speake_state.json")
    }

    pub fn load() -> Self {
        let mut need_save = false;
        let mut st = match std::fs::read_to_string(Self::path()) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        if st.voice_cfg_version < 1 {
            if (st.voice_cfg.vad_threshold_db - (-42.0)).abs() < 0.05 {
                st.voice_cfg.vad_threshold_db = -48.0;
            }
            if st.voice_cfg.noise_suppression == NoiseSuppressionLevel::High {
                st.voice_cfg.noise_suppression = NoiseSuppressionLevel::Medium;
            }
            st.voice_cfg_version = 1;
            need_save = true;
        }
        let tag_prefix = st
            .user_tag
            .rsplit_once('#')
            .map(|(p, _)| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| st.display_name.clone());
        let hwid_tag = make_user_tag(&tag_prefix, "");
        if st.user_tag != hwid_tag {
            st.user_tag = hwid_tag;
            need_save = true;
        }
        if st.cloud_cfg.supabase_url.trim().is_empty()
            || st.cloud_cfg.supabase_anon_key.trim().is_empty()
        {
            st.cloud_cfg.supabase_url = DEFAULT_SUPABASE_URL.to_string();
            st.cloud_cfg.supabase_anon_key = DEFAULT_SUPABASE_KEY.to_string();
        }
        let old_srv = st.cloud_cfg.turn_server.trim();
        if old_srv.is_empty()
            || old_srv.eq_ignore_ascii_case("openrelay.metered.ca:80")
            || old_srv.eq_ignore_ascii_case("free.expressturn.com:3478")
        {
            st.cloud_cfg.turn_server = DEFAULT_TURN_SERVER.to_string();
            st.cloud_cfg.turn_username.clear();
            st.cloud_cfg.turn_credential.clear();
            if st.cloud_cfg.cf_turn_key_id.trim().is_empty() {
                st.cloud_cfg.cf_turn_key_id = DEFAULT_CF_TURN_KEY_ID.to_string();
            }
            if st.cloud_cfg.cf_turn_api_token.trim().is_empty() {
                st.cloud_cfg.cf_turn_api_token = DEFAULT_CF_TURN_API_TOKEN.to_string();
            }
            need_save = true;
        }
        if st.cloud_cfg.cf_turn_key_id.trim() == "c5f7951bdc7dc315520ebed4d34af8bc" {
            st.cloud_cfg.cf_turn_key_id = DEFAULT_CF_TURN_KEY_ID.to_string();
            st.cloud_cfg.cf_turn_api_token = DEFAULT_CF_TURN_API_TOKEN.to_string();
            need_save = true;
        }
        // Remove legacy friends without a valid Discord-style #Tag
        st.friends.retain(|f| f.tag.contains('#'));
        if need_save {
            let _ = st.save();
        }
        st
    }

    pub fn save(&self) -> std::io::Result<()> {
        static SAVE_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        let _guard = SAVE_LOCK
            .get_or_init(|| std::sync::Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let p = Self::path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, &json).is_ok() {
            if std::fs::rename(&tmp, &p).is_ok() {
                return Ok(());
            }
            let _ = std::fs::remove_file(&tmp);
        }
        std::fs::write(p, json)
    }
}

#[derive(Debug, Clone)]
pub struct SpeakeSnapshot {
    pub display_name: String,
    pub user_tag: String,
    pub cloud_cfg: CloudConfig,
    pub supabase_connected: bool,
    pub supabase_latency_ms: Option<u32>,
    pub supabase_error: Option<String>,
    pub turn_ready: bool,
    pub turn_perm_confirmed: bool,
    pub turn_relay_addr: Option<String>,
    pub turn_latency_ms: Option<u32>,
    pub turn_status: String,
    pub friends: Vec<SpeakeFriend>,
    pub friend_requests: Vec<FriendRequest>,
    pub voice_cfg: VoiceConfig,
    pub call_state: CallState,
    pub mic_test_active: bool,
    pub local_mic_db: f32,
    pub local_speaking: bool,
    pub remote_speaking: bool,
    pub remote_level_db: f32,
    pub gate_open: bool,
    pub noise_floor_db: f32,
    pub packets_sent: u64,
    pub packets_recv: u64,
    pub input_devices: Vec<AudioDeviceInfo>,
    pub output_devices: Vec<AudioDeviceInfo>,
}

// ============================================================================
// Pure-Rust IMA-ADPCM Codec (4:1 Compression)
// ============================================================================

const IMA_INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

#[rustfmt::skip]
const IMA_STEP_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17,
    19, 21, 23, 25, 28, 31, 34, 37, 41, 45,
    50, 55, 60, 66, 73, 80, 88, 97, 107, 118,
    130, 143, 157, 173, 190, 209, 230, 253, 279, 307,
    337, 371, 408, 449, 494, 544, 598, 658, 724, 796,
    876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066,
    2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358,
    5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899,
    15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Encodes PCM16 mono samples into IMA-ADPCM (`[predictor_le:2, step_index:1, reserved:1, nibbles...]`).
pub fn encode_adpcm(pcm: &[i16]) -> Vec<u8> {
    if pcm.is_empty() {
        return Vec::new();
    }
    let mut predictor = pcm[0] as i32;
    let mut step_index = if pcm.len() >= 2 {
        let target = ((pcm[1] as i32 - predictor).abs() / 2).max(1);
        IMA_STEP_TABLE
            .iter()
            .position(|&s| s >= target)
            .unwrap_or(88)
            .clamp(0, 88)
    } else {
        0
    };
    let nibbles_len = (pcm.len().saturating_sub(1) + 1) / 2;
    let mut out = Vec::with_capacity(4 + nibbles_len);
    out.extend_from_slice(&(predictor as i16).to_le_bytes());
    out.push(step_index as u8);
    out.push(0);

    let mut pending_byte = 0u8;
    let mut high_nibble = false;

    for &sample in &pcm[1..] {
        let step = IMA_STEP_TABLE[step_index];
        let mut diff = sample as i32 - predictor;
        let mut nibble = 0u8;
        if diff < 0 {
            nibble = 8;
            diff = -diff;
        }
        let mut delta = step >> 3;
        if diff >= step {
            nibble |= 4;
            diff -= step;
            delta += step;
        }
        if diff >= (step >> 1) {
            nibble |= 2;
            diff -= step >> 1;
            delta += step >> 1;
        }
        if diff >= (step >> 2) {
            nibble |= 1;
            delta += step >> 2;
        }
        if (nibble & 8) != 0 {
            predictor -= delta;
        } else {
            predictor += delta;
        }
        predictor = predictor.clamp(-32768, 32767);
        step_index = ((step_index as i32) + IMA_INDEX_TABLE[(nibble & 0x0F) as usize]).clamp(0, 88)
            as usize;

        if !high_nibble {
            pending_byte = nibble & 0x0F;
            high_nibble = true;
        } else {
            pending_byte |= (nibble & 0x0F) << 4;
            out.push(pending_byte);
            high_nibble = false;
        }
    }
    if high_nibble {
        out.push(pending_byte);
    }
    out
}

/// Decodes IMA-ADPCM packet payload back into PCM16 mono samples.
pub fn decode_adpcm(data: &[u8], expected_samples: usize) -> Vec<i16> {
    if data.len() < 4 || expected_samples == 0 {
        return Vec::new();
    }
    let mut predictor = i16::from_le_bytes([data[0], data[1]]) as i32;
    let mut step_index = (data[2] as usize).min(88);
    let max_possible = 1usize.saturating_add((data.len() - 4).saturating_mul(2)).min(4096);
    let cap = expected_samples.min(max_possible);
    let mut out = Vec::with_capacity(cap);
    out.push(predictor as i16);

    for &byte in &data[4..] {
        for shift in [0u8, 4u8] {
            if out.len() >= cap {
                return out;
            }
            let nibble = (byte >> shift) & 0x0F;
            let step = IMA_STEP_TABLE[step_index];
            let mut delta = step >> 3;
            if (nibble & 4) != 0 {
                delta += step;
            }
            if (nibble & 2) != 0 {
                delta += step >> 1;
            }
            if (nibble & 1) != 0 {
                delta += step >> 2;
            }
            if (nibble & 8) != 0 {
                predictor -= delta;
            } else {
                predictor += delta;
            }
            predictor = predictor.clamp(-32768, 32767);
            step_index =
                ((step_index as i32) + IMA_INDEX_TABLE[nibble as usize]).clamp(0, 88) as usize;
            out.push(predictor as i16);
        }
    }
    out
}

// ============================================================================
// Real-Time Voice DSP Pipeline (HPF, Noise Suppression, AEC Ducking, AGC, Limiter, VAD/PTT)
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct DspFrameStats {
    pub level_db: f32,
    pub noise_floor_db: f32,
    pub gate_open: bool,
    pub transmitting: bool,
}

pub struct VoiceDspProcessor {
    hp_prev_x: f32,
    hp_prev_y: f32,
    prev_rms: f32,
    noise_floor_rms: f32,
    ns_gain: f32,
    aec_gain: f32,
    agc_gain: f32,
    prev_total_gain: f32,
    was_transmitting: bool,
    gate_hold_frames: u32,
    ptt_hold_frames: u32,
}

impl Default for VoiceDspProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceDspProcessor {
    pub fn new() -> Self {
        Self {
            hp_prev_x: 0.0,
            hp_prev_y: 0.0,
            prev_rms: 0.0015,
            noise_floor_rms: 0.0015,
            ns_gain: 1.0,
            aec_gain: 1.0,
            agc_gain: 1.0,
            prev_total_gain: 1.0,
            was_transmitting: false,
            gate_hold_frames: 0,
            ptt_hold_frames: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn process_frame(
        &mut self,
        samples: &mut [i16],
        cfg: &VoiceConfig,
        remote_rms: f32,
        ptt_pressed: bool,
        sample_rate: u32,
    ) -> DspFrameStats {
        if samples.is_empty() {
            return DspFrameStats {
                level_db: -60.0,
                noise_floor_db: -60.0,
                gate_open: false,
                transmitting: false,
            };
        }

        let in_gain = (cfg.input_gain_pct / 100.0).clamp(0.0, 2.5);
        let mut work: Vec<f32> = Vec::with_capacity(samples.len());
        let mut sum_sq = 0.0_f64;

        let sr = sample_rate.max(8_000) as f32;
        let rc = 1.0 / (2.0 * std::f32::consts::PI * 80.0);
        let dt = 1.0 / sr;
        let hp_alpha = (rc / (rc + dt)).clamp(0.85, 0.995);
        for &s in samples.iter() {
            let x = (s as f32 / 32768.0) * in_gain;
            let y = if cfg.high_pass_filter {
                let hp = hp_alpha * (self.hp_prev_y + x - self.hp_prev_x);
                self.hp_prev_x = x;
                self.hp_prev_y = hp;
                hp
            } else {
                x
            };
            sum_sq += (y as f64) * (y as f64);
            work.push(y);
        }

        let pre_rms = ((sum_sq / work.len() as f64).sqrt() as f32).max(1e-5);

        let stationary_hum =
            pre_rms < 0.010 && (pre_rms - self.prev_rms).abs() <= pre_rms * 0.05;
        self.prev_rms = pre_rms;
        if pre_rms < self.noise_floor_rms {
            self.noise_floor_rms = self.noise_floor_rms * 0.85 + pre_rms * 0.15;
        } else if stationary_hum && (self.gate_hold_frames == 0 || cfg.vad_threshold_db <= -58.0)
        {
            self.noise_floor_rms = self.noise_floor_rms * 0.90 + pre_rms * 0.10;
        } else if self.gate_hold_frames == 0 && pre_rms < self.noise_floor_rms * 1.45 {
            self.noise_floor_rms = self.noise_floor_rms * 0.992 + pre_rms * 0.008;
        }
        self.noise_floor_rms = self.noise_floor_rms.clamp(0.0004, 0.012);

        let target_ns_gain = match cfg.noise_suppression {
            NoiseSuppressionLevel::Off => 1.0,
            lvl => {
                let (min_gain, knee_snr) = match lvl {
                    NoiseSuppressionLevel::Off => (1.0, 1.0),
                    NoiseSuppressionLevel::Low => (0.45, 1.5),
                    NoiseSuppressionLevel::Medium => (0.20, 1.9),
                    NoiseSuppressionLevel::High => (0.06, 2.3),
                };
                let snr = pre_rms / self.noise_floor_rms.max(1e-5);
                if snr <= 1.1 {
                    min_gain
                } else if snr >= knee_snr {
                    1.0
                } else {
                    let t = ((snr - 1.1) / (knee_snr - 1.1)).clamp(0.0, 1.0);
                    let curved = t * t * (3.0 - 2.0 * t);
                    min_gain + (1.0 - min_gain) * curved
                }
            }
        };
        let coeff = if target_ns_gain > self.ns_gain { 0.75 } else { 0.10 };
        self.ns_gain = self.ns_gain * (1.0 - coeff) + target_ns_gain * coeff;

        let target_aec = if cfg.echo_cancellation && remote_rms > 0.06 && pre_rms <= remote_rms * 0.55 {
            (1.0 - (remote_rms - 0.06) * 1.8).clamp(0.45, 1.0)
        } else {
            1.0
        };
        let aec_coeff = if target_aec < self.aec_gain { 0.35 } else { 0.12 };
        self.aec_gain = self.aec_gain * (1.0 - aec_coeff) + target_aec * aec_coeff;
        let aec_gain = self.aec_gain;

        let post_ns_rms = pre_rms * self.ns_gain * aec_gain;
        let vad_db = rms_to_db(pre_rms);
        let level_db = vad_db.max(rms_to_db(post_ns_rms));
        let noise_floor_db = rms_to_db(self.noise_floor_rms);

        let open_thresh = cfg.vad_threshold_db;
        let hold_thresh = (cfg.vad_threshold_db - 4.0).max(-60.0);
        let eff_thresh = if self.gate_hold_frames > 0 {
            hold_thresh
        } else {
            open_thresh
        };
        let above_noise = cfg.vad_threshold_db <= -58.0
            || cfg.noise_suppression == NoiseSuppressionLevel::Off
            || pre_rms >= self.noise_floor_rms * 1.15
            || vad_db >= open_thresh + 6.0;
        let vad_open = vad_db >= eff_thresh && above_noise;
        if vad_open {
            self.gate_hold_frames = 20;
        } else if self.gate_hold_frames > 0 {
            self.gate_hold_frames -= 1;
        }
        let gate_open = vad_open || self.gate_hold_frames > 0;

        let ptt_hold_max = (cfg.ptt_release_delay_ms / 20).min(25);
        if ptt_pressed {
            self.ptt_hold_frames = ptt_hold_max;
        } else if self.ptt_hold_frames > 0 {
            self.ptt_hold_frames -= 1;
        }

        let want_tx = !cfg.muted
            && match cfg.input_mode {
                VoiceInputMode::VoiceActivity => gate_open,
                VoiceInputMode::PushToTalk => ptt_pressed || self.ptt_hold_frames > 0,
            };

        if cfg.auto_gain_control
            && want_tx
            && self.ns_gain > 0.7
            && aec_gain > 0.8
            && pre_rms > 0.005
        {
            let desired = (0.14 / pre_rms).clamp(0.5, 2.5);
            self.agc_gain = self.agc_gain * 0.96 + desired * 0.04;
        } else if !cfg.auto_gain_control {
            self.agc_gain = 1.0;
        }

        let total_gain = self.ns_gain * aec_gain * self.agc_gain;

        if want_tx {
            let fade_len = ((sample_rate / 250) as usize).max(1).min(work.len());
            let is_fade_in = !self.was_transmitting;
            let is_fade_out = match cfg.input_mode {
                VoiceInputMode::VoiceActivity => !vad_open && self.gate_hold_frames == 1,
                VoiceInputMode::PushToTalk => !ptt_pressed && self.ptt_hold_frames == 1,
            };
            let n = work.len().max(1) as f32;
            let start_gain = if is_fade_in {
                total_gain
            } else {
                self.prev_total_gain
            };
            for (i, (dst, &s)) in samples.iter_mut().zip(work.iter()).enumerate() {
                let g = start_gain + (total_gain - start_gain) * ((i + 1) as f32 / n);
                let mut env = 1.0_f32;
                if is_fade_in && i < fade_len {
                    env *= (i + 1) as f32 / fade_len as f32;
                }
                if is_fade_out && i + fade_len >= work.len() {
                    let rem = work.len() - i;
                    env *= rem as f32 / fade_len as f32;
                }
                let mut v = s * g * env;
                if cfg.compressor_limiter {
                    let av = v.abs();
                    if av > 0.70 {
                        let excess = av - 0.70;
                        let limited = 0.70 + 0.28 * (excess / (excess + 0.28));
                        v = limited.copysign(v);
                    }
                }
                *dst = (v * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
            }
            self.prev_total_gain = if is_fade_out { 0.0 } else { total_gain };
        } else {
            samples.fill(0);
            self.prev_total_gain = 0.0;
        }
        self.was_transmitting = want_tx;

        DspFrameStats {
            level_db,
            noise_floor_db,
            gate_open,
            transmitting: want_tx,
        }
    }
}

#[inline]
pub fn rms_to_db(rms: f32) -> f32 {
    if !rms.is_finite() || rms <= 0.001 {
        -60.0
    } else {
        (20.0 * rms.log10()).clamp(-60.0, 0.0)
    }
}

// ============================================================================
// Pure-Rust MD5, SHA-1 & HMAC-SHA1 (for RFC 5766 TURN Authentication)
// ============================================================================

pub fn md5_digest(input: &[u8]) -> [u8; 16] {
    #[rustfmt::skip]
    const S: [u32; 64] = [
        7,12,17,22,7,12,17,22,7,12,17,22,7,12,17,22,
        5, 9,14,20,5, 9,14,20,5, 9,14,20,5, 9,14,20,
        4,11,16,23,4,11,16,23,4,11,16,23,4,11,16,23,
        6,10,15,21,6,10,15,21,6,10,15,21,6,10,15,21,
    ];
    #[rustfmt::skip]
    const K: [u32; 64] = [
        0xd76aa478,0xe8c7b756,0x242070db,0xc1bdceee,0xf57c0faf,0x4787c62a,0xa8304613,0xfd469501,
        0x698098d8,0x8b44f7af,0xffff5bb1,0x895cd7be,0x6b901122,0xfd987193,0xa679438e,0x49b40821,
        0xf61e2562,0xc040b340,0x265e5a51,0xe9b6c7aa,0xd62f105d,0x02441453,0xd8a1e681,0xe7d3fbc8,
        0x21e1cde6,0xc33707d6,0xf4d50d87,0x455a14ed,0xa9e3e905,0xfcefa3f8,0x676f02d9,0x8d2a4c8a,
        0xfffa3942,0x8771f681,0x6d9d6122,0xfde5380c,0xa4beea44,0x4bdecfa9,0xf6bb4b60,0xbebfbc70,
        0x289b7ec6,0xeaa127fa,0xd4ef3085,0x04881d05,0xd9d4d039,0xe6db99e5,0x1fa27cf8,0xc4ac5665,
        0xf4292244,0x432aff97,0xab9423a7,0xfc93a039,0x655b59c3,0x8f0ccc92,0xffeff47d,0x85845dd1,
        0x6fa87e4f,0xfe2ce6e0,0xa3014314,0x4e0811a1,0xf7537e82,0xbd3af235,0x2ad7d2bb,0xeb86d391,
    ];
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) = (0x6745_2301u32, 0xefcd_ab89u32, 0x98ba_dcfeu32, 0x1032_5476u32);
    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, b) in chunk.chunks_exact(4).enumerate() {
            m[i] = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = tmp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

pub fn sha1_digest(input: &[u8]) -> [u8; 20] {
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h = [
        0x6745_2301u32,
        0xEFCD_AB89u32,
        0x98BA_DCFEu32,
        0x1032_5476u32,
        0xC3D2_E1F0u32,
    ];
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, b) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, val) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&val.to_be_bytes());
    }
    out
}

pub fn hmac_sha1(key: &[u8], data: &[u8]) -> [u8; 20] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let kh = sha1_digest(key);
        k_block[..20].copy_from_slice(&kh);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = Vec::with_capacity(64 + data.len());
    let mut opad = Vec::with_capacity(64 + 20);
    for &b in &k_block {
        ipad.push(b ^ 0x36);
        opad.push(b ^ 0x5c);
    }
    ipad.extend_from_slice(data);
    let inner = sha1_digest(&ipad);
    opad.extend_from_slice(&inner);
    sha1_digest(&opad)
}

// ============================================================================
// Pure-Rust RFC 5766 TURN Client + Voice Payload Framing
// ============================================================================

const TURN_COOKIE: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];
const STUN_BINDING_REQ: u16 = 0x0001;
const STUN_BINDING_RESP: u16 = 0x0101;
const TURN_ALLOCATE_REQ: u16 = 0x0003;
const TURN_REFRESH_REQ: u16 = 0x0004;
const TURN_CREATE_PERM_REQ: u16 = 0x0008;
const TURN_CHANNEL_BIND_REQ: u16 = 0x0009;
const TURN_SEND_IND: u16 = 0x0016;
const TURN_DATA_IND: u16 = 0x0017;
const TURN_ALLOCATE_RESP: u16 = 0x0103;
const TURN_REFRESH_RESP: u16 = 0x0104;
const TURN_CREATE_PERM_RESP: u16 = 0x0108;
const TURN_CHANNEL_BIND_RESP: u16 = 0x0109;
const TURN_ALLOCATE_ERR: u16 = 0x0113;
const TURN_REFRESH_ERR: u16 = 0x0114;
const TURN_CREATE_PERM_ERR: u16 = 0x0118;
const TURN_CHANNEL_BIND_ERR: u16 = 0x0119;
const VOICE_CHANNEL_NUM: u16 = 0x4000;

const ATTR_USERNAME: u16 = 0x0006;
const ATTR_MESSAGE_INTEGRITY: u16 = 0x0008;
const ATTR_ERROR_CODE: u16 = 0x0009;
const ATTR_CHANNEL_NUMBER: u16 = 0x000C;
const ATTR_LIFETIME: u16 = 0x000D;
const ATTR_XOR_PEER_ADDR: u16 = 0x0012;
const ATTR_DATA: u16 = 0x0013;
const ATTR_REALM: u16 = 0x0014;
const ATTR_NONCE: u16 = 0x0015;
const ATTR_XOR_RELAYED_ADDR: u16 = 0x0016;
const ATTR_REQUESTED_TRANSPORT: u16 = 0x0019;
const ATTR_XOR_MAPPED_ADDR: u16 = 0x0020;

fn push_stun_attr(buf: &mut Vec<u8>, attr_type: u16, val: &[u8]) {
    buf.extend_from_slice(&attr_type.to_be_bytes());
    buf.extend_from_slice(&(val.len() as u16).to_be_bytes());
    buf.extend_from_slice(val);
    let pad = (4 - (val.len() % 4)) % 4;
    buf.extend(std::iter::repeat_n(0u8, pad));
}

fn encode_xor_ipv4(sa: SocketAddr) -> Option<[u8; 8]> {
    let SocketAddr::V4(v4) = sa else {
        return None;
    };
    let oct = v4.ip().octets();
    let xport = v4.port() ^ 0x2112;
    let xp = xport.to_be_bytes();
    Some([
        0x00,
        0x01,
        xp[0],
        xp[1],
        oct[0] ^ TURN_COOKIE[0],
        oct[1] ^ TURN_COOKIE[1],
        oct[2] ^ TURN_COOKIE[2],
        oct[3] ^ TURN_COOKIE[3],
    ])
}

fn decode_xor_ipv4(val: &[u8]) -> Option<SocketAddr> {
    if val.len() < 8 || val[1] != 0x01 {
        return None;
    }
    let port = u16::from_be_bytes([val[2], val[3]]) ^ 0x2112;
    let ip = Ipv4Addr::new(
        val[4] ^ TURN_COOKIE[0],
        val[5] ^ TURN_COOKIE[1],
        val[6] ^ TURN_COOKIE[2],
        val[7] ^ TURN_COOKIE[3],
    );
    Some(SocketAddr::from((ip, port)))
}

fn finish_turn_message(buf: &mut Vec<u8>, auth_key: Option<&[u8; 16]>) {
    if let Some(key) = auth_key {
        let len_with_mi = (buf.len() - 20 + 24) as u16;
        buf[2..4].copy_from_slice(&len_with_mi.to_be_bytes());
        let hmac = hmac_sha1(key, buf);
        push_stun_attr(buf, ATTR_MESSAGE_INTEGRITY, &hmac);
    } else {
        let len = (buf.len() - 20) as u16;
        buf[2..4].copy_from_slice(&len.to_be_bytes());
    }
}

pub fn build_turn_allocate_request(
    tx_id: [u8; 12],
    creds: Option<(&str, &str, &str, &str)>,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(160);
    buf.extend_from_slice(&TURN_ALLOCATE_REQ.to_be_bytes());
    buf.extend_from_slice(&0u16.to_be_bytes());
    buf.extend_from_slice(&TURN_COOKIE);
    buf.extend_from_slice(&tx_id);
    push_stun_attr(&mut buf, ATTR_REQUESTED_TRANSPORT, &[17, 0, 0, 0]);
    if let Some((user, pass, realm, nonce)) = creds {
        push_stun_attr(&mut buf, ATTR_USERNAME, user.as_bytes());
        push_stun_attr(&mut buf, ATTR_REALM, realm.as_bytes());
        push_stun_attr(&mut buf, ATTR_NONCE, nonce.as_bytes());
        let key = md5_digest(format!("{user}:{realm}:{pass}").as_bytes());
        finish_turn_message(&mut buf, Some(&key));
    } else {
        finish_turn_message(&mut buf, None);
    }
    buf
}

pub fn build_turn_refresh_request(
    tx_id: [u8; 12],
    user: &str,
    pass: &str,
    realm: &str,
    nonce: &str,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(160);
    buf.extend_from_slice(&TURN_REFRESH_REQ.to_be_bytes());
    buf.extend_from_slice(&0u16.to_be_bytes());
    buf.extend_from_slice(&TURN_COOKIE);
    buf.extend_from_slice(&tx_id);
    push_stun_attr(&mut buf, ATTR_LIFETIME, &300u32.to_be_bytes());
    push_stun_attr(&mut buf, ATTR_USERNAME, user.as_bytes());
    push_stun_attr(&mut buf, ATTR_REALM, realm.as_bytes());
    push_stun_attr(&mut buf, ATTR_NONCE, nonce.as_bytes());
    let key = md5_digest(format!("{user}:{realm}:{pass}").as_bytes());
    finish_turn_message(&mut buf, Some(&key));
    buf
}

pub fn build_turn_create_permission(
    tx_id: [u8; 12],
    peer: SocketAddr,
    user: &str,
    pass: &str,
    realm: &str,
    nonce: &str,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(160);
    buf.extend_from_slice(&TURN_CREATE_PERM_REQ.to_be_bytes());
    buf.extend_from_slice(&0u16.to_be_bytes());
    buf.extend_from_slice(&TURN_COOKIE);
    buf.extend_from_slice(&tx_id);
    if let Some(xor_peer) = encode_xor_ipv4(peer) {
        push_stun_attr(&mut buf, ATTR_XOR_PEER_ADDR, &xor_peer);
    }
    push_stun_attr(&mut buf, ATTR_USERNAME, user.as_bytes());
    push_stun_attr(&mut buf, ATTR_REALM, realm.as_bytes());
    push_stun_attr(&mut buf, ATTR_NONCE, nonce.as_bytes());
    let key = md5_digest(format!("{user}:{realm}:{pass}").as_bytes());
    finish_turn_message(&mut buf, Some(&key));
    buf
}

pub fn build_turn_send_indication(tx_id: [u8; 12], peer: SocketAddr, data: &[u8]) -> Option<Vec<u8>> {
    let xor_peer = encode_xor_ipv4(peer)?;
    let mut buf = Vec::with_capacity(48 + data.len());
    buf.extend_from_slice(&TURN_SEND_IND.to_be_bytes());
    buf.extend_from_slice(&0u16.to_be_bytes());
    buf.extend_from_slice(&TURN_COOKIE);
    buf.extend_from_slice(&tx_id);
    push_stun_attr(&mut buf, ATTR_XOR_PEER_ADDR, &xor_peer);
    push_stun_attr(&mut buf, ATTR_DATA, data);
    finish_turn_message(&mut buf, None);
    Some(buf)
}

pub fn build_turn_channel_bind(
    tx_id: [u8; 12],
    channel_num: u16,
    peer: SocketAddr,
    user: &str,
    pass: &str,
    realm: &str,
    nonce: &str,
) -> Option<Vec<u8>> {
    let xor_peer = encode_xor_ipv4(peer)?;
    let ch = channel_num.to_be_bytes();
    let mut buf = Vec::with_capacity(180);
    buf.extend_from_slice(&TURN_CHANNEL_BIND_REQ.to_be_bytes());
    buf.extend_from_slice(&0u16.to_be_bytes());
    buf.extend_from_slice(&TURN_COOKIE);
    buf.extend_from_slice(&tx_id);
    push_stun_attr(&mut buf, ATTR_CHANNEL_NUMBER, &[ch[0], ch[1], 0, 0]);
    push_stun_attr(&mut buf, ATTR_XOR_PEER_ADDR, &xor_peer);
    push_stun_attr(&mut buf, ATTR_USERNAME, user.as_bytes());
    push_stun_attr(&mut buf, ATTR_REALM, realm.as_bytes());
    push_stun_attr(&mut buf, ATTR_NONCE, nonce.as_bytes());
    let key = md5_digest(format!("{user}:{realm}:{pass}").as_bytes());
    finish_turn_message(&mut buf, Some(&key));
    Some(buf)
}

pub fn build_turn_channel_data(channel_num: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + data.len());
    out.extend_from_slice(&channel_num.to_be_bytes());
    out.extend_from_slice(&(data.len() as u16).to_be_bytes());
    out.extend_from_slice(data);
    out
}

pub fn build_stun_binding_request(tx_id: [u8; 12]) -> [u8; 20] {
    let mut pkt = [0u8; 20];
    pkt[0..2].copy_from_slice(&STUN_BINDING_REQ.to_be_bytes());
    pkt[4..8].copy_from_slice(&TURN_COOKIE);
    pkt[8..20].copy_from_slice(&tx_id);
    pkt
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnMessage {
    AllocateOk {
        tx_id: [u8; 12],
        relayed_addr: SocketAddr,
        lifetime_secs: u32,
    },
    BindingOk {
        tx_id: [u8; 12],
        mapped_addr: Option<SocketAddr>,
    },
    CreatePermOk {
        tx_id: [u8; 12],
    },
    ChannelBindOk {
        tx_id: [u8; 12],
    },
    RefreshOk {
        tx_id: [u8; 12],
        lifetime_secs: u32,
    },
    AuthChallenge {
        tx_id: [u8; 12],
        msg_type: u16,
        code: u16,
        realm: String,
        nonce: String,
    },
    Error {
        tx_id: [u8; 12],
        msg_type: u16,
        code: u16,
    },
    DataIndication {
        peer_addr: SocketAddr,
        data: Vec<u8>,
    },
    ChannelData {
        channel_num: u16,
        data: Vec<u8>,
    },
    Other,
}

pub fn parse_turn_message(buf: &[u8]) -> Option<TurnMessage> {
    if buf.len() >= 4 && (buf[0] & 0xC0) == 0x40 {
        let channel_num = u16::from_be_bytes([buf[0], buf[1]]);
        let len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
        if 4 + len <= buf.len() {
            return Some(TurnMessage::ChannelData {
                channel_num,
                data: buf[4..4 + len].to_vec(),
            });
        }
        return None;
    }
    if buf.len() < 20 || buf[4..8] != TURN_COOKIE || (buf[0] & 0xC0) != 0 {
        return None;
    }
    let msg_type = u16::from_be_bytes([buf[0], buf[1]]);
    let msg_len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
    if msg_len % 4 != 0 || 20 + msg_len > buf.len() {
        return None;
    }
    let mut tx_id = [0u8; 12];
    tx_id.copy_from_slice(&buf[8..20]);
    let end = 20 + msg_len;
    let mut pos = 20usize;

    let mut relayed: Option<SocketAddr> = None;
    let mut mapped: Option<SocketAddr> = None;
    let mut peer_addr: Option<SocketAddr> = None;
    let mut data_payload: Option<Vec<u8>> = None;
    let mut realm: Option<String> = None;
    let mut nonce: Option<String> = None;
    let mut err_code: Option<u16> = None;
    let mut lifetime: Option<u32> = None;

    while pos + 4 <= end {
        let attr_type = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
        let attr_len = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]) as usize;
        pos += 4;
        if pos + attr_len > end {
            break;
        }
        let val = &buf[pos..pos + attr_len];
        match attr_type {
            ATTR_XOR_RELAYED_ADDR => relayed = decode_xor_ipv4(val),
            ATTR_XOR_MAPPED_ADDR => mapped = decode_xor_ipv4(val),
            ATTR_XOR_PEER_ADDR => peer_addr = decode_xor_ipv4(val),
            ATTR_DATA => data_payload = Some(val.to_vec()),
            ATTR_REALM => realm = Some(String::from_utf8_lossy(val).into_owned()),
            ATTR_NONCE => nonce = Some(String::from_utf8_lossy(val).into_owned()),
            ATTR_LIFETIME if val.len() >= 4 => {
                lifetime = Some(u32::from_be_bytes([val[0], val[1], val[2], val[3]]));
            }
            ATTR_ERROR_CODE if val.len() >= 4 => {
                err_code = Some(((val[2] & 0x07) as u16) * 100 + val[3] as u16);
            }
            _ => {}
        }
        pos += (attr_len + 3) & !3;
    }

    match msg_type {
        STUN_BINDING_RESP => Some(TurnMessage::BindingOk {
            tx_id,
            mapped_addr: mapped,
        }),
        TURN_ALLOCATE_RESP => relayed.map(|r| TurnMessage::AllocateOk {
            tx_id,
            relayed_addr: r,
            lifetime_secs: lifetime.unwrap_or(240),
        }),
        TURN_REFRESH_RESP => Some(TurnMessage::RefreshOk {
            tx_id,
            lifetime_secs: lifetime.unwrap_or(240),
        }),
        TURN_CREATE_PERM_RESP => Some(TurnMessage::CreatePermOk { tx_id }),
        TURN_CHANNEL_BIND_RESP => Some(TurnMessage::ChannelBindOk { tx_id }),
        TURN_ALLOCATE_ERR | TURN_REFRESH_ERR | TURN_CREATE_PERM_ERR | TURN_CHANNEL_BIND_ERR => {
            let code = err_code.unwrap_or(401);
            if matches!(code, 401 | 438) {
                if let Some(n) = nonce {
                    if realm.is_some() || code == 438 {
                        return Some(TurnMessage::AuthChallenge {
                            tx_id,
                            msg_type,
                            code,
                            realm: realm.unwrap_or_default(),
                            nonce: n,
                        });
                    }
                }
            }
            Some(
                err_code
                    .map(|c| TurnMessage::Error {
                        tx_id,
                        msg_type,
                        code: c,
                    })
                    .unwrap_or(TurnMessage::Other),
            )
        }
        TURN_DATA_IND => match (peer_addr, data_payload) {
            (Some(p), Some(d)) => Some(TurnMessage::DataIndication { peer_addr: p, data: d }),
            _ => Some(TurnMessage::Other),
        },
        _ => Some(TurnMessage::Other),
    }
}

// ============================================================================
// Binary Voice Frame Payload ("GGVF" + seq + sample_rate_khz + sample_count + ADPCM)
// ============================================================================

const VOICE_MAGIC: &[u8; 4] = b"GGVF";
const VOICE_MAGIC_V2: &[u8; 4] = b"GGV2";

pub fn encode_voice_payload(seq: u32, sample_rate_khz: u8, sample_count: u16, adpcm: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(11 + adpcm.len());
    out.extend_from_slice(VOICE_MAGIC);
    out.extend_from_slice(&seq.to_le_bytes());
    out.push(sample_rate_khz);
    out.extend_from_slice(&sample_count.to_le_bytes());
    out.extend_from_slice(adpcm);
    out
}

pub fn encode_voice_payload_fec(
    seq: u32,
    sample_rate_khz: u8,
    sample_count: u16,
    cur_adpcm: &[u8],
    prev_adpcm: Option<&[u8]>,
) -> Vec<u8> {
    let prev_len = prev_adpcm.map(|p| p.len()).unwrap_or(0);
    let mut out = Vec::with_capacity(13 + cur_adpcm.len() + prev_len);
    out.extend_from_slice(VOICE_MAGIC_V2);
    out.extend_from_slice(&seq.to_le_bytes());
    out.push(sample_rate_khz);
    out.extend_from_slice(&sample_count.to_le_bytes());
    out.extend_from_slice(&(cur_adpcm.len().min(u16::MAX as usize) as u16).to_le_bytes());
    out.extend_from_slice(cur_adpcm);
    if let Some(prev) = prev_adpcm {
        out.extend_from_slice(prev);
    }
    out
}

pub fn decode_voice_payload(buf: &[u8]) -> Option<(u32, u8, u16, &[u8])> {
    if buf.len() < 11 || &buf[0..4] != VOICE_MAGIC {
        return None;
    }
    let seq = u32::from_le_bytes(buf[4..8].try_into().ok()?);
    let sample_rate_khz = buf[8];
    let sample_count = u16::from_le_bytes([buf[9], buf[10]]);
    Some((seq, sample_rate_khz, sample_count, &buf[11..]))
}

pub fn decode_voice_payload_fec(buf: &[u8]) -> Option<(u32, u8, u16, &[u8], Option<&[u8]>)> {
    if buf.len() >= 13 && &buf[0..4] == VOICE_MAGIC_V2 {
        let seq = u32::from_le_bytes(buf[4..8].try_into().ok()?);
        let sample_rate_khz = buf[8];
        let sample_count = u16::from_le_bytes([buf[9], buf[10]]);
        let cur_len = u16::from_le_bytes([buf[11], buf[12]]) as usize;
        let end_cur = 13 + cur_len;
        if end_cur > buf.len() {
            return None;
        }
        let cur = &buf[13..end_cur];
        let prev = if end_cur < buf.len() {
            Some(&buf[end_cur..])
        } else {
            None
        };
        return Some((seq, sample_rate_khz, sample_count, cur, prev));
    }
    decode_voice_payload(buf).map(|(seq, sr, cnt, cur)| (seq, sr, cnt, cur, None))
}

pub fn parse_discord_tag(name_hint: &str, raw_input: &str) -> Result<(String, String), String> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err("Informe a Tag do amigo (ex: Gabriel#7392).".into());
    }
    if trimmed.contains(':') || trimmed.parse::<std::net::IpAddr>().is_ok() {
        return Err("No modo 100% Online não use IP:Porta. Informe apenas a Tag (ex: Gabriel#7392).".into());
    }
    let Some((base, disc)) = trimmed.split_once('#') else {
        return Err("Informe a Tag completa com # e 4 dígitos (ex: Gabriel#7392).".into());
    };
    let b: String = base.trim().chars().filter(|c| !matches!(c, '"' | ',')).collect();
    let d: String = disc.trim().chars().filter(|c| !matches!(c, '"' | ',')).collect();
    if b.is_empty() || d.is_empty() {
        return Err("Tag inválida. Use o formato Nome#1234.".into());
    }
    let full_tag = format!("{b}#{d}");
    let display = if name_hint.trim().is_empty() {
        b.clone()
    } else {
        name_hint.trim().to_string()
    };
    Ok((display, full_tag))
}

// ============================================================================
// Native Win32 winhttp.dll HTTPS Client for Supabase REST API
// ============================================================================

#[cfg(windows)]
mod win_http {
    use crate::to_wide_null;
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type WinHttpOpenFn =
        unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> *mut c_void;
    type WinHttpConnectFn =
        unsafe extern "system" fn(*mut c_void, *const u16, u16, u32) -> *mut c_void;
    type WinHttpOpenRequestFn = unsafe extern "system" fn(
        *mut c_void,
        *const u16,
        *const u16,
        *const u16,
        *const u16,
        *const *const u16,
        u32,
    ) -> *mut c_void;
    type WinHttpSetTimeoutsFn =
        unsafe extern "system" fn(*mut c_void, i32, i32, i32, i32) -> i32;
    type WinHttpSendRequestFn = unsafe extern "system" fn(
        *mut c_void,
        *const u16,
        u32,
        *const c_void,
        u32,
        u32,
        usize,
    ) -> i32;
    type WinHttpReceiveResponseFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
    type WinHttpQueryHeadersFn = unsafe extern "system" fn(
        *mut c_void,
        u32,
        *const u16,
        *mut c_void,
        *mut u32,
        *mut u32,
    ) -> i32;
    type WinHttpQueryDataAvailableFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    type WinHttpReadDataFn =
        unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut u32) -> i32;
    type WinHttpCloseHandleFn = unsafe extern "system" fn(*mut c_void) -> i32;

    #[derive(Copy, Clone)]
    struct Api {
        open: WinHttpOpenFn,
        connect: WinHttpConnectFn,
        open_req: WinHttpOpenRequestFn,
        set_timeouts: WinHttpSetTimeoutsFn,
        send_req: WinHttpSendRequestFn,
        recv_resp: WinHttpReceiveResponseFn,
        query_hdrs: WinHttpQueryHeadersFn,
        query_avail: WinHttpQueryDataAvailableFn,
        read_data: WinHttpReadDataFn,
        close: WinHttpCloseHandleFn,
    }

    static API: OnceLock<Option<Api>> = OnceLock::new();

    fn get_api() -> Option<&'static Api> {
        API.get_or_init(|| unsafe {
            let dll = to_wide_null("winhttp.dll");
            let h = LoadLibraryW(dll.as_ptr());
            if h.is_null() {
                return None;
            }
            macro_rules! load {
                ($n:literal) => {
                    std::mem::transmute_copy(&GetProcAddress(h, $n.as_ptr())?)
                };
            }
            Some(Api {
                open: load!(b"WinHttpOpen\0"),
                connect: load!(b"WinHttpConnect\0"),
                open_req: load!(b"WinHttpOpenRequest\0"),
                set_timeouts: load!(b"WinHttpSetTimeouts\0"),
                send_req: load!(b"WinHttpSendRequest\0"),
                recv_resp: load!(b"WinHttpReceiveResponse\0"),
                query_hdrs: load!(b"WinHttpQueryHeaders\0"),
                query_avail: load!(b"WinHttpQueryDataAvailable\0"),
                read_data: load!(b"WinHttpReadData\0"),
                close: load!(b"WinHttpCloseHandle\0"),
            })
        })
        .as_ref()
    }

    fn parse_url(full_url: &str) -> Result<(bool, String, u16, String), String> {
        let trimmed = full_url.trim();
        let (secure, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
            (true, r)
        } else if let Some(r) = trimmed.strip_prefix("http://") {
            (false, r)
        } else {
            (true, trimmed)
        };
        let (host_port, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(if secure { 443 } else { 80 })),
            None => (host_port.to_string(), if secure { 443 } else { 80 }),
        };
        if host.is_empty() {
            return Err("URL do Supabase inválida".into());
        }
        Ok((secure, host, port, path.to_string()))
    }

    pub fn request_bytes(
        method: &str,
        full_url: &str,
        extra_headers: &str,
        body: Option<&str>,
        recv_timeout_ms: i32,
        user_agent: &str,
    ) -> Result<(u16, Vec<u8>), String> {
        let api = get_api().ok_or_else(|| "winhttp.dll indisponível".to_string())?;
        let (secure, host, port, path) = parse_url(full_url)?;

        const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
        const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
        const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
        const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

        unsafe {
            let ua = to_wide_null(user_agent);
            let session = (api.open)(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            );
            if session.is_null() {
                return Err("Falha ao abrir sessão WinHTTP".into());
            }
            let rto = recv_timeout_ms.max(250);
            let _ = (api.set_timeouts)(
                session,
                4000.min(rto),
                5000.min(rto),
                5000.min(rto),
                recv_timeout_ms,
            );

            let host_w = to_wide_null(&host);
            let conn = (api.connect)(session, host_w.as_ptr(), port, 0);
            if conn.is_null() {
                (api.close)(session);
                return Err("Falha ao conectar no servidor remoto".into());
            }

            let meth_w = to_wide_null(method);
            let path_w = to_wide_null(&path);
            let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
            let req = (api.open_req)(
                conn,
                meth_w.as_ptr(),
                path_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                flags,
            );
            if req.is_null() {
                (api.close)(conn);
                (api.close)(session);
                return Err("Falha ao criar requisição WinHTTP".into());
            }

            let hdrs_w = to_wide_null(extra_headers);
            let body_bytes = body.map(|b| b.as_bytes()).unwrap_or(&[]);
            let ok_send = (api.send_req)(
                req,
                hdrs_w.as_ptr(),
                u32::MAX,
                if body_bytes.is_empty() {
                    std::ptr::null()
                } else {
                    body_bytes.as_ptr() as *const c_void
                },
                body_bytes.len() as u32,
                body_bytes.len() as u32,
                0,
            );
            if ok_send == 0 || (api.recv_resp)(req, std::ptr::null_mut()) == 0 {
                (api.close)(req);
                (api.close)(conn);
                (api.close)(session);
                return Err("Erro de rede HTTP ao comunicar com o servidor".into());
            }

            let mut status_code: u32 = 0;
            let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
            if (api.query_hdrs)(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut status_code as *mut u32 as *mut c_void,
                &mut status_len,
                std::ptr::null_mut(),
            ) == 0
            {
                (api.close)(req);
                (api.close)(conn);
                (api.close)(session);
                return Err("Falha ao ler status HTTP da resposta".into());
            }

            let mut resp_bytes = Vec::new();
            loop {
                let mut avail: u32 = 0;
                if (api.query_avail)(req, &mut avail) == 0 {
                    (api.close)(req);
                    (api.close)(conn);
                    (api.close)(session);
                    return Err("Erro ao consultar dados HTTP".into());
                }
                if avail == 0 {
                    break;
                }
                let mut chunk = vec![0u8; avail as usize];
                let mut read: u32 = 0;
                if (api.read_data)(
                    req,
                    chunk.as_mut_ptr() as *mut c_void,
                    avail,
                    &mut read,
                ) == 0
                {
                    (api.close)(req);
                    (api.close)(conn);
                    (api.close)(session);
                    return Err("Conexão interrompida durante leitura HTTP".into());
                }
                if read == 0 {
                    break;
                }
                resp_bytes.extend_from_slice(&chunk[..read as usize]);
            }

            (api.close)(req);
            (api.close)(conn);
            (api.close)(session);
            Ok((status_code as u16, resp_bytes))
        }
    }

    pub fn request(
        method: &str,
        full_url: &str,
        extra_headers: &str,
        body: Option<&str>,
    ) -> Result<(u16, String), String> {
        let (code, bytes) = request_bytes(method, full_url, extra_headers, body, 4500, "GG-OPT/4.5")?;
        Ok((code, String::from_utf8_lossy(&bytes).into_owned()))
    }
}

pub fn http_request(
    method: &str,
    full_url: &str,
    extra_headers: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    winhttp_request(method, full_url, extra_headers, body)
}

pub fn winhttp_request(
    method: &str,
    full_url: &str,
    extra_headers: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    #[cfg(windows)]
    {
        win_http::request(method, full_url, extra_headers, body)
    }
    #[cfg(not(windows))]
    {
        let _ = (method, full_url, extra_headers, body);
        Err("WinHTTP disponível apenas no Windows".into())
    }
}

pub fn winhttp_download_bytes(
    full_url: &str,
    extra_headers: &str,
) -> Result<(u16, Vec<u8>), String> {
    #[cfg(windows)]
    {
        const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
        win_http::request_bytes("GET", full_url, extra_headers, None, 45_000, BROWSER_UA)
    }
    #[cfg(not(windows))]
    {
        let _ = (full_url, extra_headers);
        Err("WinHTTP disponível apenas no Windows".into())
    }
}

fn url_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push(char::from_digit((b >> 4) as u32, 16).unwrap_or('0').to_ascii_uppercase());
                out.push(char::from_digit((b & 0x0F) as u32, 16).unwrap_or('0').to_ascii_uppercase());
            }
        }
    }
    out
}

// ============================================================================
// Native Win32 winmm.dll Structures & Device Enumeration
// ============================================================================

#[repr(C, packed(1))]
#[derive(Copy, Clone)]
pub struct WaveFormatEx {
    pub w_format_tag: u16,
    pub n_channels: u16,
    pub n_samples_per_sec: u32,
    pub n_avg_bytes_per_sec: u32,
    pub n_block_align: u16,
    pub w_bits_per_sample: u16,
    pub cb_size: u16,
}

#[repr(C, packed(1))]
#[derive(Copy, Clone)]
pub struct WaveInCapsW {
    pub w_mid: u16,
    pub w_pid: u16,
    pub v_driver_version: u32,
    pub sz_pname: [u16; 32],
    pub dw_formats: u32,
    pub w_channels: u16,
    pub w_reserved1: u16,
}

#[repr(C, packed(1))]
#[derive(Copy, Clone)]
pub struct WaveOutCapsW {
    pub w_mid: u16,
    pub w_pid: u16,
    pub v_driver_version: u32,
    pub sz_pname: [u16; 32],
    pub dw_formats: u32,
    pub w_channels: u16,
    pub w_reserved1: u16,
    pub dw_support: u32,
}

#[repr(C, packed(1))]
#[derive(Copy, Clone)]
pub struct WaveHdr {
    pub lp_data: *mut u8,
    pub dw_buffer_length: u32,
    pub dw_bytes_recorded: u32,
    pub dw_user: usize,
    pub dw_flags: u32,
    pub dw_loops: u32,
    pub lp_next: *mut WaveHdr,
    pub reserved: usize,
}

#[cfg(windows)]
mod win_audio {
    use super::{AudioDeviceInfo, PttKey, WaveFormatEx, WaveHdr, WaveInCapsW, WaveOutCapsW};
    use crate::{from_wide_slice, to_wide_null};
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    pub const WAVE_MAPPER: u32 = u32::MAX;
    pub const WAVE_FORMAT_PCM: u16 = 1;
    pub const CALLBACK_EVENT: u32 = 0x0005_0000;
    pub const WHDR_DONE: u32 = 0x0000_0001;
    pub const WHDR_PREPARED: u32 = 0x0000_0002;

    pub type WaveInGetNumDevsFn = unsafe extern "system" fn() -> u32;
    pub type WaveInGetDevCapsWFn = unsafe extern "system" fn(usize, *mut WaveInCapsW, u32) -> u32;
    pub type WaveOutGetNumDevsFn = unsafe extern "system" fn() -> u32;
    pub type WaveOutGetDevCapsWFn = unsafe extern "system" fn(usize, *mut WaveOutCapsW, u32) -> u32;
    pub type WaveInOpenFn = unsafe extern "system" fn(
        *mut *mut c_void,
        u32,
        *const WaveFormatEx,
        usize,
        usize,
        u32,
    ) -> u32;
    pub type WaveInPrepareHeaderFn = unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
    pub type WaveInUnprepareHeaderFn =
        unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
    pub type WaveInAddBufferFn = unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
    pub type WaveInStartFn = unsafe extern "system" fn(*mut c_void) -> u32;
    pub type WaveInResetFn = unsafe extern "system" fn(*mut c_void) -> u32;
    pub type WaveInCloseFn = unsafe extern "system" fn(*mut c_void) -> u32;

    pub type WaveOutOpenFn = unsafe extern "system" fn(
        *mut *mut c_void,
        u32,
        *const WaveFormatEx,
        usize,
        usize,
        u32,
    ) -> u32;
    pub type WaveOutPrepareHeaderFn =
        unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
    pub type WaveOutUnprepareHeaderFn =
        unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
    pub type WaveOutWriteFn = unsafe extern "system" fn(*mut c_void, *mut WaveHdr, u32) -> u32;
    pub type WaveOutResetFn = unsafe extern "system" fn(*mut c_void) -> u32;
    pub type WaveOutCloseFn = unsafe extern "system" fn(*mut c_void) -> u32;

    #[derive(Copy, Clone)]
    pub struct WinmmApi {
        pub wave_in_num: WaveInGetNumDevsFn,
        pub wave_in_caps: WaveInGetDevCapsWFn,
        pub wave_out_num: WaveOutGetNumDevsFn,
        pub wave_out_caps: WaveOutGetDevCapsWFn,
        pub wave_in_open: WaveInOpenFn,
        pub wave_in_prepare: WaveInPrepareHeaderFn,
        pub wave_in_unprepare: WaveInUnprepareHeaderFn,
        pub wave_in_add: WaveInAddBufferFn,
        pub wave_in_start: WaveInStartFn,
        pub wave_in_reset: WaveInResetFn,
        pub wave_in_close: WaveInCloseFn,
        pub wave_out_open: WaveOutOpenFn,
        pub wave_out_prepare: WaveOutPrepareHeaderFn,
        pub wave_out_unprepare: WaveOutUnprepareHeaderFn,
        pub wave_out_write: WaveOutWriteFn,
        pub wave_out_reset: WaveOutResetFn,
        pub wave_out_close: WaveOutCloseFn,
    }

    static WINMM: OnceLock<Option<WinmmApi>> = OnceLock::new();

    pub fn api() -> Option<&'static WinmmApi> {
        WINMM
            .get_or_init(|| unsafe {
                let w = to_wide_null("winmm.dll");
                let h = LoadLibraryW(w.as_ptr());
                if h.is_null() {
                    return None;
                }
                macro_rules! load_fn {
                    ($name:literal) => {
                        std::mem::transmute_copy(&GetProcAddress(h, $name.as_ptr())?)
                    };
                }
                Some(WinmmApi {
                    wave_in_num: load_fn!(b"waveInGetNumDevs\0"),
                    wave_in_caps: load_fn!(b"waveInGetDevCapsW\0"),
                    wave_out_num: load_fn!(b"waveOutGetNumDevs\0"),
                    wave_out_caps: load_fn!(b"waveOutGetDevCapsW\0"),
                    wave_in_open: load_fn!(b"waveInOpen\0"),
                    wave_in_prepare: load_fn!(b"waveInPrepareHeader\0"),
                    wave_in_unprepare: load_fn!(b"waveInUnprepareHeader\0"),
                    wave_in_add: load_fn!(b"waveInAddBuffer\0"),
                    wave_in_start: load_fn!(b"waveInStart\0"),
                    wave_in_reset: load_fn!(b"waveInReset\0"),
                    wave_in_close: load_fn!(b"waveInClose\0"),
                    wave_out_open: load_fn!(b"waveOutOpen\0"),
                    wave_out_prepare: load_fn!(b"waveOutPrepareHeader\0"),
                    wave_out_unprepare: load_fn!(b"waveOutUnprepareHeader\0"),
                    wave_out_write: load_fn!(b"waveOutWrite\0"),
                    wave_out_reset: load_fn!(b"waveOutReset\0"),
                    wave_out_close: load_fn!(b"waveOutClose\0"),
                })
            })
            .as_ref()
    }

    pub fn enumerate_audio_devices() -> (Vec<AudioDeviceInfo>, Vec<AudioDeviceInfo>) {
        let Some(m) = api() else {
            return (Vec::new(), Vec::new());
        };
        let mut ins = Vec::new();
        let mut outs = Vec::new();
        unsafe {
            let n_in = (m.wave_in_num)();
            for id in 0..n_in {
                let mut caps: WaveInCapsW = std::mem::zeroed();
                if (m.wave_in_caps)(id as usize, &mut caps, std::mem::size_of::<WaveInCapsW>() as u32)
                    == 0
                {
                    let pname = caps.sz_pname;
                    let name = from_wide_slice(&pname);
                    if !name.is_empty() {
                        ins.push(AudioDeviceInfo { id, name });
                    }
                }
            }
            let n_out = (m.wave_out_num)();
            for id in 0..n_out {
                let mut caps: WaveOutCapsW = std::mem::zeroed();
                if (m.wave_out_caps)(
                    id as usize,
                    &mut caps,
                    std::mem::size_of::<WaveOutCapsW>() as u32,
                ) == 0
                {
                    let pname = caps.sz_pname;
                    let name = from_wide_slice(&pname);
                    if !name.is_empty() {
                        outs.push(AudioDeviceInfo { id, name });
                    }
                }
            }
        }
        (ins, outs)
    }

    pub fn elevate_audio_thread_priority() {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThread() -> *mut c_void;
            fn SetThreadPriority(hthread: *mut c_void, npriority: i32) -> i32;
        }
        const THREAD_PRIORITY_HIGHEST: i32 = 2;
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        }
    }

    pub struct HighResTimerGuard {
        end_fn: unsafe extern "system" fn(u32) -> u32,
    }

    impl Drop for HighResTimerGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = (self.end_fn)(1);
            }
        }
    }

    pub fn acquire_high_res_timer() -> Option<HighResTimerGuard> {
        type TimePeriodFn = unsafe extern "system" fn(u32) -> u32;
        static TIMER_FNS: OnceLock<Option<(TimePeriodFn, TimePeriodFn)>> = OnceLock::new();
        let (begin_fn, end_fn) = (*TIMER_FNS.get_or_init(|| unsafe {
            let w = to_wide_null("winmm.dll");
            let h = LoadLibraryW(w.as_ptr());
            if h.is_null() {
                return None;
            }
            let b: TimePeriodFn =
                std::mem::transmute_copy(&GetProcAddress(h, b"timeBeginPeriod\0".as_ptr())?);
            let e: TimePeriodFn =
                std::mem::transmute_copy(&GetProcAddress(h, b"timeEndPeriod\0".as_ptr())?);
            Some((b, e))
        }))?;
        unsafe {
            if begin_fn(1) == 0 {
                Some(HighResTimerGuard { end_fn })
            } else {
                None
            }
        }
    }

    pub fn is_ptt_key_down(key: PttKey) -> bool {
        unsafe {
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
            let Some(f) = f_opt else {
                return false;
            };
            (f(key.vk()) as u16 & 0x8000) != 0
        }
    }

    pub fn pcm_format(sample_rate: u32) -> WaveFormatEx {
        WaveFormatEx {
            w_format_tag: WAVE_FORMAT_PCM,
            n_channels: 1,
            n_samples_per_sec: sample_rate,
            n_avg_bytes_per_sec: sample_rate * 2,
            n_block_align: 2,
            w_bits_per_sample: 16,
            cb_size: 0,
        }
    }
}

pub fn enumerate_audio_devices() -> (Vec<AudioDeviceInfo>, Vec<AudioDeviceInfo>) {
    #[cfg(windows)]
    {
        win_audio::enumerate_audio_devices()
    }
    #[cfg(not(windows))]
    {
        (Vec::new(), Vec::new())
    }
}

fn current_hhmm() -> String {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    }
    #[cfg(not(windows))]
    {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mins = (secs / 60) % 1440;
        format!("{:02}:{:02}", mins / 60, mins % 60)
    }
}

fn unix_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ============================================================================
// Runtime Service State & Cloud Worker Threads (Supabase + TURN)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlaybackKind {
    Remote,
    MicTest,
    Chime,
}

struct PlaybackFrame {
    sample_rate: u32,
    samples: Vec<i16>,
    seq: Option<u32>,
    kind: PlaybackKind,
}

enum OutgoingCloudAction {
    Chat {
        local_friend_id: String,
        local_msg_id: u64,
        to_tag: String,
        body: String,
        attempts: u8,
    },
    Signal {
        to_tag: String,
        kind: String,
        relay_addr: String,
        attempts: u8,
    },
}

struct SpeakeShared {
    persist: SpeakePersistState,
    supabase_connected: bool,
    supabase_latency_ms: Option<u32>,
    supabase_error: Option<String>,
    supabase_reconnect_gen: u64,
    presence_dirty: bool,
    turn_ready: bool,
    turn_perm_confirmed: bool,
    turn_relay_addr: Option<String>,
    turn_latency_ms: Option<u32>,
    turn_status: String,
    turn_reconnect_gen: u64,
    turn_permission_target: Option<SocketAddr>,
    call_state: CallState,
    mic_test_active: bool,
    meter_active: bool,
    local_mic_db: f32,
    local_speaking: bool,
    remote_speaking: bool,
    remote_level_db: f32,
    remote_rms: f32,
    remote_last_audio: Option<Instant>,
    gate_open: bool,
    noise_floor_db: f32,
    packets_sent: u64,
    packets_recv: u64,
    next_msg_id: u64,
    voice_seq: u32,
    last_played_seq: Option<u32>,
    peer_relay_signal_at: Option<Instant>,
    input_devices: Vec<AudioDeviceInfo>,
    output_devices: Vec<AudioDeviceInfo>,
    playback_queue: VecDeque<PlaybackFrame>,
    outgoing_cloud: VecDeque<OutgoingCloudAction>,
    outgoing_voice_turn: VecDeque<Vec<u8>>,
}

pub struct SpeakeService {
    shared: Arc<Mutex<SpeakeShared>>,
    stop_flag: Arc<AtomicBool>,
}

impl SpeakeService {
    pub fn start(wake: Box<dyn Fn() + Send + Sync>) -> Self {
        let mut persist = SpeakePersistState::load();
        for f in &mut persist.friends {
            f.unread = 0;
            f.online = false;
            f.last_seen_ms = 0;
            f.relay_addr.clear();
        }
        let (input_devices, output_devices) = enumerate_audio_devices();
        let next_msg_id = unix_ms_now().max(1);
        let turn_status = if persist.cloud_cfg.is_turn_configured() {
            "Conectando ao Relay TURN...".into()
        } else {
            "TURN não configurado".into()
        };

        let shared = Arc::new(Mutex::new(SpeakeShared {
            persist,
            supabase_connected: false,
            supabase_latency_ms: None,
            supabase_error: None,
            supabase_reconnect_gen: 1,
            presence_dirty: false,
            turn_ready: false,
            turn_perm_confirmed: false,
            turn_relay_addr: None,
            turn_latency_ms: None,
            turn_status,
            turn_reconnect_gen: 1,
            turn_permission_target: None,
            call_state: CallState::Idle,
            mic_test_active: false,
            meter_active: false,
            local_mic_db: -60.0,
            local_speaking: false,
            remote_speaking: false,
            remote_level_db: -60.0,
            remote_rms: 0.0,
            remote_last_audio: None,
            gate_open: false,
            noise_floor_db: -60.0,
            packets_sent: 0,
            packets_recv: 0,
            next_msg_id,
            voice_seq: 1,
            last_played_seq: None,
            peer_relay_signal_at: None,
            input_devices,
            output_devices,
            playback_queue: VecDeque::with_capacity(32),
            outgoing_cloud: VecDeque::with_capacity(64),
            outgoing_voice_turn: VecDeque::with_capacity(64),
        }));

        let stop_flag = Arc::new(AtomicBool::new(false));
        let wake_arc: Arc<dyn Fn() + Send + Sync> = Arc::from(wake);

        #[cfg(windows)]
        {
            let st_supa = Arc::clone(&shared);
            let stop_supa = Arc::clone(&stop_flag);
            let wake_supa = Arc::clone(&wake_arc);
            std::thread::spawn(move || run_supabase_loop(st_supa, stop_supa, wake_supa));
        }
        #[cfg(not(windows))]
        let _ = &wake_arc;

        let st_turn = Arc::clone(&shared);
        let stop_turn = Arc::clone(&stop_flag);
        std::thread::spawn(move || run_turn_voice_loop(st_turn, stop_turn));

        #[cfg(windows)]
        {
            let st_cap = Arc::clone(&shared);
            let stop_cap = Arc::clone(&stop_flag);
            std::thread::spawn(move || run_capture_loop(st_cap, stop_cap));

            let st_play = Arc::clone(&shared);
            let stop_play = Arc::clone(&stop_flag);
            std::thread::spawn(move || run_playback_loop(st_play, stop_play));
        }

        Self { shared, stop_flag }
    }

    /// Lightweight stats for system overview polling without cloning friends, chat history or audio devices.
    pub fn overview_stats(&self) -> (Option<u32>, bool) {
        let g = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let ping_ms = g.turn_latency_ms.or(g.supabase_latency_ms);
        let in_call = !matches!(g.call_state, CallState::Idle);
        (ping_ms, in_call)
    }

    pub fn snapshot(&self) -> SpeakeSnapshot {
        let g = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let remote_alive = g
            .remote_last_audio
            .map(|t| t.elapsed() <= Duration::from_millis(260))
            .unwrap_or(false);
        SpeakeSnapshot {
            display_name: g.persist.display_name.clone(),
            user_tag: g.persist.user_tag.clone(),
            cloud_cfg: g.persist.cloud_cfg.clone(),
            supabase_connected: g.supabase_connected,
            supabase_latency_ms: g.supabase_latency_ms,
            supabase_error: g.supabase_error.clone(),
            turn_ready: g.turn_ready,
            turn_perm_confirmed: g.turn_perm_confirmed,
            turn_relay_addr: g.turn_relay_addr.clone(),
            turn_latency_ms: g.turn_latency_ms,
            turn_status: g.turn_status.clone(),
            friends: g.persist.friends.clone(),
            friend_requests: g.persist.friend_requests.clone(),
            voice_cfg: g.persist.voice_cfg.clone(),
            call_state: g.call_state.clone(),
            mic_test_active: g.mic_test_active,
            local_mic_db: g.local_mic_db,
            local_speaking: g.local_speaking,
            remote_speaking: remote_alive && g.remote_speaking,
            remote_level_db: if remote_alive { g.remote_level_db } else { -60.0 },
            gate_open: g.gate_open,
            noise_floor_db: g.noise_floor_db,
            packets_sent: g.packets_sent,
            packets_recv: g.packets_recv,
            input_devices: g.input_devices.clone(),
            output_devices: g.output_devices.clone(),
        }
    }

    pub fn set_meter_active(&self, active: bool) {
        if let Ok(mut g) = self.shared.lock() {
            g.meter_active = active;
        }
    }

    pub fn refresh_devices(&self) {
        let (ins, outs) = enumerate_audio_devices();
        if let Ok(mut g) = self.shared.lock() {
            g.input_devices = ins;
            g.output_devices = outs;
        }
    }

    pub fn update_cloud_cfg(&self, cfg: CloudConfig) {
        let mut persist_clone = None;
        if let Ok(mut g) = self.shared.lock() {
            let url_changed = g.persist.cloud_cfg.supabase_url.trim() != cfg.supabase_url.trim();
            g.persist.cloud_cfg = cfg;
            if url_changed {
                g.persist.last_msg_id = 0;
                g.persist.last_sig_id = 0;
            }
            g.supabase_connected = false;
            g.supabase_latency_ms = None;
            g.supabase_error = None;
            g.supabase_reconnect_gen = g.supabase_reconnect_gen.wrapping_add(1);
            g.turn_ready = false;
            g.turn_perm_confirmed = false;
            g.turn_relay_addr = None;
            g.turn_latency_ms = None;
            g.turn_reconnect_gen = g.turn_reconnect_gen.wrapping_add(1);
            g.turn_status = if g.persist.cloud_cfg.is_turn_configured() {
                "Conectando ao Relay TURN...".into()
            } else {
                "TURN não configurado".into()
            };
            persist_clone = Some(g.persist.clone());
        }
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
    }

    pub fn reconnect_cloud(&self) {
        if let Ok(mut g) = self.shared.lock() {
            g.supabase_reconnect_gen = g.supabase_reconnect_gen.wrapping_add(1);
            g.turn_reconnect_gen = g.turn_reconnect_gen.wrapping_add(1);
            g.supabase_error = None;
        }
    }

    pub fn set_display_name(&self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            g.persist.display_name = trimmed.to_string();
            g.persist.user_tag = make_user_tag(trimmed, &g.persist.user_tag);
            g.presence_dirty = true;
            Some(g.persist.clone())
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
    }

    pub fn update_voice_cfg(&self, f: impl FnOnce(&mut VoiceConfig)) {
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            f(&mut g.persist.voice_cfg);
            Some(g.persist.clone())
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
    }

    pub fn toggle_mic_test(&self) {
        if let Ok(mut g) = self.shared.lock() {
            if matches!(g.call_state, CallState::Active { .. }) {
                g.mic_test_active = false;
                return;
            }
            g.mic_test_active = !g.mic_test_active;
            if g.mic_test_active {
                g.persist.voice_cfg.muted = false;
            } else {
                g.playback_queue.retain(|f| f.kind != PlaybackKind::MicTest);
            }
        }
    }

    pub fn set_mic_test_active(&self, active: bool) {
        if let Ok(mut g) = self.shared.lock() {
            let new_state = active && !matches!(g.call_state, CallState::Active { .. });
            if g.mic_test_active != new_state {
                g.mic_test_active = new_state;
                if !new_state {
                    g.playback_queue.retain(|f| f.kind != PlaybackKind::MicTest);
                }
            }
        }
    }

    pub fn add_friend(&self, name: &str, tag_input: &str) -> Result<String, String> {
        let (friend_name, full_tag) = parse_discord_tag(name, tag_input)?;
        let mut g = self.shared.lock().map_err(|_| "Erro interno".to_string())?;
        if tags_eq(&full_tag, &g.persist.user_tag) {
            return Err("Você não pode adicionar sua própria Tag.".into());
        }
        if g.persist
            .friends
            .iter()
            .any(|f| tags_eq(&f.tag, &full_tag))
        {
            return Err("Este usuário já está na sua lista de amigos.".into());
        }

        let my_relay = g.turn_relay_addr.clone().unwrap_or_default();
        if let Some(idx) = g
            .persist
            .friend_requests
            .iter()
            .position(|r| r.incoming && tags_eq(&r.tag, &full_tag))
        {
            let req = g.persist.friend_requests.remove(idx);
            let display = if name.trim().is_empty() {
                req.name
            } else {
                friend_name
            };
            let fid = upsert_cloud_friend(&mut g, &req.tag, &display, "", unix_ms_now() as i64, false);
            g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                to_tag: req.tag,
                kind: "FRIEND_ACCEPT".into(),
                relay_addr: my_relay,
                attempts: 0,
            });
            g.presence_dirty = true;
            let persist_clone = g.persist.clone();
            drop(g);
            let _ = persist_clone.save();
            return Ok(fid);
        }

        if !g
            .persist
            .friend_requests
            .iter()
            .any(|r| !r.incoming && tags_eq(&r.tag, &full_tag))
        {
            g.persist.friend_requests.push(FriendRequest {
                tag: full_tag.clone(),
                name: friend_name,
                incoming: false,
                created_ms: unix_ms_now(),
            });
        }
        g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
            to_tag: full_tag.clone(),
            kind: "FRIEND_REQ".into(),
            relay_addr: my_relay,
            attempts: 0,
        });
        let persist_clone = g.persist.clone();
        drop(g);
        let _ = persist_clone.save();
        Ok(format!("req:{full_tag}"))
    }

    pub fn accept_friend_request(&self, tag: &str) -> Option<String> {
        let mut g = self.shared.lock().ok()?;
        let idx = g
            .persist
            .friend_requests
            .iter()
            .position(|r| r.incoming && tags_eq(&r.tag, tag))?;
        let req = g.persist.friend_requests.remove(idx);
        let fid = upsert_cloud_friend(&mut g, &req.tag, &req.name, "", unix_ms_now() as i64, false);
        let my_relay = g.turn_relay_addr.clone().unwrap_or_default();
        g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
            to_tag: req.tag,
            kind: "FRIEND_ACCEPT".into(),
            relay_addr: my_relay,
            attempts: 0,
        });
        g.presence_dirty = true;
        let persist_clone = g.persist.clone();
        drop(g);
        let _ = persist_clone.save();
        Some(fid)
    }

    pub fn decline_friend_request(&self, tag: &str) {
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            if let Some(idx) = g
                .persist
                .friend_requests
                .iter()
                .position(|r| tags_eq(&r.tag, tag))
            {
                let req = g.persist.friend_requests.remove(idx);
                let kind = if req.incoming {
                    "FRIEND_DECLINE"
                } else {
                    "FRIEND_CANCEL"
                };
                g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                    to_tag: req.tag,
                    kind: kind.into(),
                    relay_addr: String::new(),
                    attempts: 0,
                });
                Some(g.persist.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
    }

    pub fn remove_friend(&self, friend_id: &str) {
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            let hangup_tag = match &g.call_state {
                CallState::Active {
                    friend_id: fid,
                    peer_tag,
                    ..
                } if fid == friend_id => Some(peer_tag.clone()),
                CallState::IncomingRing {
                    friend_id: fid,
                    from_tag,
                    ..
                } if fid == friend_id => Some(from_tag.clone()),
                CallState::OutgoingRing { friend_id: fid, .. } if fid == friend_id => g
                    .persist
                    .friends
                    .iter()
                    .find(|f| f.id == friend_id)
                    .map(|f| f.tag.clone()),
                _ => None,
            };
            if let Some(to_tag) = hangup_tag {
                g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                    to_tag,
                    kind: "CALL_HANGUP".into(),
                    relay_addr: String::new(),
                    attempts: 0,
                });
                g.call_state = CallState::Idle;
                g.turn_permission_target = None;
                g.remote_speaking = false;
                g.remote_level_db = -60.0;
                g.remote_rms = 0.0;
                g.remote_last_audio = None;
            }
            g.persist.friends.retain(|f| f.id != friend_id);
            Some(g.persist.clone())
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
    }

    pub fn mark_read(&self, friend_id: &str) {
        if let Ok(mut g) = self.shared.lock() {
            if let Some(f) = g.persist.friends.iter_mut().find(|f| f.id == friend_id) {
                f.unread = 0;
            }
        }
    }

    pub fn set_friend_volume(&self, friend_id: &str, vol_pct: f32) {
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            if let Some(f) = g.persist.friends.iter_mut().find(|f| f.id == friend_id) {
                f.volume_pct = vol_pct.clamp(0.0, 200.0);
                Some(g.persist.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
    }

    pub fn send_chat(&self, friend_id: &str, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let persist_clone = if let Ok(mut g) = self.shared.lock() {
            let my_name = g.persist.display_name.clone();
            g.next_msg_id = g.next_msg_id.wrapping_add(1);
            let msg_id = g.next_msg_id;
            let mut to_tag = String::new();
            if let Some(f) = g.persist.friends.iter_mut().find(|f| f.id == friend_id) {
                to_tag = f.tag.clone();
                f.messages.push(ChatMessage {
                    id: msg_id,
                    outgoing: true,
                    sender: my_name,
                    text: trimmed.to_string(),
                    timestamp: current_hhmm(),
                    delivered: false,
                });
                if f.messages.len() > 250 {
                    let drop_n = f.messages.len() - 250;
                    f.messages.drain(0..drop_n);
                }
            }
            if !to_tag.is_empty() {
                g.outgoing_cloud.push_back(OutgoingCloudAction::Chat {
                    local_friend_id: friend_id.to_string(),
                    local_msg_id: msg_id,
                    to_tag,
                    body: trimmed.to_string(),
                    attempts: 0,
                });
            }
            Some(g.persist.clone())
        } else {
            None
        };
        if let Some(p) = persist_clone {
            let _ = p.save();
        }
    }

    pub fn start_call(&self, friend_id: &str) {
        if let Ok(mut g) = self.shared.lock() {
            let Some(friend) = g.persist.friends.iter().find(|f| f.id == friend_id).cloned() else {
                return;
            };
            if !g.persist.cloud_cfg.is_supabase_configured() {
                return;
            }
            if let Some(prev_tag) = match &g.call_state {
                CallState::OutgoingRing { friend_id: pfid, .. } => g
                    .persist
                    .friends
                    .iter()
                    .find(|f| &f.id == pfid)
                    .map(|f| f.tag.clone()),
                CallState::IncomingRing { from_tag, .. } => Some(from_tag.clone()),
                CallState::Active { peer_tag, .. } => Some(peer_tag.clone()),
                CallState::Idle => None,
            } {
                g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                    to_tag: prev_tag,
                    kind: "CALL_HANGUP".into(),
                    relay_addr: String::new(),
                    attempts: 0,
                });
            }
            g.turn_permission_target = friend.relay_addr.parse::<SocketAddr>().ok();
            let my_relay = g.turn_relay_addr.clone().unwrap_or_default();
            g.packets_sent = 0;
            g.packets_recv = 0;
            g.last_played_seq = None;
            g.peer_relay_signal_at = None;
            g.remote_speaking = false;
            g.remote_level_db = -60.0;
            g.remote_rms = 0.0;
            g.remote_last_audio = None;
            g.outgoing_voice_turn.clear();
            g.call_state = CallState::OutgoingRing {
                friend_id: friend.id,
                started_at: Instant::now(),
            };
            g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                to_tag: friend.tag,
                kind: "CALL_RING".into(),
                relay_addr: my_relay,
                attempts: 0,
            });
        }
    }

    pub fn accept_call(&self) {
        if let Ok(mut g) = self.shared.lock() {
            if let CallState::IncomingRing {
                friend_id,
                friend_name,
                from_tag,
                relay_addr,
                ..
            } = g.call_state.clone()
            {
                let my_relay = g.turn_relay_addr.clone().unwrap_or_default();
                let peer_relay = if !relay_addr.is_empty() {
                    relay_addr
                } else {
                    g.persist
                        .friends
                        .iter()
                        .find(|f| f.id == friend_id)
                        .map(|f| f.relay_addr.clone())
                        .unwrap_or_default()
                };
                g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                    to_tag: from_tag.clone(),
                    kind: "CALL_ACCEPT".into(),
                    relay_addr: my_relay,
                    attempts: 0,
                });
                g.turn_permission_target = peer_relay.parse::<SocketAddr>().ok();
                g.playback_queue.clear();
                g.mic_test_active = false;
                g.packets_sent = 0;
                g.packets_recv = 0;
                g.last_played_seq = None;
                g.peer_relay_signal_at = Some(Instant::now());
                g.remote_speaking = false;
                g.remote_level_db = -60.0;
                g.remote_rms = 0.0;
                g.remote_last_audio = None;
                g.outgoing_voice_turn.clear();
                if g.persist.voice_cfg.call_sounds {
                    let sr = g.persist.voice_cfg.quality.sample_rate();
                    push_chime(&mut g.playback_queue, sr, 523.25, 659.25);
                }
                g.call_state = CallState::Active {
                    friend_id,
                    friend_name,
                    peer_tag: from_tag,
                    peer_relay_addr: peer_relay,
                    started_at: Instant::now(),
                };
            }
        }
    }

    pub fn hangup_call(&self) {
        if let Ok(mut g) = self.shared.lock() {
            let target_tag = match &g.call_state {
                CallState::OutgoingRing { friend_id, .. } => g
                    .persist
                    .friends
                    .iter()
                    .find(|f| &f.id == friend_id)
                    .map(|f| f.tag.clone()),
                CallState::IncomingRing { from_tag, .. } => Some(from_tag.clone()),
                CallState::Active { peer_tag, .. } => Some(peer_tag.clone()),
                CallState::Idle => None,
            };
            if let Some(to_tag) = target_tag {
                g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                    to_tag,
                    kind: "CALL_HANGUP".into(),
                    relay_addr: String::new(),
                    attempts: 0,
                });
            }
            if g.persist.voice_cfg.call_sounds && matches!(g.call_state, CallState::Active { .. }) {
                let sr = g.persist.voice_cfg.quality.sample_rate();
                push_chime(&mut g.playback_queue, sr, 440.0, 329.63);
            }
            g.call_state = CallState::Idle;
            g.turn_permission_target = None;
            g.last_played_seq = None;
            g.peer_relay_signal_at = None;
            g.remote_speaking = false;
            g.remote_level_db = -60.0;
            g.remote_rms = 0.0;
            g.remote_last_audio = None;
        }
    }

    pub fn is_in_call(&self) -> bool {
        self.shared
            .lock()
            .map(|g| !matches!(g.call_state, CallState::Idle))
            .unwrap_or(false)
    }

    pub fn hangup_and_flush(&self) {
        let send_info = if let Ok(mut g) = self.shared.lock() {
            let mut hangup_targets: Vec<String> = Vec::new();
            if let Some(to_tag) = match &g.call_state {
                CallState::OutgoingRing { friend_id, .. } => g
                    .persist
                    .friends
                    .iter()
                    .find(|f| &f.id == friend_id)
                    .map(|f| f.tag.clone()),
                CallState::IncomingRing { from_tag, .. } => Some(from_tag.clone()),
                CallState::Active { peer_tag, .. } => Some(peer_tag.clone()),
                CallState::Idle => None,
            } {
                hangup_targets.push(to_tag);
            }
            while let Some(act) = g.outgoing_cloud.pop_front() {
                if let OutgoingCloudAction::Signal { to_tag, kind, .. } = act {
                    if kind == "CALL_HANGUP" && !hangup_targets.iter().any(|t| tags_eq(t, &to_tag))
                    {
                        hangup_targets.push(to_tag);
                    }
                }
            }
            g.call_state = CallState::Idle;
            g.turn_permission_target = None;
            g.last_played_seq = None;
            g.peer_relay_signal_at = None;
            g.remote_speaking = false;
            g.remote_level_db = -60.0;
            g.remote_rms = 0.0;
            g.remote_last_audio = None;
            g.outgoing_voice_turn.clear();
            if hangup_targets.is_empty() {
                None
            } else {
                Some((
                    g.persist.cloud_cfg.clone(),
                    g.persist.user_tag.clone(),
                    g.persist.display_name.clone(),
                    hangup_targets,
                ))
            }
        } else {
            None
        };

        #[cfg(windows)]
        if let Some((cfg, my_tag, my_name, to_tags)) = send_info {
            if cfg.is_supabase_configured() {
                let base_url = cfg.supabase_url.trim().trim_end_matches('/');
                let headers = build_supabase_headers(cfg.supabase_anon_key.trim(), false);
                let url = format!("{base_url}/rest/v1/speake_signals");
                for to_tag in to_tags {
                    let payload = serde_json::json!({
                        "from_tag": my_tag.to_lowercase(),
                        "from_name": my_name,
                        "to_tag": to_tag.to_lowercase(),
                        "kind": "CALL_HANGUP",
                        "relay_addr": "",
                    })
                    .to_string();
                    let _ = win_http::request_bytes(
                        "POST",
                        &url,
                        &headers,
                        Some(&payload),
                        1200,
                        "GG-OPT/4.5",
                    );
                }
            }
        }
        #[cfg(not(windows))]
        let _ = send_info;
    }
}

impl Drop for SpeakeService {
    fn drop(&mut self) {
        self.hangup_and_flush();
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn push_chime(queue: &mut VecDeque<PlaybackFrame>, sample_rate: u32, freq_a: f32, freq_b: f32) {
    let n = (sample_rate / 12) as usize;
    for freq in [freq_a, freq_b] {
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            let env = ((i as f32 / n as f32) * std::f32::consts::PI).sin();
            let phase = 2.0 * std::f32::consts::PI * freq * (i as f32 / sample_rate as f32);
            samples.push((phase.sin() * env * 3600.0) as i16);
        }
        queue.push_back(PlaybackFrame {
            sample_rate,
            samples,
            seq: None,
            kind: PlaybackKind::Chime,
        });
    }
}

// ============================================================================
// Supabase REST Sync Loop (Presence, Friends, Persistent Chat, Call Signaling)
// ============================================================================

#[derive(Deserialize)]
struct SupaUserRow {
    tag: String,
    display_name: String,
    #[serde(default)]
    relay_addr: String,
    last_seen_ms: i64,
}

#[derive(Deserialize)]
struct SupaMsgRow {
    id: i64,
    from_tag: String,
    from_name: String,
    body: String,
}

#[derive(Deserialize)]
struct SupaSignalRow {
    id: i64,
    from_tag: String,
    from_name: String,
    kind: String,
    #[serde(default)]
    relay_addr: String,
}

fn upsert_cloud_friend(
    g: &mut SpeakeShared,
    tag: &str,
    name: &str,
    relay_addr: &str,
    last_seen_ms: i64,
    online: bool,
) -> String {
    if let Some(f) = g
        .persist
        .friends
        .iter_mut()
        .find(|f| tags_eq(&f.tag, tag))
    {
        if !name.trim().is_empty() {
            f.name = name.trim().to_string();
        }
        if !relay_addr.trim().is_empty() {
            f.relay_addr = relay_addr.trim().to_string();
        }
        f.last_seen_ms = last_seen_ms;
        if online {
            f.online = true;
        }
        return f.id.clone();
    }
    let id = format!(
        "f_{}",
        unix_ms_now().saturating_add(g.persist.friends.len() as u64 + 1)
    );
    let fallback_name = tag.split_once('#').map(|(n, _)| n).unwrap_or(tag);
    g.persist.friends.push(SpeakeFriend {
        id: id.clone(),
        name: if name.trim().is_empty() {
            fallback_name.to_string()
        } else {
            name.trim().to_string()
        },
        tag: tag.to_string(),
        volume_pct: 100.0,
        messages: Vec::new(),
        unread: 0,
        online,
        last_seen_ms,
        relay_addr: relay_addr.to_string(),
    });
    id
}

fn apply_friend_signal(
    g: &mut SpeakeShared,
    from_tag: &str,
    from_name: &str,
    kind: &str,
    relay_addr: &str,
) {
    let display = if from_name.trim().is_empty() {
        from_tag
            .split_once('#')
            .map(|(n, _)| n)
            .unwrap_or(from_tag)
            .to_string()
    } else {
        from_name.trim().to_string()
    };
    let my_relay = g.turn_relay_addr.clone().unwrap_or_default();

    match kind {
        "FRIEND_REQ" => {
            if let Some(f) = g
                .persist
                .friends
                .iter_mut()
                .find(|f| tags_eq(&f.tag, from_tag))
            {
                if !from_name.trim().is_empty() {
                    f.name = display;
                }
                if !relay_addr.trim().is_empty() {
                    f.relay_addr = relay_addr.trim().to_string();
                }
                f.online = true;
                g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                    to_tag: from_tag.to_string(),
                    kind: "FRIEND_ACCEPT".into(),
                    relay_addr: my_relay,
                    attempts: 0,
                });
            } else if let Some(idx) = g
                .persist
                .friend_requests
                .iter()
                .position(|r| !r.incoming && tags_eq(&r.tag, from_tag))
            {
                let req = g.persist.friend_requests.remove(idx);
                upsert_cloud_friend(
                    g,
                    &req.tag,
                    &display,
                    relay_addr,
                    unix_ms_now() as i64,
                    true,
                );
                g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                    to_tag: req.tag,
                    kind: "FRIEND_ACCEPT".into(),
                    relay_addr: my_relay,
                    attempts: 0,
                });
                g.presence_dirty = true;
            } else if !g
                .persist
                .friend_requests
                .iter()
                .any(|r| r.incoming && tags_eq(&r.tag, from_tag))
            {
                g.persist.friend_requests.push(FriendRequest {
                    tag: from_tag.to_string(),
                    name: display,
                    incoming: true,
                    created_ms: unix_ms_now(),
                });
            }
        }
        "FRIEND_ACCEPT" => {
            let already_friend = g.persist.friends.iter().any(|f| tags_eq(&f.tag, from_tag));
            let pending_out_pos = g
                .persist
                .friend_requests
                .iter()
                .position(|r| !r.incoming && tags_eq(&r.tag, from_tag));
            if pending_out_pos.is_none() && !already_friend {
                return;
            }
            let mut canonical_tag = from_tag.to_string();
            if let Some(pos) = pending_out_pos {
                canonical_tag = g.persist.friend_requests.remove(pos).tag;
            }
            g.persist
                .friend_requests
                .retain(|r| !tags_eq(&r.tag, from_tag));
            upsert_cloud_friend(
                g,
                &canonical_tag,
                &display,
                relay_addr,
                unix_ms_now() as i64,
                true,
            );
            g.presence_dirty = true;
        }
        "FRIEND_DECLINE" | "FRIEND_CANCEL" => {
            g.persist
                .friend_requests
                .retain(|r| !tags_eq(&r.tag, from_tag));
        }
        _ => {}
    }
}

#[cfg(windows)]
fn run_supabase_loop(
    shared: Arc<Mutex<SpeakeShared>>,
    stop_flag: Arc<AtomicBool>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let mut last_presence = Instant::now() - Duration::from_secs(10);
    let mut last_poll = Instant::now() - Duration::from_secs(5);
    let mut prev_gen = 0u64;
    let mut prev_url = String::new();
    let mut sig_cursor_synced = false;
    let mut peer_offline_since: Option<Instant> = None;
    let mut liveness_track: std::collections::HashMap<String, (i64, Option<Instant>)> =
        std::collections::HashMap::new();

    while !stop_flag.load(Ordering::Relaxed) {
        let (cfg, my_tag, my_name, my_relay, cur_gen, force_presence) =
            if let Ok(mut g) = shared.lock() {
                let pd = std::mem::take(&mut g.presence_dirty);
                (
                    g.persist.cloud_cfg.clone(),
                    g.persist.user_tag.clone(),
                    g.persist.display_name.clone(),
                    g.turn_relay_addr.clone().unwrap_or_default(),
                    g.supabase_reconnect_gen,
                    pd,
                )
            } else {
                break;
            };
        let my_tag_lc = my_tag.to_lowercase();

        if cur_gen != prev_gen {
            prev_gen = cur_gen;
            last_presence = Instant::now() - Duration::from_secs(10);
            last_poll = Instant::now() - Duration::from_secs(5);
            let url_now = cfg.supabase_url.trim().to_string();
            if !prev_url.is_empty() && prev_url != url_now {
                sig_cursor_synced = false;
                liveness_track.clear();
            }
            prev_url = url_now;
        }

        if !cfg.is_supabase_configured() {
            if let Ok(mut g) = shared.lock() {
                g.supabase_connected = false;
                g.supabase_latency_ms = None;
            }
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }

        let base_url = cfg.supabase_url.trim().trim_end_matches('/');
        let key = cfg.supabase_anon_key.trim();
        let headers = build_supabase_headers(key, false);
        let upsert_headers = build_supabase_headers(key, true);

        // 1. Drain outgoing chat messages and call signals immediately (with transient retry up to 3x)
        let max_drain = shared
            .lock()
            .map(|g| g.outgoing_cloud.len())
            .unwrap_or(0);
        for _ in 0..max_drain {
            let next_act = shared
                .lock()
                .ok()
                .and_then(|mut g| g.outgoing_cloud.pop_front());
            let Some(act) = next_act else {
                break;
            };
            match act {
                OutgoingCloudAction::Chat {
                    local_friend_id,
                    local_msg_id,
                    to_tag,
                    body,
                    attempts,
                } => {
                    let payload = serde_json::json!({
                        "from_tag": my_tag_lc,
                        "from_name": my_name,
                        "to_tag": to_tag.to_lowercase(),
                        "body": body,
                    })
                    .to_string();
                    let url = format!("{base_url}/rest/v1/speake_messages");
                    let timeout_ms = if payload.len() > 4096 { 15_000 } else { 4_500 };
                    match win_http::request_bytes(
                        "POST",
                        &url,
                        &headers,
                        Some(&payload),
                        timeout_ms,
                        "GG-OPT/4.5",
                    ) {
                        Ok((code, _)) if (200..300).contains(&code) => {
                            let persist_clone = if let Ok(mut g) = shared.lock() {
                                if let Some(f) =
                                    g.persist.friends.iter_mut().find(|f| f.id == local_friend_id)
                                {
                                    for m in f.messages.iter_mut().rev().take(16) {
                                        if m.outgoing && m.id == local_msg_id {
                                            m.delivered = true;
                                            break;
                                        }
                                    }
                                    Some(g.persist.clone())
                                } else {
                                    None
                                }
                            } else {
                                None
                            };
                            if let Some(p) = persist_clone {
                                let _ = p.save();
                            }
                            (wake)();
                        }
                        Ok((code, _)) if (400..500).contains(&code) && code != 429 => {}
                        _ if attempts < 2 => {
                            if let Ok(mut g) = shared.lock() {
                                g.outgoing_cloud.push_front(OutgoingCloudAction::Chat {
                                    local_friend_id,
                                    local_msg_id,
                                    to_tag,
                                    body,
                                    attempts: attempts + 1,
                                });
                            }
                            break;
                        }
                        _ => {}
                    }
                }
                OutgoingCloudAction::Signal {
                    to_tag,
                    kind,
                    relay_addr,
                    attempts,
                } => {
                    let payload = serde_json::json!({
                        "from_tag": my_tag_lc,
                        "from_name": my_name,
                        "to_tag": to_tag.to_lowercase(),
                        "kind": kind,
                        "relay_addr": relay_addr,
                    })
                    .to_string();
                    let url = format!("{base_url}/rest/v1/speake_signals");
                    match win_http::request("POST", &url, &headers, Some(&payload)) {
                        Ok((code, _)) if (200..300).contains(&code) => {}
                        Ok((code, _)) if (400..500).contains(&code) && code != 429 => {}
                        _ if attempts < 2 => {
                            if let Ok(mut g) = shared.lock() {
                                g.outgoing_cloud.push_front(OutgoingCloudAction::Signal {
                                    to_tag,
                                    kind,
                                    relay_addr,
                                    attempts: attempts + 1,
                                });
                            }
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        // 2. Presence heartbeat & friends lookup (every 5s, or immediately on TURN relay change)
        if force_presence || last_presence.elapsed() >= Duration::from_secs(5) {
            last_presence = Instant::now();
            let t0 = Instant::now();
            let now_ms = unix_ms_now() as i64;
            let user_body = serde_json::json!({
                "tag": my_tag_lc,
                "display_name": my_name,
                "relay_addr": my_relay,
                "last_seen_ms": now_ms,
            })
            .to_string();
            let upsert_url = format!("{base_url}/rest/v1/speake_users?on_conflict=tag");
            match win_http::request("POST", &upsert_url, &upsert_headers, Some(&user_body)) {
                Ok((code, _body)) if (200..300).contains(&code) => {
                    let rtt = t0.elapsed().as_millis().min(9999) as u32;
                    let friend_tags: Vec<String> = shared
                        .lock()
                        .map(|g| {
                            g.persist
                                .friends
                                .iter()
                                .map(|f| f.tag.to_lowercase())
                                .collect()
                        })
                        .unwrap_or_default();

                    if !friend_tags.is_empty() {
                        let in_list: Vec<String> = friend_tags
                            .iter()
                            .map(|t| {
                                let safe = t.replace('\\', "\\\\").replace('"', "\\\"");
                                url_encode_component(&format!("\"{safe}\""))
                            })
                            .collect();
                        let query_url = format!(
                            "{base_url}/rest/v1/speake_users?tag=in.({})&select=tag,display_name,relay_addr,last_seen_ms",
                            in_list.join(",")
                        );
                        if let Ok((200..=299, json_str)) =
                            win_http::request("GET", &query_url, &headers, None)
                        {
                            if let Ok(rows) = serde_json::from_str::<Vec<SupaUserRow>>(&json_str) {
                                let now_chk = unix_ms_now() as i64;
                                let now_inst = Instant::now();
                                for row in &rows {
                                    let k = row.tag.to_lowercase();
                                    let entry = liveness_track
                                        .entry(k)
                                        .or_insert((row.last_seen_ms, None));
                                    if row.last_seen_ms > entry.0 {
                                        entry.0 = row.last_seen_ms;
                                        entry.1 = Some(now_inst);
                                    }
                                }
                                if let Ok(mut g) = shared.lock() {
                                    let recent_relay_sig = g
                                        .peer_relay_signal_at
                                        .map(|t| t.elapsed() < Duration::from_secs(10))
                                        .unwrap_or(false);
                                    for f in &mut g.persist.friends {
                                        if let Some(row) =
                                            rows.iter().find(|r| tags_eq(&r.tag, &f.tag))
                                        {
                                            if !row.display_name.trim().is_empty() {
                                                f.name = row.display_name.trim().to_string();
                                            }
                                            if !row.relay_addr.trim().is_empty() {
                                                f.relay_addr = row.relay_addr.trim().to_string();
                                            }
                                            f.last_seen_ms = row.last_seen_ms;
                                            let adv_online = liveness_track
                                                .get(&row.tag.to_lowercase())
                                                .and_then(|(_, changed_at)| changed_at.as_ref())
                                                .map(|changed_at| {
                                                    changed_at.elapsed() <= Duration::from_secs(24)
                                                })
                                                .unwrap_or(false);
                                            let wall_online =
                                                now_chk.saturating_sub(row.last_seen_ms) <= 22_000;
                                            f.online = adv_online || wall_online;
                                        } else {
                                            f.online = false;
                                        }
                                    }
                                    // Keep active call peer relay up to date & detect dead peer
                                    let mut new_perm_target: Option<SocketAddr> = None;
                                    let active_peer_info = if let CallState::Active {
                                        peer_tag,
                                        peer_relay_addr,
                                        ..
                                    } = &mut g.call_state
                                    {
                                        if let Some(row) =
                                            rows.iter().find(|r| tags_eq(&r.tag, peer_tag))
                                        {
                                            if !row.relay_addr.is_empty()
                                                && (peer_relay_addr.is_empty() || !recent_relay_sig)
                                                && *peer_relay_addr != row.relay_addr
                                            {
                                                *peer_relay_addr = row.relay_addr.clone();
                                                if let Ok(sa) = row.relay_addr.parse::<SocketAddr>()
                                                {
                                                    new_perm_target = Some(sa);
                                                }
                                            }
                                            let adv_online = liveness_track
                                                .get(&row.tag.to_lowercase())
                                                .and_then(|(_, changed_at)| changed_at.as_ref())
                                                .map(|changed_at| {
                                                    changed_at.elapsed() <= Duration::from_secs(24)
                                                })
                                                .unwrap_or(false);
                                            let wall_online =
                                                now_chk.saturating_sub(row.last_seen_ms) <= 22_000;
                                            Some((adv_online || wall_online, peer_tag.clone()))
                                        } else {
                                            Some((false, peer_tag.clone()))
                                        }
                                    } else {
                                        None
                                    };
                                    if let Some(sa) = new_perm_target {
                                        g.turn_permission_target = Some(sa);
                                    }

                                    match active_peer_info {
                                        Some((false, pt)) => {
                                            let audio_silent = g
                                                .remote_last_audio
                                                .map(|t| t.elapsed() >= Duration::from_secs(30))
                                                .unwrap_or(true);
                                            if audio_silent {
                                                let since =
                                                    peer_offline_since.get_or_insert_with(Instant::now);
                                                if since.elapsed() >= Duration::from_secs(35) {
                                                    g.outgoing_cloud.push_back(
                                                        OutgoingCloudAction::Signal {
                                                            to_tag: pt,
                                                            kind: "CALL_HANGUP".into(),
                                                            relay_addr: String::new(),
                                                            attempts: 0,
                                                        },
                                                    );
                                                    if g.persist.voice_cfg.call_sounds {
                                                        let sr = g
                                                            .persist
                                                            .voice_cfg
                                                            .quality
                                                            .sample_rate();
                                                        push_chime(
                                                            &mut g.playback_queue,
                                                            sr,
                                                            440.0,
                                                            329.63,
                                                        );
                                                    }
                                                    g.call_state = CallState::Idle;
                                                    g.turn_permission_target = None;
                                                    g.remote_speaking = false;
                                                    g.remote_level_db = -60.0;
                                                    g.remote_rms = 0.0;
                                                    g.remote_last_audio = None;
                                                    peer_offline_since = None;
                                                }
                                            } else {
                                                peer_offline_since = None;
                                            }
                                        }
                                        _ => {
                                            peer_offline_since = None;
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        peer_offline_since = None;
                    }

                    if let Ok(mut g) = shared.lock() {
                        g.supabase_connected = true;
                        g.supabase_latency_ms = Some(rtt);
                        g.supabase_error = None;
                    }
                    (wake)();
                }
                Ok((code, body)) => {
                    if let Ok(mut g) = shared.lock() {
                        g.supabase_connected = false;
                        g.supabase_error = Some(format!(
                            "HTTP {code}: {}",
                            body.chars().take(120).collect::<String>()
                        ));
                    }
                }
                Err(e) => {
                    if let Ok(mut g) = shared.lock() {
                        g.supabase_connected = false;
                        g.supabase_error = Some(e);
                    }
                }
            }
        }

        // 2b. Ring timeouts (40s outgoing, 45s incoming)
        {
            let mut timed_out = false;
            if let Ok(mut g) = shared.lock() {
                match g.call_state.clone() {
                    CallState::OutgoingRing {
                        friend_id,
                        started_at,
                    } if started_at.elapsed() >= Duration::from_secs(40) => {
                        if let Some(to_tag) = g
                            .persist
                            .friends
                            .iter()
                            .find(|f| f.id == friend_id)
                            .map(|f| f.tag.clone())
                        {
                            g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                                to_tag,
                                kind: "CALL_HANGUP".into(),
                                relay_addr: String::new(),
                                attempts: 0,
                            });
                        }
                        g.call_state = CallState::Idle;
                        g.turn_permission_target = None;
                        timed_out = true;
                    }
                    CallState::IncomingRing { started_at, .. }
                        if started_at.elapsed() >= Duration::from_secs(45) =>
                    {
                        g.call_state = CallState::Idle;
                        g.turn_permission_target = None;
                        timed_out = true;
                    }
                    _ => {}
                }
            }
            if timed_out {
                (wake)();
            }
        }

        // 3. Poll incoming messages & call signals (every 1.2s)
        if last_poll.elapsed() >= Duration::from_millis(1200) {
            last_poll = Instant::now();
            let enc_tag = url_encode_component(&my_tag_lc);

            // Sync signal cursor on first run: drain all queued offline friend requests, skipping old CALL_* rows
            if !sig_cursor_synced {
                for _page in 0..8 {
                    let last_sig_on_boot = shared
                        .lock()
                        .map(|g| g.persist.last_sig_id)
                        .unwrap_or(0);
                    let sync_url = if last_sig_on_boot > 0 {
                        format!(
                            "{base_url}/rest/v1/speake_signals?to_tag=eq.{enc_tag}&id=gt.{last_sig_on_boot}&select=id,from_tag,from_name,kind,relay_addr&order=id.asc&limit=50"
                        )
                    } else {
                        format!(
                            "{base_url}/rest/v1/speake_signals?to_tag=eq.{enc_tag}&select=id,from_tag,from_name,kind,relay_addr&order=id.desc&limit=30"
                        )
                    };
                    let Ok((200..=299, s_json)) = win_http::request("GET", &sync_url, &headers, None) else {
                        break;
                    };
                    let Ok(mut rows) = serde_json::from_str::<Vec<SupaSignalRow>>(&s_json) else {
                        break;
                    };
                    let row_count = rows.len();
                    if last_sig_on_boot == 0 {
                        rows.reverse();
                    }
                    if !rows.is_empty() {
                        let persist_clone = if let Ok(mut g) = shared.lock() {
                            for s in rows {
                                if s.id > g.persist.last_sig_id {
                                    g.persist.last_sig_id = s.id;
                                }
                                if matches!(
                                    s.kind.as_str(),
                                    "FRIEND_REQ" | "FRIEND_ACCEPT" | "FRIEND_DECLINE" | "FRIEND_CANCEL"
                                ) {
                                    apply_friend_signal(
                                        &mut g,
                                        &s.from_tag,
                                        &s.from_name,
                                        &s.kind,
                                        &s.relay_addr,
                                    );
                                }
                            }
                            Some(g.persist.clone())
                        } else {
                            None
                        };
                        if let Some(p) = persist_clone {
                            let _ = p.save();
                        }
                        (wake)();
                    }
                    if last_sig_on_boot == 0 || row_count < 50 {
                        sig_cursor_synced = true;
                        break;
                    }
                }
            }

            let last_sig_id = shared
                .lock()
                .map(|g| g.persist.last_sig_id)
                .unwrap_or(0);

            // Signals FIRST (so FRIEND_ACCEPT unlocks immediate chat messages on the same poll)
            let sig_url = format!(
                "{base_url}/rest/v1/speake_signals?to_tag=eq.{enc_tag}&id=gt.{last_sig_id}&order=id.asc&limit=30"
            );
            let mut sig_poll_ok = false;
            let mut sig_count = 0usize;
            if sig_cursor_synced {
                if let Ok((200..=299, s_json)) = win_http::request("GET", &sig_url, &headers, None) {
                    if let Ok(sigs) = serde_json::from_str::<Vec<SupaSignalRow>>(&s_json) {
                        sig_poll_ok = true;
                        sig_count = sigs.len();
                        if !sigs.is_empty() {
                            let persist_clone = if let Ok(mut g) = shared.lock() {
                                for s in sigs {
                                    if s.id > g.persist.last_sig_id {
                                        g.persist.last_sig_id = s.id;
                                    }
                                    if matches!(
                                        s.kind.as_str(),
                                        "FRIEND_REQ" | "FRIEND_ACCEPT" | "FRIEND_DECLINE" | "FRIEND_CANCEL"
                                    ) {
                                        apply_friend_signal(
                                            &mut g,
                                            &s.from_tag,
                                            &s.from_name,
                                            &s.kind,
                                            &s.relay_addr,
                                        );
                                        continue;
                                    }

                                    let Some(fid) = g
                                        .persist
                                        .friends
                                        .iter()
                                        .find(|f| tags_eq(&f.tag, &s.from_tag))
                                        .map(|f| f.id.clone())
                                    else {
                                        continue;
                                    };
                                    if let Some(f) = g.persist.friends.iter_mut().find(|f| f.id == fid) {
                                        if !s.from_name.trim().is_empty() {
                                            f.name = s.from_name.trim().to_string();
                                        }
                                        if !s.relay_addr.trim().is_empty() {
                                            f.relay_addr = s.relay_addr.trim().to_string();
                                        }
                                        f.last_seen_ms = unix_ms_now() as i64;
                                        f.online = true;
                                    }
                                    match s.kind.as_str() {
                                        "CALL_RING" => {
                                            let fname = g
                                                .persist
                                                .friends
                                                .iter()
                                                .find(|f| f.id == fid)
                                                .map(|f| f.name.clone())
                                                .unwrap_or_else(|| s.from_name.clone());
                                            match g.call_state.clone() {
                                                CallState::Idle => {
                                                    if g.persist.voice_cfg.call_sounds {
                                                        let sr = g
                                                            .persist
                                                            .voice_cfg
                                                            .quality
                                                            .sample_rate();
                                                        push_chime(
                                                            &mut g.playback_queue,
                                                            sr,
                                                            659.25,
                                                            783.99,
                                                        );
                                                    }
                                                    g.call_state = CallState::IncomingRing {
                                                        friend_id: fid,
                                                        friend_name: fname,
                                                        from_tag: s.from_tag,
                                                        relay_addr: s.relay_addr,
                                                        started_at: Instant::now(),
                                                    };
                                                }
                                                CallState::OutgoingRing { friend_id, .. }
                                                    if friend_id == fid =>
                                                {
                                                    // Glare: both called simultaneously -> auto-accept cleanly
                                                    let peer_relay = if !s.relay_addr.is_empty() {
                                                        s.relay_addr.clone()
                                                    } else {
                                                        g.persist
                                                            .friends
                                                            .iter()
                                                            .find(|f| f.id == fid)
                                                            .map(|f| f.relay_addr.clone())
                                                            .unwrap_or_default()
                                                    };
                                                    let my_rel =
                                                        g.turn_relay_addr.clone().unwrap_or_default();
                                                    g.outgoing_cloud.push_back(
                                                        OutgoingCloudAction::Signal {
                                                            to_tag: s.from_tag.clone(),
                                                            kind: "CALL_ACCEPT".into(),
                                                            relay_addr: my_rel,
                                                            attempts: 0,
                                                        },
                                                    );
                                                    g.turn_permission_target =
                                                        peer_relay.parse::<SocketAddr>().ok();
                                                    g.playback_queue.clear();
                                                    g.mic_test_active = false;
                                                    g.packets_sent = 0;
                                                    g.packets_recv = 0;
                                                    g.last_played_seq = None;
                                                    g.peer_relay_signal_at = Some(Instant::now());
                                                    g.remote_speaking = false;
                                                    g.remote_level_db = -60.0;
                                                    g.remote_rms = 0.0;
                                                    g.remote_last_audio = None;
                                                    g.outgoing_voice_turn.clear();
                                                    if g.persist.voice_cfg.call_sounds {
                                                        let sr = g
                                                            .persist
                                                            .voice_cfg
                                                            .quality
                                                            .sample_rate();
                                                        push_chime(
                                                            &mut g.playback_queue,
                                                            sr,
                                                            523.25,
                                                            659.25,
                                                        );
                                                    }
                                                    g.call_state = CallState::Active {
                                                        friend_id: fid,
                                                        friend_name: fname,
                                                        peer_tag: s.from_tag,
                                                        peer_relay_addr: peer_relay,
                                                        started_at: Instant::now(),
                                                    };
                                                }
                                                _ => {}
                                            }
                                        }
                                        "CALL_ACCEPT" => {
                                            if let CallState::OutgoingRing { friend_id, .. } =
                                                g.call_state.clone()
                                            {
                                                if friend_id == fid {
                                                    let peer_relay = if !s.relay_addr.is_empty() {
                                                        s.relay_addr.clone()
                                                    } else {
                                                        g.persist
                                                            .friends
                                                            .iter()
                                                            .find(|f| f.id == fid)
                                                            .map(|f| f.relay_addr.clone())
                                                            .unwrap_or_default()
                                                    };
                                                    g.turn_permission_target =
                                                        peer_relay.parse::<SocketAddr>().ok();
                                                    g.playback_queue.clear();
                                                    g.mic_test_active = false;
                                                    g.packets_sent = 0;
                                                    g.packets_recv = 0;
                                                    g.last_played_seq = None;
                                                    g.peer_relay_signal_at = Some(Instant::now());
                                                    g.remote_speaking = false;
                                                    g.remote_level_db = -60.0;
                                                    g.remote_rms = 0.0;
                                                    g.remote_last_audio = None;
                                                    g.outgoing_voice_turn.clear();
                                                    if g.persist.voice_cfg.call_sounds {
                                                        let sr = g
                                                            .persist
                                                            .voice_cfg
                                                            .quality
                                                            .sample_rate();
                                                        push_chime(
                                                            &mut g.playback_queue,
                                                            sr,
                                                            523.25,
                                                            659.25,
                                                        );
                                                    }
                                                    g.call_state = CallState::Active {
                                                        friend_id: fid,
                                                        friend_name: s.from_name,
                                                        peer_tag: s.from_tag,
                                                        peer_relay_addr: peer_relay,
                                                        started_at: Instant::now(),
                                                    };
                                                }
                                            }
                                        }
                                        "CALL_RELAY" => {
                                            if !s.relay_addr.is_empty() {
                                                if let Ok(sa) = s.relay_addr.parse::<SocketAddr>() {
                                                    match &mut g.call_state {
                                                        CallState::Active {
                                                            friend_id,
                                                            peer_relay_addr,
                                                            ..
                                                        } if friend_id == &fid => {
                                                            *peer_relay_addr = s.relay_addr.clone();
                                                            g.turn_permission_target = Some(sa);
                                                            g.peer_relay_signal_at = Some(Instant::now());
                                                        }
                                                        CallState::OutgoingRing {
                                                            friend_id, ..
                                                        } if friend_id == &fid => {
                                                            g.turn_permission_target = Some(sa);
                                                        }
                                                        CallState::IncomingRing {
                                                            friend_id,
                                                            relay_addr,
                                                            ..
                                                        } if friend_id == &fid => {
                                                            *relay_addr = s.relay_addr.clone();
                                                        }
                                                        _ => {}
                                                    }
                                                }
                                            }
                                        }
                                        "CALL_HANGUP" => {
                                            let matching = match &g.call_state {
                                                CallState::Active { peer_tag, .. } => {
                                                    tags_eq(peer_tag, &s.from_tag)
                                                }
                                                CallState::IncomingRing { from_tag, .. } => {
                                                    tags_eq(from_tag, &s.from_tag)
                                                }
                                                CallState::OutgoingRing { friend_id, .. } => {
                                                    *friend_id == fid
                                                }
                                                CallState::Idle => false,
                                            };
                                            if matching {
                                                g.call_state = CallState::Idle;
                                                g.turn_permission_target = None;
                                                g.last_played_seq = None;
                                                g.peer_relay_signal_at = None;
                                                g.remote_speaking = false;
                                                g.remote_level_db = -60.0;
                                                g.remote_rms = 0.0;
                                                g.remote_last_audio = None;
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                Some(g.persist.clone())
                            } else {
                                None
                            };
                            if let Some(p) = persist_clone {
                                let _ = p.save();
                            }
                            (wake)();
                        }
                    }
                }
            }

            // Messages (only from accepted friends, once signals are caught up)
            let last_msg_id = shared
                .lock()
                .map(|g| g.persist.last_msg_id)
                .unwrap_or(0);
            let msg_url = format!(
                "{base_url}/rest/v1/speake_messages?to_tag=eq.{enc_tag}&id=gt.{last_msg_id}&order=id.asc&limit=50"
            );
            if sig_cursor_synced && sig_poll_ok && sig_count < 30 {
                if let Ok((200..=299, m_bytes)) = win_http::request_bytes(
                    "GET",
                    &msg_url,
                    &headers,
                    None,
                    15_000,
                    "GG-OPT/4.5",
                ) {
                let m_json = String::from_utf8_lossy(&m_bytes);
                if let Ok(msgs) = serde_json::from_str::<Vec<SupaMsgRow>>(&m_json) {
                    if !msgs.is_empty() {
                        let persist_clone = if let Ok(mut g) = shared.lock() {
                            for m in msgs {
                                if m.id > g.persist.last_msg_id {
                                    g.persist.last_msg_id = m.id;
                                }
                                if let Some(f) = g
                                    .persist
                                    .friends
                                    .iter_mut()
                                    .find(|f| tags_eq(&f.tag, &m.from_tag))
                                {
                                    if !m.from_name.trim().is_empty() {
                                        f.name = m.from_name.trim().to_string();
                                    }
                                    f.online = true;
                                    f.last_seen_ms = unix_ms_now() as i64;
                                    let sender_name = f.name.clone();
                                    f.messages.push(ChatMessage {
                                        id: m.id as u64,
                                        outgoing: false,
                                        sender: sender_name,
                                        text: m.body,
                                        timestamp: current_hhmm(),
                                        delivered: true,
                                    });
                                    if f.messages.len() > 250 {
                                        let drop_n = f.messages.len() - 250;
                                        f.messages.drain(0..drop_n);
                                    }
                                    f.unread = f.unread.saturating_add(1);
                                }
                            }
                            Some(g.persist.clone())
                        } else {
                            None
                        };
                        if let Some(p) = persist_clone {
                            let _ = p.save();
                        }
                        (wake)();
                    }
                }
                }
            }
        }

        std::thread::sleep(Duration::from_millis(80));
    }
}

// ============================================================================
// RFC 5766 WebRTC TURN Voice Relay Loop (100% Cloud Voice — Zero P2P)
// ============================================================================

#[cfg(windows)]
fn disable_udp_connreset(sock: &UdpSocket) {
    use crate::to_wide_null;
    use std::ffi::c_void;
    use std::os::windows::io::AsRawSocket;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type WsaIoctlFn = unsafe extern "system" fn(
        usize,
        u32,
        *const c_void,
        u32,
        *mut c_void,
        u32,
        *mut u32,
        *mut c_void,
        *mut c_void,
    ) -> i32;

    const SIO_UDP_CONNRESET: u32 = 0x9800_000C;
    static WSA_IOCTL: OnceLock<Option<WsaIoctlFn>> = OnceLock::new();
    let f_opt = *WSA_IOCTL.get_or_init(|| unsafe {
        let dll = to_wide_null("ws2_32.dll");
        let h = LoadLibraryW(dll.as_ptr());
        if h.is_null() {
            None
        } else {
            GetProcAddress(h, b"WSAIoctl\0".as_ptr()).map(|p| std::mem::transmute_copy(&p))
        }
    });
    if let Some(wsa_ioctl) = f_opt {
        let enable: u32 = 0;
        let mut bytes_ret: u32 = 0;
        unsafe {
            let _ = wsa_ioctl(
                sock.as_raw_socket() as usize,
                SIO_UDP_CONNRESET,
                &enable as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
                std::ptr::null_mut(),
                0,
                &mut bytes_ret,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
}

fn bind_turn_udp_socket() -> Option<UdpSocket> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = sock.set_nonblocking(true);
    #[cfg(windows)]
    disable_udp_connreset(&sock);
    Some(sock)
}

enum TurnTransport {
    Udp(UdpSocket),
    Tcp {
        stream: std::net::TcpStream,
        rx_buf: Vec<u8>,
    },
}

impl TurnTransport {
    fn connect_tcp(sa: SocketAddr) -> Option<Self> {
        let stream = std::net::TcpStream::connect_timeout(&sa, Duration::from_secs(3)).ok()?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_nonblocking(true);
        Some(Self::Tcp {
            stream,
            rx_buf: Vec::with_capacity(4096),
        })
    }

    fn is_tcp(&self) -> bool {
        matches!(self, Self::Tcp { .. })
    }

    fn send_to(&mut self, buf: &[u8], addr: SocketAddr) -> std::io::Result<usize> {
        use std::io::Write;
        match self {
            Self::Udp(u) => u.send_to(buf, addr),
            Self::Tcp { stream, .. } => {
                // RFC 5766 §11.5: ChannelData over TCP must be padded to a 4-byte boundary.
                let is_channel_data = !buf.is_empty() && (buf[0] & 0xC0) == 0x40;
                let pad = if is_channel_data {
                    (4 - (buf.len() % 4)) % 4
                } else {
                    0
                };
                if pad == 0 {
                    stream.write_all(buf)?;
                } else {
                    let mut framed = Vec::with_capacity(buf.len() + pad);
                    framed.extend_from_slice(buf);
                    framed.resize(buf.len() + pad, 0);
                    stream.write_all(&framed)?;
                }
                Ok(buf.len())
            }
        }
    }

    fn recv_from(
        &mut self,
        out: &mut [u8],
        srv_sa: SocketAddr,
    ) -> std::io::Result<(usize, SocketAddr)> {
        use std::io::Read;
        match self {
            Self::Udp(u) => u.recv_from(out),
            Self::Tcp { stream, rx_buf } => {
                let mut tmp = [0u8; 2048];
                loop {
                    match stream.read(&mut tmp) {
                        Ok(0) => {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::UnexpectedEof,
                                "TURN TCP closed",
                            ));
                        }
                        Ok(n) => {
                            rx_buf.extend_from_slice(&tmp[..n]);
                            if rx_buf.len() >= 16384 {
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(e) => return Err(e),
                    }
                }
                if let Some((frame_len, drain_len)) = extract_turn_tcp_frame_len(rx_buf) {
                    let copy_len = frame_len.min(out.len());
                    out[..copy_len].copy_from_slice(&rx_buf[..copy_len]);
                    rx_buf.drain(..drain_len);
                    Ok((copy_len, srv_sa))
                } else if rx_buf.len() >= 4
                    && (rx_buf[0] & 0xC0) != 0x00
                    && (rx_buf[0] & 0xC0) != 0x40
                {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "TURN TCP framing desync",
                    ))
                } else {
                    Err(std::io::Error::from(std::io::ErrorKind::WouldBlock))
                }
            }
        }
    }
}

/// Parse RFC 5766 §11.5 STUN / ChannelData frame length from a TCP stream buffer.
/// Returns `Some((logical_len, padded_stream_len))` once a full frame is buffered.
fn extract_turn_tcp_frame_len(buf: &[u8]) -> Option<(usize, usize)> {
    if buf.len() < 4 {
        return None;
    }
    let top2 = buf[0] & 0xC0;
    let payload_len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
    if top2 == 0x00 {
        let total = 20 + payload_len;
        if buf.len() >= total {
            Some((total, total))
        } else {
            None
        }
    } else if top2 == 0x40 {
        let logical = 4 + payload_len;
        let padded = (logical + 3) & !3;
        if buf.len() >= padded {
            Some((logical, padded))
        } else {
            None
        }
    } else {
        None
    }
}

fn bind_turn_transport(prefer_tcp: bool, srv_sa: Option<SocketAddr>) -> Option<TurnTransport> {
    if prefer_tcp {
        if let Some(sa) = srv_sa {
            if let Some(t) = TurnTransport::connect_tcp(sa) {
                return Some(t);
            }
        }
    }
    bind_turn_udp_socket().map(TurnTransport::Udp)
}

fn next_tx_id(seq: &mut u64, tag: &[u8; 4]) -> [u8; 12] {
    *seq = seq.wrapping_add(1);
    let mut tx = [0u8; 12];
    tx[0..8].copy_from_slice(&seq.to_le_bytes());
    tx[8..12].copy_from_slice(tag);
    tx
}

fn insert_remote_frame_locked(
    g: &mut SpeakeShared,
    sr: u32,
    seq: u32,
    samples: Vec<i16>,
) {
    if samples.is_empty() {
        return;
    }
    let stale_or_dup = g
        .last_played_seq
        .map(|last| (seq.wrapping_sub(last) as i32) <= 0)
        .unwrap_or(false)
        || g.playback_queue
            .iter()
            .any(|f| f.kind == PlaybackKind::Remote && f.seq == Some(seq));
    if stale_or_dup {
        return;
    }
    let max_q = ((g.persist.voice_cfg.jitter_buffer_ms / 20).clamp(1, 6) as usize).max(4) * 2;
    while g.playback_queue.len() >= max_q {
        if let Some(pos) = g
            .playback_queue
            .iter()
            .position(|f| f.kind != PlaybackKind::Chime)
        {
            g.playback_queue.remove(pos);
        } else {
            break;
        }
    }
    let insert_at = g
        .playback_queue
        .iter()
        .position(|f| match (f.kind, f.seq) {
            (PlaybackKind::Remote, Some(existing_seq)) => {
                (seq.wrapping_sub(existing_seq) as i32) < 0
            }
            _ => false,
        })
        .unwrap_or(g.playback_queue.len());
    g.playback_queue.insert(
        insert_at,
        PlaybackFrame {
            sample_rate: sr,
            samples,
            seq: Some(seq),
            kind: PlaybackKind::Remote,
        },
    );
}

fn enqueue_decoded_remote_frame(shared: &Arc<Mutex<SpeakeShared>>, data: &[u8]) {
    let Some((seq, sr_khz, count, cur_adpcm, prev_adpcm)) = decode_voice_payload_fec(data) else {
        return;
    };
    let sr = (sr_khz as u32 * 1000).clamp(8_000, 48_000);
    let cur_samples = decode_adpcm(cur_adpcm, count as usize);
    let prev_samples = prev_adpcm
        .map(|p| decode_adpcm(p, count as usize))
        .filter(|s| !s.is_empty());

    if let Ok(mut g) = shared.lock() {
        g.packets_recv = g.packets_recv.saturating_add(1);
        if matches!(g.call_state, CallState::Active { .. }) {
            if let Some(prev) = prev_samples {
                insert_remote_frame_locked(&mut g, sr, seq.wrapping_sub(1), prev);
            }
            insert_remote_frame_locked(&mut g, sr, seq, cur_samples);
        }
    }
}

fn run_turn_voice_loop(shared: Arc<Mutex<SpeakeShared>>, stop_flag: Arc<AtomicBool>) {
    #[cfg(windows)]
    win_audio::elevate_audio_thread_priority();

    let mut sock: Option<TurnTransport> = None;
    let mut prefer_tcp = false;
    let mut udp_alloc_attempts: u8 = 0;
    let mut cfg = CloudConfig::default();
    let mut active_turn_server = String::new();
    let mut active_turn_user = String::new();
    let mut active_turn_pass = String::new();
    let mut cf_creds_fetched_at: Option<Instant> = None;
    let mut last_cf_fetch_try: Option<Instant> = None;
    let mut cf_refresh_needed = false;
    let mut turn_sa: Option<SocketAddr> = None;
    let mut realm = String::new();
    let mut nonce = String::new();
    let mut relayed_addr: Option<SocketAddr> = None;
    let mut alloc_lifetime_secs: u32 = 240;
    let mut last_alloc_try = Instant::now() - Duration::from_secs(30);
    let mut last_refresh = Instant::now();
    let mut refresh_pending_since: Option<Instant> = None;
    let mut refresh_attempts: u8 = 0;
    let mut last_perm_addr: Option<SocketAddr> = None;
    let mut pending_perm_tx: Option<([u8; 12], SocketAddr)> = None;
    let mut perm_confirmed_for: Option<SocketAddr> = None;
    let mut last_perm_sent = Instant::now() - Duration::from_secs(300);
    let mut pending_chan_tx: Option<([u8; 12], SocketAddr)> = None;
    let mut channel_bound_for: Option<SocketAddr> = None;
    let mut last_chan_sent = Instant::now() - Duration::from_secs(300);
    let mut last_ping_sent = Instant::now() - Duration::from_secs(10);
    let mut pending_ping: Option<([u8; 12], Instant)> = None;
    let mut auth_fail_streak: u8 = 0;
    let mut auth_backoff_until: Option<Instant> = None;
    let mut last_resolve_try = Instant::now() - Duration::from_secs(10);
    let mut missed_pings: u8 = 0;
    let mut pending_alloc_tx: Option<[u8; 12]> = None;
    let mut pending_refresh_tx: Option<[u8; 12]> = None;
    let mut tx_seq: u64 = unix_ms_now().max(1);
    let mut prev_gen = 0u64;
    let mut recv_buf = [0u8; 4096];

    let resolve_turn = |server: &str| -> Option<SocketAddr> {
        server
            .trim()
            .to_socket_addrs()
            .ok()
            .and_then(|mut it| it.find(|a| a.is_ipv4()))
    };

    while !stop_flag.load(Ordering::Relaxed) {
        let (cur_gen, perm_target, in_call, updated_cfg) = if let Ok(g) = shared.lock() {
            let need_cfg = g.turn_reconnect_gen != prev_gen;
            (
                g.turn_reconnect_gen,
                g.turn_permission_target,
                matches!(g.call_state, CallState::Active { .. }),
                if need_cfg {
                    Some(g.persist.cloud_cfg.clone())
                } else {
                    None
                },
            )
        } else {
            break;
        };

        if let Some(new_cfg) = updated_cfg {
            cfg = new_cfg;
            prev_gen = cur_gen;
            last_resolve_try = Instant::now();
            realm.clear();
            nonce.clear();
            relayed_addr = None;
            alloc_lifetime_secs = 240;
            last_alloc_try = Instant::now() - Duration::from_secs(30);
            last_refresh = Instant::now();
            refresh_pending_since = None;
            refresh_attempts = 0;
            last_perm_addr = None;
            pending_perm_tx = None;
            perm_confirmed_for = None;
            pending_chan_tx = None;
            channel_bound_for = None;
            last_ping_sent = Instant::now() - Duration::from_secs(10);
            pending_ping = None;
            missed_pings = 0;
            pending_alloc_tx = None;
            pending_refresh_tx = None;
            auth_fail_streak = 0;
            auth_backoff_until = None;

            if cfg.is_cf_turn_configured() {
                active_turn_server.clear();
                active_turn_user.clear();
                active_turn_pass.clear();
                cf_creds_fetched_at = None;
                last_cf_fetch_try = None;
                cf_refresh_needed = true;
                turn_sa = None;
                sock = None;
                if let Ok(mut g) = shared.lock() {
                    g.turn_ready = false;
                    g.turn_perm_confirmed = false;
                    g.turn_relay_addr = None;
                    g.turn_latency_ms = None;
                    g.turn_status = "Obtendo relay Cloudflare SP...".into();
                }
            } else {
                cf_refresh_needed = false;
                cf_creds_fetched_at = None;
                active_turn_server = cfg.turn_server.trim().to_string();
                active_turn_user = cfg.turn_username.trim().to_string();
                active_turn_pass = cfg.turn_credential.trim().to_string();
                turn_sa = if !active_turn_server.is_empty() {
                    resolve_turn(&active_turn_server)
                } else {
                    None
                };
                sock = bind_turn_transport(prefer_tcp, turn_sa);
                if cfg.is_turn_configured() && turn_sa.is_none() {
                    if let Ok(mut g) = shared.lock() {
                        g.turn_ready = false;
                        g.turn_perm_confirmed = false;
                        g.turn_relay_addr = None;
                        g.turn_latency_ms = None;
                        g.turn_status = "Host TURN inválido / DNS falhou".into();
                    }
                }
            }
        }

        if cfg.is_cf_turn_configured() {
            let creds_stale = cf_creds_fetched_at
                .map(|t| t.elapsed() >= Duration::from_secs(72_000))
                .unwrap_or(true);
            let throttle_ok = last_cf_fetch_try
                .map(|t| t.elapsed() >= Duration::from_secs(5))
                .unwrap_or(true);
            if (cf_refresh_needed || active_turn_user.is_empty() || creds_stale) && throttle_ok {
                last_cf_fetch_try = Some(Instant::now());
                match fetch_cloudflare_turn_credentials(&cfg.cf_turn_key_id, &cfg.cf_turn_api_token)
                {
                    Ok((srv, user, pass)) => {
                        active_turn_server = srv;
                        active_turn_user = user;
                        active_turn_pass = pass;
                        cf_creds_fetched_at = Some(Instant::now());
                        cf_refresh_needed = false;
                        turn_sa = resolve_turn(&active_turn_server);
                        sock = bind_turn_transport(prefer_tcp, turn_sa);
                        realm.clear();
                        nonce.clear();
                        relayed_addr = None;
                        perm_confirmed_for = None;
                        pending_perm_tx = None;
                        channel_bound_for = None;
                        pending_chan_tx = None;
                        pending_alloc_tx = None;
                        pending_refresh_tx = None;
                        missed_pings = 0;
                        pending_ping = None;
                        auth_fail_streak = 0;
                        auth_backoff_until = None;
                        last_alloc_try = Instant::now() - Duration::from_secs(10);
                    }
                    Err(err) => {
                        if active_turn_user.is_empty() {
                            if let Ok(mut g) = shared.lock() {
                                g.turn_ready = false;
                                g.turn_perm_confirmed = false;
                                g.turn_status = format!("Cloudflare TURN: {err}");
                            }
                        }
                    }
                }
            }
        }

        if cfg.is_turn_configured()
            && !active_turn_server.is_empty()
            && turn_sa.is_none()
            && last_resolve_try.elapsed() >= Duration::from_secs(5)
        {
            last_resolve_try = Instant::now();
            turn_sa = resolve_turn(&active_turn_server);
        }
        if turn_sa.is_some() && sock.is_none() {
            sock = bind_turn_transport(prefer_tcp, turn_sa);
        }

        // Auto-fallback from UDP to TURN-over-TCP (RFC 5766) if UDP 3478 is blocked by ISP/CGNAT
        if relayed_addr.is_none()
            && !prefer_tcp
            && udp_alloc_attempts >= 1
            && last_alloc_try.elapsed() >= Duration::from_millis(2200)
        {
            if let Some(sa) = turn_sa {
                if let Some(tcp_t) = TurnTransport::connect_tcp(sa) {
                    prefer_tcp = true;
                    sock = Some(tcp_t);
                    pending_alloc_tx = None;
                    realm.clear();
                    nonce.clear();
                    last_alloc_try = Instant::now() - Duration::from_secs(10);
                }
            }
        }

        let (Some(ref mut udp), Some(srv_sa)) = (&mut sock, turn_sa) else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };

        let mut did_io = false;
        let auth_throttled = auth_backoff_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);

        // 1. Allocate TURN relay if needed
        if relayed_addr.is_none() && !auth_throttled && last_alloc_try.elapsed() >= Duration::from_secs(3) {
            last_alloc_try = Instant::now();
            if !udp.is_tcp() {
                udp_alloc_attempts = udp_alloc_attempts.saturating_add(1);
            }
            let tx = next_tx_id(&mut tx_seq, b"TRNA");
            pending_alloc_tx = Some(tx);
            let creds = if !realm.is_empty() && !nonce.is_empty() {
                Some((
                    active_turn_user.as_str(),
                    active_turn_pass.as_str(),
                    realm.as_str(),
                    nonce.as_str(),
                ))
            } else {
                None
            };
            let req = build_turn_allocate_request(tx, creds);
            if udp.send_to(&req, srv_sa).is_ok() {
                did_io = true;
            }
        }

        // 2. Refresh TURN allocation proactively at half-lifetime (5..=110s) and recover dead allocations
        let refresh_interval = Duration::from_secs((alloc_lifetime_secs / 2).clamp(5, 110) as u64);
        if relayed_addr.is_some() && !realm.is_empty() && !nonce.is_empty() {
            if let Some(pending_at) = refresh_pending_since {
                if pending_at.elapsed() >= Duration::from_secs(4) {
                    if refresh_attempts < 3 {
                        refresh_attempts = refresh_attempts.saturating_add(1);
                        refresh_pending_since = Some(Instant::now());
                        let tx = next_tx_id(&mut tx_seq, b"TRNR");
                        pending_refresh_tx = Some(tx);
                        let req = build_turn_refresh_request(
                            tx,
                            &active_turn_user,
                            &active_turn_pass,
                            &realm,
                            &nonce,
                        );
                        if udp.send_to(&req, srv_sa).is_ok() {
                            did_io = true;
                        }
                    } else {
                        // Allocation timed out across 3 refresh attempts -> rebind socket & re-allocate
                        if let Some(new_sa) = resolve_turn(&active_turn_server) {
                            turn_sa = Some(new_sa);
                        }
                        sock = bind_turn_transport(prefer_tcp, turn_sa);
                        realm.clear();
                        nonce.clear();
                        relayed_addr = None;
                        perm_confirmed_for = None;
                        pending_perm_tx = None;
                        channel_bound_for = None;
                        pending_chan_tx = None;
                        pending_alloc_tx = None;
                        pending_refresh_tx = None;
                        missed_pings = 0;
                        pending_ping = None;
                        refresh_pending_since = None;
                        refresh_attempts = 0;
                        last_alloc_try = Instant::now() - Duration::from_secs(1);
                        if let Ok(mut g) = shared.lock() {
                            g.turn_ready = false;
                            g.turn_perm_confirmed = false;
                            g.turn_relay_addr = None;
                            g.presence_dirty = true;
                            g.turn_status = "Reconectando Relay TURN...".into();
                        }
                        continue;
                    }
                }
            } else if last_refresh.elapsed() >= refresh_interval {
                refresh_attempts = 1;
                refresh_pending_since = Some(Instant::now());
                let tx = next_tx_id(&mut tx_seq, b"TRNR");
                pending_refresh_tx = Some(tx);
                let req = build_turn_refresh_request(
                    tx,
                    &active_turn_user,
                    &active_turn_pass,
                    &realm,
                    &nonce,
                );
                if udp.send_to(&req, srv_sa).is_ok() {
                    did_io = true;
                }
            }
        }

        // 3. CreatePermission + ChannelBind whenever active call peer relay address changes
        if let Some(peer_sa) = perm_target {
            if relayed_addr.is_some() && !realm.is_empty() && !nonce.is_empty() {
                if perm_confirmed_for != Some(peer_sa) {
                    let need_send =
                        last_perm_addr != Some(peer_sa) || last_perm_sent.elapsed() >= Duration::from_millis(1500);
                    if need_send {
                        last_perm_addr = Some(peer_sa);
                        last_perm_sent = Instant::now();
                        let tx = next_tx_id(&mut tx_seq, b"TRNP");
                        pending_perm_tx = Some((tx, peer_sa));
                        let req = build_turn_create_permission(
                            tx,
                            peer_sa,
                            &active_turn_user,
                            &active_turn_pass,
                            &realm,
                            &nonce,
                        );
                        if udp.send_to(&req, srv_sa).is_ok() {
                            did_io = true;
                        }
                    }
                } else if last_perm_sent.elapsed() >= Duration::from_secs(60) {
                    last_perm_addr = Some(peer_sa);
                    last_perm_sent = Instant::now();
                    let tx = next_tx_id(&mut tx_seq, b"TRNP");
                    pending_perm_tx = Some((tx, peer_sa));
                    let req = build_turn_create_permission(
                        tx,
                        peer_sa,
                        &active_turn_user,
                        &active_turn_pass,
                        &realm,
                        &nonce,
                    );
                    if udp.send_to(&req, srv_sa).is_ok() {
                        did_io = true;
                    }
                }

                if perm_confirmed_for == Some(peer_sa) {
                    let need_chan = if channel_bound_for != Some(peer_sa) {
                        pending_chan_tx.map(|(_, s)| s != peer_sa).unwrap_or(true)
                            || last_chan_sent.elapsed() >= Duration::from_millis(1500)
                    } else {
                        last_chan_sent.elapsed() >= Duration::from_secs(240)
                    };
                    if need_chan {
                        last_chan_sent = Instant::now();
                        let tx = next_tx_id(&mut tx_seq, b"TRNC");
                        pending_chan_tx = Some((tx, peer_sa));
                        if let Some(req) = build_turn_channel_bind(
                            tx,
                            VOICE_CHANNEL_NUM,
                            peer_sa,
                            &active_turn_user,
                            &active_turn_pass,
                            &realm,
                            &nonce,
                        ) {
                            if udp.send_to(&req, srv_sa).is_ok() {
                                did_io = true;
                            }
                        }
                    }
                }
            }
        } else if last_perm_addr.is_some()
            || perm_confirmed_for.is_some()
            || pending_perm_tx.is_some()
            || channel_bound_for.is_some()
            || pending_chan_tx.is_some()
        {
            last_perm_addr = None;
            pending_perm_tx = None;
            perm_confirmed_for = None;
            pending_chan_tx = None;
            channel_bound_for = None;
            if let Ok(mut g) = shared.lock() {
                g.turn_perm_confirmed = false;
            }
        }

        // 3b. Measure real UDP voice RTT + detect dead UDP path
        let mut need_rebind = false;
        if relayed_addr.is_some() && last_ping_sent.elapsed() >= Duration::from_secs(5) {
            if pending_ping.is_some() {
                missed_pings = missed_pings.saturating_add(1);
            }
            if missed_pings >= 3 {
                need_rebind = true;
            } else {
                last_ping_sent = Instant::now();
                let tx = next_tx_id(&mut tx_seq, b"PING");
                let req = build_stun_binding_request(tx);
                if udp.send_to(&req, srv_sa).is_ok() {
                    pending_ping = Some((tx, Instant::now()));
                    did_io = true;
                }
            }
        }

        // 4. Drain outgoing ADPCM voice frames; prefer ChannelData (4B header) once ChannelBind confirms
        if !need_rebind {
            let pending_voice: Vec<Vec<u8>> = shared
                .lock()
                .ok()
                .map(|mut g| g.outgoing_voice_turn.drain(..).collect())
                .unwrap_or_default();
            if !pending_voice.is_empty() {
                if let (Some(_rel), Some(peer_sa)) = (relayed_addr, perm_target) {
                    if perm_confirmed_for.map(|p| p.ip()) == Some(peer_sa.ip()) {
                        let use_chan = channel_bound_for == Some(peer_sa);
                        let mut sent_ok = 0u64;
                        let mut requeue: Vec<Vec<u8>> = Vec::new();
                        let mut hit_wouldblock = false;
                        for voice_payload in pending_voice {
                            if hit_wouldblock {
                                requeue.push(voice_payload);
                                continue;
                            }
                            let pkt = if use_chan {
                                Some(build_turn_channel_data(VOICE_CHANNEL_NUM, &voice_payload))
                            } else {
                                let tx = next_tx_id(&mut tx_seq, b"TRNS");
                                build_turn_send_indication(tx, peer_sa, &voice_payload)
                            };
                            if let Some(ind) = pkt {
                                match udp.send_to(&ind, srv_sa) {
                                    Ok(_) => {
                                        did_io = true;
                                        sent_ok += 1;
                                    }
                                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                        hit_wouldblock = true;
                                        requeue.push(voice_payload);
                                    }
                                    Err(_) => {}
                                }
                            }
                        }
                        if sent_ok > 0 || !requeue.is_empty() {
                            if let Ok(mut g) = shared.lock() {
                                g.packets_sent = g.packets_sent.saturating_add(sent_ok);
                                for pkt in requeue.into_iter().rev() {
                                    if g.outgoing_voice_turn.len() < 48 {
                                        g.outgoing_voice_turn.push_front(pkt);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 5. Receive TURN responses, ChannelData & Data Indications (non-blocking burst up to 32 packets)
        if !need_rebind {
            for _ in 0..32 {
                let (n, src) = match udp.recv_from(&mut recv_buf, srv_sa) {
                    Ok(v) => v,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) if udp.is_tcp() => {
                        need_rebind = true;
                        break;
                    }
                    Err(_) => break,
                };
                if src != srv_sa {
                    continue;
                }
                did_io = true;
                if let Some(msg) = parse_turn_message(&recv_buf[..n]) {
                    match msg {
                        TurnMessage::AuthChallenge {
                            tx_id,
                            msg_type,
                            code,
                            realm: r,
                            nonce: nc,
                        } => {
                            let valid_tx = match msg_type {
                                TURN_ALLOCATE_ERR => pending_alloc_tx == Some(tx_id),
                                TURN_REFRESH_ERR => pending_refresh_tx == Some(tx_id),
                                TURN_CREATE_PERM_ERR => {
                                    pending_perm_tx.map(|(t, _)| t == tx_id).unwrap_or(false)
                                }
                                TURN_CHANNEL_BIND_ERR => {
                                    pending_chan_tx.map(|(t, _)| t == tx_id).unwrap_or(false)
                                }
                                _ => false,
                            };
                            if !valid_tx {
                                continue;
                            }
                            if !r.is_empty() {
                                realm = r;
                            }
                            nonce = nc;
                            if code == 401 {
                                auth_fail_streak = auth_fail_streak.saturating_add(1);
                                if auth_fail_streak >= 3 && cfg.is_cf_turn_configured() {
                                    cf_refresh_needed = true;
                                }
                                if auth_fail_streak >= 5 {
                                    auth_backoff_until = Some(Instant::now() + Duration::from_secs(10));
                                    if let Ok(mut g) = shared.lock() {
                                        g.turn_ready = false;
                                        g.turn_perm_confirmed = false;
                                        g.turn_status = "Credenciais TURN inválidas (401)".into();
                                    }
                                    continue;
                                }
                            } else {
                                auth_fail_streak = 0;
                            }
                            match msg_type {
                                TURN_ALLOCATE_ERR if relayed_addr.is_none() => {
                                    last_alloc_try = Instant::now();
                                    let tx = next_tx_id(&mut tx_seq, b"TRNA");
                                    pending_alloc_tx = Some(tx);
                                    let req = build_turn_allocate_request(
                                        tx,
                                        Some((&active_turn_user, &active_turn_pass, &realm, &nonce)),
                                    );
                                    let _ = udp.send_to(&req, srv_sa);
                                }
                                TURN_REFRESH_ERR if relayed_addr.is_some() => {
                                    last_refresh = Instant::now();
                                    refresh_attempts = 0;
                                    refresh_pending_since = Some(Instant::now());
                                    let tx_r = next_tx_id(&mut tx_seq, b"TRNR");
                                    pending_refresh_tx = Some(tx_r);
                                    let ref_req = build_turn_refresh_request(
                                        tx_r,
                                        &active_turn_user,
                                        &active_turn_pass,
                                        &realm,
                                        &nonce,
                                    );
                                    let _ = udp.send_to(&ref_req, srv_sa);
                                }
                                TURN_CREATE_PERM_ERR if relayed_addr.is_some() => {
                                    if let Some(peer_sa) = perm_target {
                                        last_perm_addr = Some(peer_sa);
                                        last_perm_sent = Instant::now();
                                        let tx_p = next_tx_id(&mut tx_seq, b"TRNP");
                                        pending_perm_tx = Some((tx_p, peer_sa));
                                        let perm_req = build_turn_create_permission(
                                            tx_p,
                                            peer_sa,
                                            &active_turn_user,
                                            &active_turn_pass,
                                            &realm,
                                            &nonce,
                                        );
                                        let _ = udp.send_to(&perm_req, srv_sa);
                                    }
                                }
                                TURN_CHANNEL_BIND_ERR if relayed_addr.is_some() => {
                                    if let Some(peer_sa) = perm_target {
                                        last_chan_sent = Instant::now();
                                        let tx_c = next_tx_id(&mut tx_seq, b"TRNC");
                                        pending_chan_tx = Some((tx_c, peer_sa));
                                        if let Some(chan_req) = build_turn_channel_bind(
                                            tx_c,
                                            VOICE_CHANNEL_NUM,
                                            peer_sa,
                                            &active_turn_user,
                                            &active_turn_pass,
                                            &realm,
                                            &nonce,
                                        ) {
                                            let _ = udp.send_to(&chan_req, srv_sa);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        TurnMessage::AllocateOk {
                            tx_id,
                            relayed_addr: rel,
                            lifetime_secs,
                        } => {
                            if pending_alloc_tx != Some(tx_id) {
                                continue;
                            }
                            pending_alloc_tx = None;
                            if lifetime_secs == 0 {
                                need_rebind = true;
                                break;
                            }
                            relayed_addr = Some(rel);
                            alloc_lifetime_secs = lifetime_secs;
                            perm_confirmed_for = None;
                            pending_perm_tx = None;
                            channel_bound_for = None;
                            pending_chan_tx = None;
                            last_refresh = Instant::now();
                            refresh_pending_since = None;
                            refresh_attempts = 0;
                            pending_refresh_tx = None;
                            auth_fail_streak = 0;
                            auth_backoff_until = None;
                            last_ping_sent = Instant::now() - Duration::from_secs(10);
                            missed_pings = 0;
                            let rel_str = rel.to_string();
                            if let Ok(mut g) = shared.lock() {
                                let changed = g.turn_relay_addr.as_deref() != Some(rel_str.as_str());
                                if changed {
                                    g.presence_dirty = true;
                                }
                                g.turn_ready = true;
                                g.turn_perm_confirmed = false;
                                g.turn_relay_addr = Some(rel_str.clone());
                                g.turn_status = if cfg.is_cf_turn_configured() {
                                    format!("Cloudflare SP Ativo ({rel})")
                                } else {
                                    format!("Relay TURN Ativo ({rel})")
                                };
                                if changed {
                                    let target_tag = match &g.call_state {
                                        CallState::Active { peer_tag, .. } => Some(peer_tag.clone()),
                                        CallState::OutgoingRing { friend_id, .. } => g
                                            .persist
                                            .friends
                                            .iter()
                                            .find(|f| &f.id == friend_id)
                                            .map(|f| f.tag.clone()),
                                        _ => None,
                                    };
                                    if let Some(to_tag) = target_tag {
                                        g.outgoing_cloud.push_back(OutgoingCloudAction::Signal {
                                            to_tag,
                                            kind: "CALL_RELAY".into(),
                                            relay_addr: rel_str,
                                            attempts: 0,
                                        });
                                    }
                                }
                            }
                        }
                        TurnMessage::CreatePermOk { tx_id } => {
                            let matched_sa = match pending_perm_tx {
                                Some((expected_tx, sa)) if expected_tx == tx_id => {
                                    pending_perm_tx = None;
                                    Some(sa)
                                }
                                Some(_) => None,
                                None => last_perm_addr,
                            };
                            if let Some(sa) = matched_sa {
                                perm_confirmed_for = Some(sa);
                                if let Ok(mut g) = shared.lock() {
                                    g.turn_perm_confirmed = true;
                                }
                            }
                        }
                        TurnMessage::ChannelBindOk { tx_id } => {
                            if let Some((expected_tx, sa)) = pending_chan_tx {
                                if expected_tx == tx_id {
                                    pending_chan_tx = None;
                                    channel_bound_for = Some(sa);
                                }
                            }
                        }
                        TurnMessage::RefreshOk { tx_id, lifetime_secs } => {
                            if pending_refresh_tx != Some(tx_id) {
                                continue;
                            }
                            pending_refresh_tx = None;
                            if lifetime_secs == 0 {
                                need_rebind = true;
                                break;
                            }
                            alloc_lifetime_secs = lifetime_secs;
                            last_refresh = Instant::now();
                            refresh_pending_since = None;
                            refresh_attempts = 0;
                            auth_fail_streak = 0;
                        }
                        TurnMessage::Error {
                            tx_id,
                            msg_type,
                            code,
                        } => {
                            let valid_tx = match msg_type {
                                TURN_ALLOCATE_ERR => {
                                    let m = pending_alloc_tx == Some(tx_id);
                                    if m {
                                        pending_alloc_tx = None;
                                    }
                                    m
                                }
                                TURN_REFRESH_ERR => {
                                    let m = pending_refresh_tx == Some(tx_id);
                                    if m {
                                        pending_refresh_tx = None;
                                    }
                                    m
                                }
                                TURN_CREATE_PERM_ERR => {
                                    pending_perm_tx.map(|(t, _)| t == tx_id).unwrap_or(false)
                                }
                                TURN_CHANNEL_BIND_ERR => {
                                    pending_chan_tx.map(|(t, _)| t == tx_id).unwrap_or(false)
                                }
                                _ => false,
                            };
                            if !valid_tx {
                                continue;
                            }
                            if msg_type == TURN_CREATE_PERM_ERR && code == 403 {
                                if let Ok(mut g) = shared.lock() {
                                    g.turn_perm_confirmed = false;
                                    g.turn_status = "TURN rejeitou IP do peer (403)".into();
                                }
                            } else if msg_type == TURN_CHANNEL_BIND_ERR && code == 403 {
                                pending_chan_tx = None;
                                channel_bound_for = None;
                            } else if matches!(code, 437 | 401 | 438 | 441 | 486 | 508) {
                                if code == 401 && cfg.is_cf_turn_configured() {
                                    cf_refresh_needed = true;
                                }
                                need_rebind = true;
                                break;
                            } else if msg_type == TURN_ALLOCATE_ERR {
                                auth_backoff_until = Some(Instant::now() + Duration::from_secs(5));
                                if let Ok(mut g) = shared.lock() {
                                    g.turn_ready = false;
                                    g.turn_perm_confirmed = false;
                                    g.turn_status = format!("Erro TURN ({code})");
                                }
                            }
                        }
                        TurnMessage::BindingOk { tx_id, mapped_addr: _ } => {
                            if let Some((expected_tx, sent_at)) = pending_ping {
                                if expected_tx == tx_id {
                                    let rtt = sent_at.elapsed().as_millis().clamp(1, 9999) as u32;
                                    pending_ping = None;
                                    missed_pings = 0;
                                    if let Ok(mut g) = shared.lock() {
                                        g.turn_latency_ms = Some(rtt);
                                    }
                                }
                            }
                        }
                        TurnMessage::DataIndication { peer_addr, data } => {
                            let peer_matches = perm_target
                                .map(|t| t.ip() == peer_addr.ip())
                                .unwrap_or(false);
                            if peer_matches {
                                missed_pings = 0;
                                enqueue_decoded_remote_frame(&shared, &data);
                            }
                        }
                        TurnMessage::ChannelData { channel_num, data } => {
                            if channel_num == VOICE_CHANNEL_NUM && channel_bound_for.is_some() {
                                missed_pings = 0;
                                enqueue_decoded_remote_frame(&shared, &data);
                            }
                        }
                        TurnMessage::Other => {}
                    }
                }
            }
        }
        if need_rebind {
            if !active_turn_server.is_empty() {
                if let Some(new_sa) = resolve_turn(&active_turn_server) {
                    turn_sa = Some(new_sa);
                }
            }
            sock = bind_turn_transport(prefer_tcp, turn_sa);
            realm.clear();
            nonce.clear();
            relayed_addr = None;
            perm_confirmed_for = None;
            pending_perm_tx = None;
            channel_bound_for = None;
            pending_chan_tx = None;
            pending_alloc_tx = None;
            pending_refresh_tx = None;
            missed_pings = 0;
            pending_ping = None;
            refresh_pending_since = None;
            refresh_attempts = 0;
            last_alloc_try = Instant::now() - Duration::from_secs(1);
            if let Ok(mut g) = shared.lock() {
                g.turn_ready = false;
                g.turn_perm_confirmed = false;
                g.turn_relay_addr = None;
                g.presence_dirty = true;
                g.turn_status = "Reconectando Relay TURN...".into();
            }
            continue;
        }
        if !did_io {
            std::thread::sleep(Duration::from_millis(if in_call { 2 } else { 8 }));
        }
    }
}

// ============================================================================
// Native Win32 Audio Capture & Playback Loops (winmm.dll CALLBACK_EVENT)
// ============================================================================

#[cfg(windows)]
fn run_capture_loop(shared: Arc<Mutex<SpeakeShared>>, stop_flag: Arc<AtomicBool>) {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    let Some(m) = win_audio::api() else {
        return;
    };
    win_audio::elevate_audio_thread_priority();
    let mut dsp = VoiceDspProcessor::new();

    struct OpenCapture {
        m: &'static win_audio::WinmmApi,
        hwi: *mut c_void,
        ev: *mut c_void,
        dev_id: Option<u32>,
        requested_sr: u32,
        sample_rate: u32,
        next_idx: usize,
        last_data_at: Instant,
        headers: Vec<Box<WaveHdr>>,
        buffers: Vec<Vec<i16>>,
    }

    impl Drop for OpenCapture {
        fn drop(&mut self) {
            if !self.hwi.is_null() {
                unsafe {
                    let _ = (self.m.wave_in_reset)(self.hwi);
                    for hdr in &mut self.headers {
                        let fl = std::ptr::read_volatile(std::ptr::addr_of!(hdr.dw_flags));
                        if (fl & win_audio::WHDR_PREPARED) != 0 {
                            let _ = (self.m.wave_in_unprepare)(
                                self.hwi,
                                hdr.as_mut(),
                                std::mem::size_of::<WaveHdr>() as u32,
                            );
                        }
                    }
                    let _ = (self.m.wave_in_close)(self.hwi);
                }
                self.hwi = std::ptr::null_mut();
            }
            if !self.ev.is_null() {
                unsafe {
                    let _ = CloseHandle(self.ev);
                }
                self.ev = std::ptr::null_mut();
            }
        }
    }

    let mut open_cap: Option<OpenCapture> = None;
    let mut _timer_guard: Option<win_audio::HighResTimerGuard> = None;
    let mut prev_silent_frame: Option<Vec<i16>> = None;
    let mut prev_sent_adpcm: Option<Vec<u8>> = None;
    let mut was_tx_call = false;

    while !stop_flag.load(Ordering::Relaxed) {
        let (need_capture, cfg, is_active_call, mic_test, remote_rms) =
            if let Ok(g) = shared.lock() {
                let active = matches!(g.call_state, CallState::Active { .. });
                let need = active || g.mic_test_active || g.meter_active;
                let fresh_remote_rms = if active
                    && g.remote_last_audio
                        .map(|t| t.elapsed() <= Duration::from_millis(200))
                        .unwrap_or(false)
                {
                    g.remote_rms
                } else {
                    0.0
                };
                (
                    need,
                    g.persist.voice_cfg.clone(),
                    active,
                    g.mic_test_active,
                    fresh_remote_rms,
                )
            } else {
                (false, VoiceConfig::default(), false, false, 0.0)
            };

        if is_active_call || mic_test {
            if _timer_guard.is_none() {
                _timer_guard = win_audio::acquire_high_res_timer();
            }
        } else {
            _timer_guard = None;
        }

        if !need_capture {
            drop(open_cap.take());
            dsp.reset();
            prev_silent_frame = None;
            prev_sent_adpcm = None;
            was_tx_call = false;
            if let Ok(mut g) = shared.lock() {
                g.local_mic_db = -60.0;
                g.local_speaking = false;
                g.gate_open = false;
            }
            std::thread::sleep(Duration::from_millis(60));
            continue;
        }

        let desired_sr = cfg.quality.sample_rate();
        let desired_dev = cfg.input_device_id;

        if let Some(ref cap) = open_cap {
            if cap.dev_id != desired_dev || cap.requested_sr != desired_sr {
                drop(open_cap.take());
                dsp.reset();
                prev_silent_frame = None;
                prev_sent_adpcm = None;
                was_tx_call = false;
            }
        }

        if open_cap.is_none() {
            unsafe {
                let ev = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
                if ev.is_null() {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                let mut sr_candidates = vec![desired_sr];
                for fallback in [48_000u32, 16_000u32] {
                    if !sr_candidates.contains(&fallback) {
                        sr_candidates.push(fallback);
                    }
                }
                let mut hwi: *mut c_void = std::ptr::null_mut();
                let mut actual_sr = desired_sr;
                let mut dev_candidates = vec![desired_dev.unwrap_or(win_audio::WAVE_MAPPER)];
                if desired_dev.is_some() {
                    dev_candidates.push(win_audio::WAVE_MAPPER);
                }
                'open_loop: for dev_arg in dev_candidates {
                    for &sr_try in &sr_candidates {
                        let wfx = win_audio::pcm_format(sr_try);
                        let mut h_try: *mut c_void = std::ptr::null_mut();
                        let rc = (m.wave_in_open)(
                            &mut h_try,
                            dev_arg,
                            &wfx,
                            ev as usize,
                            0,
                            win_audio::CALLBACK_EVENT,
                        );
                        if rc == 0 && !h_try.is_null() {
                            hwi = h_try;
                            actual_sr = sr_try;
                            break 'open_loop;
                        }
                    }
                }
                if hwi.is_null() {
                    let _ = CloseHandle(ev);
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }

                let frame_samples = (actual_sr / 50) as usize;
                let mut buffers = Vec::with_capacity(10);
                let mut headers = Vec::with_capacity(10);
                let mut setup_err = false;
                for _ in 0..10 {
                    let mut buf = vec![0i16; frame_samples];
                    let mut hdr = Box::new(WaveHdr {
                        lp_data: buf.as_mut_ptr() as *mut u8,
                        dw_buffer_length: (frame_samples * 2) as u32,
                        dw_bytes_recorded: 0,
                        dw_user: 0,
                        dw_flags: 0,
                        dw_loops: 0,
                        lp_next: std::ptr::null_mut(),
                        reserved: 0,
                    });
                    if (m.wave_in_prepare)(
                        hwi,
                        hdr.as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    ) != 0
                        || (m.wave_in_add)(
                            hwi,
                            hdr.as_mut(),
                            std::mem::size_of::<WaveHdr>() as u32,
                        ) != 0
                    {
                        setup_err = true;
                        buffers.push(buf);
                        headers.push(hdr);
                        break;
                    }
                    buffers.push(buf);
                    headers.push(hdr);
                }
                let candidate = OpenCapture {
                    m,
                    hwi,
                    ev,
                    dev_id: desired_dev,
                    requested_sr: desired_sr,
                    sample_rate: actual_sr,
                    next_idx: 0,
                    last_data_at: Instant::now(),
                    headers,
                    buffers,
                };
                if setup_err || (m.wave_in_start)(candidate.hwi) != 0 {
                    drop(candidate);
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }
                open_cap = Some(candidate);
            }
        }

        let mut reset_cap = false;
        if let Some(ref mut cap) = open_cap {
            unsafe {
                WaitForSingleObject(cap.ev, 25);
                let ptt_down = cfg.input_mode == VoiceInputMode::PushToTalk
                    && win_audio::is_ptt_key_down(cfg.ptt_key);

                let num_bufs = cap.headers.len();
                for _ in 0..num_bufs {
                    std::sync::atomic::fence(Ordering::Acquire);
                    let idx = cap.next_idx;
                    let flags = std::ptr::read_volatile(std::ptr::addr_of!(cap.headers[idx].dw_flags));
                    if (flags & win_audio::WHDR_DONE) == 0 {
                        break;
                    }
                    cap.next_idx = (idx + 1) % num_bufs;
                    cap.last_data_at = Instant::now();

                    let rec_bytes =
                        std::ptr::read_volatile(std::ptr::addr_of!(cap.headers[idx].dw_bytes_recorded));
                    let rec_samples = ((rec_bytes as usize) / 2).min(cap.buffers[idx].len());
                    let frame_opt = if rec_samples > 0 {
                        Some(cap.buffers[idx][..rec_samples].to_vec())
                    } else {
                        None
                    };

                    // Re-submit capture buffer to WinMM immediately before DSP/ADPCM/mutex work
                    cap.headers[idx].dw_bytes_recorded = 0;
                    cap.headers[idx].dw_flags = win_audio::WHDR_PREPARED;
                    let readd_rc = (m.wave_in_add)(
                        cap.hwi,
                        cap.headers[idx].as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    );

                    if let Some(mut frame) = frame_opt {
                        let raw_for_preroll = if !was_tx_call {
                            Some(frame.clone())
                        } else {
                            None
                        };
                        let stats = dsp.process_frame(
                            &mut frame,
                            &cfg,
                            remote_rms,
                            ptt_down,
                            cap.sample_rate,
                        );
                        let mut preroll_adpcm: Option<(usize, Vec<u8>)> = None;
                        let outgoing_payload = if is_active_call && stats.transmitting {
                            if !was_tx_call {
                                prev_sent_adpcm = None;
                                if let Some(mut pre) = prev_silent_frame.take() {
                                    if pre.len() == rec_samples && !pre.is_empty() {
                                        let in_gain = (cfg.input_gain_pct / 100.0).clamp(0.0, 2.5);
                                        let fade_len =
                                            ((cap.sample_rate / 250) as usize).max(1).min(pre.len());
                                        for (i, s) in pre.iter_mut().enumerate() {
                                            let env = if i < fade_len {
                                                (i + 1) as f32 / fade_len as f32
                                            } else {
                                                1.0
                                            };
                                            *s = ((*s as f32) * in_gain * env)
                                                .round()
                                                .clamp(-32768.0, 32767.0)
                                                as i16;
                                        }
                                        preroll_adpcm =
                                            Some((pre.len(), encode_adpcm(&pre)));
                                    }
                                }
                            }
                            was_tx_call = true;
                            Some(encode_adpcm(&frame))
                        } else {
                            if !stats.transmitting {
                                if let Some(raw) = raw_for_preroll {
                                    prev_silent_frame = Some(raw);
                                }
                            } else {
                                prev_silent_frame = None;
                            }
                            prev_sent_adpcm = None;
                            was_tx_call = false;
                            None
                        };

                        let mut queued_packets: Vec<Vec<u8>> = Vec::new();
                        if is_active_call {
                            if let Some((pre_cnt, pre_adpcm)) = preroll_adpcm {
                                let pkt_adpcm = (pre_cnt, pre_adpcm);
                                queued_packets.push(encode_voice_payload_fec(
                                    0,
                                    (cap.sample_rate / 1000) as u8,
                                    pkt_adpcm.0 as u16,
                                    &pkt_adpcm.1,
                                    None,
                                ));
                                prev_sent_adpcm = Some(pkt_adpcm.1);
                            }
                            if let Some(adpcm) = outgoing_payload {
                                let payload = encode_voice_payload_fec(
                                    0,
                                    (cap.sample_rate / 1000) as u8,
                                    rec_samples as u16,
                                    &adpcm,
                                    prev_sent_adpcm.as_deref(),
                                );
                                queued_packets.push(payload);
                                prev_sent_adpcm = Some(adpcm);
                            }
                        }

                        if let Ok(mut g) = shared.lock() {
                            g.local_mic_db = stats.level_db;
                            g.noise_floor_db = stats.noise_floor_db;
                            g.gate_open = stats.gate_open;
                            g.local_speaking = stats.transmitting;

                            let now_active = matches!(g.call_state, CallState::Active { .. });
                            if g.mic_test_active
                                && !now_active
                                && mic_test
                                && g.playback_queue.len() < 16
                            {
                                g.playback_queue.push_back(PlaybackFrame {
                                    sample_rate: cap.sample_rate,
                                    samples: frame,
                                    seq: None,
                                    kind: PlaybackKind::MicTest,
                                });
                            }

                            if now_active {
                                for mut payload in queued_packets {
                                    if g.outgoing_voice_turn.len() < 48 {
                                        let seq = g.voice_seq;
                                        g.voice_seq = g.voice_seq.wrapping_add(1);
                                        if payload.len() >= 8 {
                                            payload[4..8].copy_from_slice(&seq.to_le_bytes());
                                        }
                                        g.outgoing_voice_turn.push_back(payload);
                                    }
                                }
                            }
                        }
                    }

                    if readd_rc != 0 {
                        reset_cap = true;
                        break;
                    }
                }
                if cap.last_data_at.elapsed() > Duration::from_millis(1500) {
                    reset_cap = true;
                }
            }
        }
        if reset_cap {
            drop(open_cap.take());
            dsp.reset();
            prev_silent_frame = None;
            prev_sent_adpcm = None;
            was_tx_call = false;
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    drop(open_cap.take());
}

#[cfg(windows)]
fn run_playback_loop(shared: Arc<Mutex<SpeakeShared>>, stop_flag: Arc<AtomicBool>) {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    let Some(m) = win_audio::api() else {
        return;
    };
    win_audio::elevate_audio_thread_priority();

    struct OpenPlayback {
        m: &'static win_audio::WinmmApi,
        hwo: *mut c_void,
        ev: *mut c_void,
        dev_id: Option<u32>,
        sample_rate: u32,
        last_slot_ok: Instant,
        headers: Vec<Box<WaveHdr>>,
        buffers: Vec<Vec<i16>>,
    }

    impl OpenPlayback {
        fn inflight_count(&self) -> usize {
            std::sync::atomic::fence(Ordering::Acquire);
            self.headers
                .iter()
                .filter(|hdr| {
                    let fl = unsafe { std::ptr::read_volatile(std::ptr::addr_of!(hdr.dw_flags)) };
                    (fl & win_audio::WHDR_PREPARED) != 0 && (fl & win_audio::WHDR_DONE) == 0
                })
                .count()
        }

        fn has_inflight(&self) -> bool {
            self.inflight_count() > 0
        }
    }

    impl Drop for OpenPlayback {
        fn drop(&mut self) {
            if !self.hwo.is_null() {
                unsafe {
                    let _ = (self.m.wave_out_reset)(self.hwo);
                    for hdr in &mut self.headers {
                        let fl = std::ptr::read_volatile(std::ptr::addr_of!(hdr.dw_flags));
                        if (fl & win_audio::WHDR_PREPARED) != 0 {
                            let _ = (self.m.wave_out_unprepare)(
                                self.hwo,
                                hdr.as_mut(),
                                std::mem::size_of::<WaveHdr>() as u32,
                            );
                        }
                    }
                    let _ = (self.m.wave_out_close)(self.hwo);
                }
                self.hwo = std::ptr::null_mut();
            }
            if !self.ev.is_null() {
                unsafe {
                    let _ = CloseHandle(self.ev);
                }
                self.ev = std::ptr::null_mut();
            }
        }
    }

    let mut open_out: Option<OpenPlayback> = None;
    let mut jitter_primed = false;
    let mut first_queued_at: Option<Instant> = None;
    let mut drain_started_at: Option<Instant> = None;
    let mut last_frame_at = Instant::now() - Duration::from_secs(1);
    let mut last_remote_samples: Vec<i16> = Vec::new();
    let mut last_remote_sr: u32 = 24_000;
    let mut plc_consecutive: u8 = 0;

    while !stop_flag.load(Ordering::Relaxed) {
        let (cfg, friend_vol, queue_len, active_call, mic_test, active_or_test, turn_rtt) =
            if let Ok(g) = shared.lock() {
                let friend_vol = match &g.call_state {
                    CallState::Active { friend_id, .. } => g
                        .persist
                        .friends
                        .iter()
                        .find(|f| &f.id == friend_id)
                        .map(|f| f.volume_pct / 100.0)
                        .unwrap_or(1.0),
                    _ => 1.0,
                };
                let is_call = matches!(g.call_state, CallState::Active { .. });
                let active = is_call || g.mic_test_active;
                (
                    g.persist.voice_cfg.clone(),
                    friend_vol,
                    g.playback_queue.len(),
                    is_call,
                    g.mic_test_active,
                    active || !g.playback_queue.is_empty(),
                    g.turn_latency_ms,
                )
            } else {
                (VoiceConfig::default(), 1.0, 0, false, false, false, None)
            };

        if !active_or_test {
            let keep_for_inflight = open_out.as_ref().map(|o| o.has_inflight()).unwrap_or(false);
            if keep_for_inflight
                && drain_started_at
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    < Duration::from_millis(600)
            {
                if let Some(ref out) = open_out {
                    unsafe { WaitForSingleObject(out.ev, 25) };
                }
                continue;
            }
            drain_started_at = None;
            drop(open_out.take());
            jitter_primed = false;
            first_queued_at = None;
            last_remote_samples.clear();
            plc_consecutive = 0;
            if let Ok(mut g) = shared.lock() {
                g.remote_rms = 0.0;
                g.remote_speaking = false;
                g.remote_level_db = -60.0;
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        drain_started_at = None;

        if queue_len == 0 && last_frame_at.elapsed() > Duration::from_millis(180) {
            if let Ok(mut g) = shared.lock() {
                if g.remote_rms != 0.0 {
                    g.remote_rms = 0.0;
                    g.remote_speaking = false;
                    g.remote_level_db = -60.0;
                }
            }
        }

        let inflight_now = open_out.as_ref().map(|o| o.inflight_count()).unwrap_or(0);
        let target_jitter_frames = if mic_test {
            1
        } else {
            match turn_rtt {
                Some(rtt) if rtt <= 60 => (cfg.jitter_buffer_ms.min(40) / 20).clamp(2, 6) as usize,
                Some(rtt) if rtt <= 120 => (cfg.jitter_buffer_ms.max(60) / 20).clamp(3, 6) as usize,
                Some(_) => (cfg.jitter_buffer_ms.max(100) / 20).clamp(5, 6) as usize,
                None => (cfg.jitter_buffer_ms / 20).clamp(2, 6) as usize,
            }
        };

        let mut plc_frame: Option<PlaybackFrame> = None;
        if active_call
            && jitter_primed
            && queue_len == 0
            && inflight_now <= 1
            && last_frame_at.elapsed() >= Duration::from_millis(22)
            && last_frame_at.elapsed() < Duration::from_millis(80)
            && plc_consecutive < 2
            && !last_remote_samples.is_empty()
        {
            plc_consecutive = plc_consecutive.saturating_add(1);
            let n = last_remote_samples.len();
            let mut synth = Vec::with_capacity(n);
            if plc_consecutive == 1 {
                for &s in &last_remote_samples {
                    synth.push(((s as f32) * 0.55).round() as i16);
                }
            } else {
                let nf = n.max(1) as f32;
                for (i, &s) in last_remote_samples.iter().enumerate() {
                    let env = 0.25 * (1.0 - (i as f32 / nf));
                    synth.push(((s as f32) * env).round() as i16);
                }
            }
            plc_frame = Some(PlaybackFrame {
                sample_rate: last_remote_sr,
                samples: synth,
                seq: None,
                kind: PlaybackKind::Remote,
            });
        }

        let underrun = queue_len == 0 && inflight_now == 0 && plc_frame.is_none();
        if last_frame_at.elapsed() > Duration::from_millis(160) || underrun {
            jitter_primed = false;
        }
        if plc_frame.is_none() && !jitter_primed && queue_len > 0 && queue_len < target_jitter_frames {
            let has_chime = shared
                .lock()
                .ok()
                .and_then(|g| g.playback_queue.front().map(|f| f.kind == PlaybackKind::Chime))
                .unwrap_or(false);
            let queued_since = *first_queued_at.get_or_insert_with(Instant::now);
            let max_wait_ms = (target_jitter_frames as u64 * 20).max(20);
            if !has_chime && queued_since.elapsed() < Duration::from_millis(max_wait_ms) {
                std::thread::sleep(Duration::from_millis(6));
                continue;
            }
        }
        if queue_len > 0 {
            jitter_primed = true;
            first_queued_at = None;
        } else {
            first_queued_at = None;
        }

        if plc_frame.is_none() && !mic_test {
            if inflight_now >= target_jitter_frames.max(2) && queue_len < target_jitter_frames * 2 {
                if let Some(ref out) = open_out {
                    unsafe { WaitForSingleObject(out.ev, 4) };
                    continue;
                }
            }
        }

        let pop_frame = plc_frame.or_else(|| {
            shared.lock().ok().and_then(|mut g| {
                let f = g.playback_queue.pop_front()?;
                if f.kind == PlaybackKind::Remote {
                    if let Some(s) = f.seq {
                        g.last_played_seq = Some(s);
                    }
                }
                Some(f)
            })
        });
        let Some(frame) = pop_frame else {
            if let Some(ref out) = open_out {
                unsafe { WaitForSingleObject(out.ev, 4) };
            } else {
                std::thread::sleep(Duration::from_millis(4));
            }
            continue;
        };

        if frame.samples.is_empty() {
            continue;
        }

        let desired_sr = frame.sample_rate.clamp(8_000, 48_000);
        let desired_dev = cfg.output_device_id;
        if let Some(ref out) = open_out {
            if out.dev_id != desired_dev || out.sample_rate != desired_sr {
                if out.dev_id == desired_dev && out.has_inflight() {
                    let sr_drain = Instant::now();
                    while out.has_inflight() && sr_drain.elapsed() < Duration::from_millis(180) {
                        unsafe { WaitForSingleObject(out.ev, 15) };
                    }
                }
                drop(open_out.take());
            }
        }

        if open_out.is_none() {
            unsafe {
                let ev = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
                if ev.is_null() {
                    continue;
                }
                let wfx = win_audio::pcm_format(desired_sr);
                let mut hwo: *mut c_void = std::ptr::null_mut();
                let dev_arg = desired_dev.unwrap_or(win_audio::WAVE_MAPPER);
                let mut rc = (m.wave_out_open)(
                    &mut hwo,
                    dev_arg,
                    &wfx,
                    ev as usize,
                    0,
                    win_audio::CALLBACK_EVENT,
                );
                if (rc != 0 || hwo.is_null()) && desired_dev.is_some() {
                    hwo = std::ptr::null_mut();
                    rc = (m.wave_out_open)(
                        &mut hwo,
                        win_audio::WAVE_MAPPER,
                        &wfx,
                        ev as usize,
                        0,
                        win_audio::CALLBACK_EVENT,
                    );
                }
                if rc != 0 || hwo.is_null() {
                    let _ = CloseHandle(ev);
                    std::thread::sleep(Duration::from_millis(150));
                    continue;
                }
                let max_samples = 4096usize;
                let mut buffers = Vec::with_capacity(8);
                let mut headers = Vec::with_capacity(8);
                for _ in 0..8 {
                    let mut buf = vec![0i16; max_samples];
                    let hdr = Box::new(WaveHdr {
                        lp_data: buf.as_mut_ptr() as *mut u8,
                        dw_buffer_length: 0,
                        dw_bytes_recorded: 0,
                        dw_user: 0,
                        dw_flags: win_audio::WHDR_DONE,
                        dw_loops: 0,
                        lp_next: std::ptr::null_mut(),
                        reserved: 0,
                    });
                    buffers.push(buf);
                    headers.push(hdr);
                }
                open_out = Some(OpenPlayback {
                    m,
                    hwo,
                    ev,
                    dev_id: desired_dev,
                    sample_rate: desired_sr,
                    last_slot_ok: Instant::now(),
                    headers,
                    buffers,
                });
            }
        }

        let mut reset_out = false;
        if let Some(ref mut out) = open_out {
            unsafe {
                let mut slot = None;
                let wait_deadline = Instant::now() + Duration::from_millis(100);
                loop {
                    std::sync::atomic::fence(Ordering::Acquire);
                    for idx in 0..out.headers.len() {
                        let fl = std::ptr::read_volatile(std::ptr::addr_of!(out.headers[idx].dw_flags));
                        if (fl & win_audio::WHDR_PREPARED) == 0 || (fl & win_audio::WHDR_DONE) != 0
                        {
                            slot = Some(idx);
                            break;
                        }
                    }
                    if slot.is_some() || Instant::now() >= wait_deadline {
                        break;
                    }
                    WaitForSingleObject(out.ev, 15);
                }
                if slot.is_some() {
                    out.last_slot_ok = Instant::now();
                }
                let Some(idx) = slot else {
                    if out.last_slot_ok.elapsed() > Duration::from_millis(1500) {
                        drop(open_out.take());
                        std::thread::sleep(Duration::from_millis(80));
                    }
                    continue;
                };

                let fl = std::ptr::read_volatile(std::ptr::addr_of!(out.headers[idx].dw_flags));
                if (fl & win_audio::WHDR_PREPARED) != 0
                    && (m.wave_out_unprepare)(
                        out.hwo,
                        out.headers[idx].as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    ) != 0
                {
                    reset_out = true;
                }

                if !reset_out {
                    let gain = match frame.kind {
                        PlaybackKind::Chime => 1.0,
                        PlaybackKind::MicTest => (cfg.output_volume_pct / 100.0).clamp(0.0, 2.5),
                        PlaybackKind::Remote => {
                            if cfg.deafened {
                                0.0
                            } else {
                                ((cfg.output_volume_pct / 100.0) * friend_vol).clamp(0.0, 2.5)
                            }
                        }
                    };

                    let n = frame.samples.len().min(out.buffers[idx].len());
                    let mut sum_sq = 0.0_f64;
                    for i in 0..n {
                        let scaled = (frame.samples[i] as f32 * gain).round().clamp(-32768.0, 32767.0);
                        let norm = scaled as f64 / 32768.0;
                        sum_sq += norm * norm;
                        out.buffers[idx][i] = scaled as i16;
                    }
                    let rms = if n > 0 {
                        (sum_sq / n as f64).sqrt() as f32
                    } else {
                        0.0
                    };
                    let level_db = rms_to_db(rms);
                    last_frame_at = Instant::now();

                    if frame.kind == PlaybackKind::Remote && active_call && frame.seq.is_some() {
                        last_remote_samples.clear();
                        last_remote_samples.extend_from_slice(&frame.samples[..n]);
                        last_remote_sr = desired_sr;
                        plc_consecutive = 0;
                        if let Ok(mut g) = shared.lock() {
                            g.remote_rms = rms;
                            g.remote_level_db = level_db;
                            g.remote_speaking = level_db > -45.0;
                            g.remote_last_audio = Some(last_frame_at);
                        }
                    }

                    out.headers[idx].lp_data = out.buffers[idx].as_mut_ptr() as *mut u8;
                    out.headers[idx].dw_buffer_length = (n * 2) as u32;
                    out.headers[idx].dw_flags = 0;

                    if (m.wave_out_prepare)(
                        out.hwo,
                        out.headers[idx].as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    ) != 0
                        || (m.wave_out_write)(
                            out.hwo,
                            out.headers[idx].as_mut(),
                            std::mem::size_of::<WaveHdr>() as u32,
                        ) != 0
                    {
                        reset_out = true;
                    }
                }
            }
        }
        if reset_out {
            drop(open_out.take());
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    drop(open_out.take());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn turn_tcp_framing_handles_stun_and_padded_channel_data() {
        let tx = [9u8; 12];
        let stun = build_stun_binding_request(tx);
        assert_eq!(extract_turn_tcp_frame_len(&stun), Some((20, 20)));

        // ChannelData with 5-byte payload -> logical 9 bytes, padded to 12 bytes on TCP
        let mut cd = build_turn_channel_data(0x4000, &[1, 2, 3, 4, 5]);
        assert_eq!(extract_turn_tcp_frame_len(&cd), None); // missing 3 padding bytes
        cd.extend_from_slice(&[0, 0, 0]);
        assert_eq!(extract_turn_tcp_frame_len(&cd), Some((9, 12)));
    }

    #[test]
    fn adpcm_round_trip_preserves_sine_wave() {
        let mut src = Vec::with_capacity(480);
        for i in 0..480 {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * (i as f32 / 24_000.0);
            src.push((phase.sin() * 14_000.0) as i16);
        }
        let enc = encode_adpcm(&src);
        assert!(enc.len() < src.len());
        let dec = decode_adpcm(&enc, src.len());
        assert_eq!(dec.len(), src.len());
        let avg_err: f64 = src
            .iter()
            .zip(dec.iter())
            .map(|(a, b)| (*a as i32 - *b as i32).abs() as f64)
            .sum::<f64>()
            / src.len() as f64;
        assert!(avg_err < 900.0, "ADPCM error too high: {avg_err}");
    }

    #[test]
    fn voice_dsp_noise_suppressor_attenuates_steady_hum() {
        let mut dsp = VoiceDspProcessor::new();
        let cfg = VoiceConfig {
            noise_suppression: NoiseSuppressionLevel::High,
            high_pass_filter: false,
            echo_cancellation: false,
            auto_gain_control: false,
            vad_threshold_db: -60.0,
            ..Default::default()
        };

        let mut last_stats = None;
        let mut last_rms = 0.0_f32;
        for _ in 0..35 {
            let mut buf: Vec<i16> = (0..480)
                .map(|i| ((i as f32 * 0.17).sin() * 420.0) as i16)
                .collect();
            last_stats = Some(dsp.process_frame(&mut buf, &cfg, 0.0, false, 24_000));
            let s2: f64 = buf.iter().map(|&x| (x as f64) * (x as f64)).sum();
            last_rms = (s2 / buf.len() as f64).sqrt() as f32;
        }
        let stats = last_stats.unwrap();
        assert!(stats.transmitting);
        assert!(last_rms < 120.0, "Expected suppressed hum RMS < 120, got {last_rms}");
    }

    #[test]
    fn voice_dsp_high_pass_removes_dc_offset() {
        let mut dsp = VoiceDspProcessor::new();
        let cfg = VoiceConfig {
            high_pass_filter: true,
            noise_suppression: NoiseSuppressionLevel::Off,
            echo_cancellation: false,
            auto_gain_control: false,
            compressor_limiter: false,
            vad_threshold_db: -60.0,
            ..Default::default()
        };

        let mut frame = vec![0i16; 480];
        for _ in 0..20 {
            frame.fill(8000);
            dsp.process_frame(&mut frame, &cfg, 0.0, false, 24_000);
        }
        let max_residual = frame.iter().map(|x| x.abs()).max().unwrap_or(0);
        assert!(max_residual < 400, "Expected HPF to settle DC offset near 0, got {max_residual}");
    }

    #[test]
    fn winmm_struct_sizes_match_win32() {
        assert_eq!(std::mem::size_of::<WaveFormatEx>(), 18);
        assert_eq!(std::mem::size_of::<WaveInCapsW>(), 80);
        assert_eq!(std::mem::size_of::<WaveOutCapsW>(), 84);
        assert_eq!(std::mem::size_of::<WaveHdr>(), 48);
    }

    #[test]
    fn md5_and_hmac_sha1_match_rfc_vectors() {
        // RFC 1321 MD5("abc")
        assert_eq!(to_hex(&md5_digest(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        // FIPS 180-1 SHA-1("abc")
        assert_eq!(
            to_hex(&sha1_digest(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        // RFC 2202 HMAC-SHA1("Jefe", "what do ya want for nothing?")
        assert_eq!(
            to_hex(&hmac_sha1(b"Jefe", b"what do ya want for nothing?")),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
    }

    #[test]
    fn turn_send_and_data_indication_round_trip() {
        let peer: SocketAddr = "203.0.113.15:40000".parse().unwrap();
        let voice = encode_voice_payload(77, 24, 480, &[10, 20, 30, 40]);
        let mut ind = build_turn_send_indication(*b"TRN_TEST_123", peer, &voice).unwrap();
        // Flip Send Indication (0x0016) to Data Indication (0x0017) as TURN server would
        ind[0] = 0x00;
        ind[1] = 0x17;
        let parsed = parse_turn_message(&ind).unwrap();
        match parsed {
            TurnMessage::DataIndication { peer_addr, data } => {
                assert_eq!(peer_addr, peer);
                let (seq, sr_khz, cnt, adpcm) = decode_voice_payload(&data).unwrap();
                assert_eq!(seq, 77);
                assert_eq!(sr_khz, 24);
                assert_eq!(cnt, 480);
                assert_eq!(adpcm, &[10, 20, 30, 40]);
            }
            other => panic!("Unexpected TURN message: {other:?}"),
        }
    }

    #[test]
    fn parse_discord_tag_only_rejects_raw_ip() {
        assert_eq!(
            parse_discord_tag("", "Gabriel#7392").unwrap(),
            ("Gabriel".into(), "Gabriel#7392".into())
        );
        assert!(parse_discord_tag("Leo", "192.168.1.10:47890").is_err());
        assert!(parse_discord_tag("Leo", "192.168.1.10").is_err());
        assert!(parse_discord_tag("Leo", "SemTag").is_err());
    }

    #[test]
    fn supabase_headers_handle_publishable_and_jwt_keys() {
        let pub_h = build_supabase_headers("sb_publishable_abc123", false);
        assert!(pub_h.contains("apikey: sb_publishable_abc123\r\n"));
        assert!(!pub_h.contains("Authorization: Bearer"));

        let jwt_h = build_supabase_headers("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.test", true);
        assert!(jwt_h.contains("apikey: eyJ"));
        assert!(jwt_h.contains("Authorization: Bearer eyJ"));
        assert!(jwt_h.contains("Prefer: resolution=merge-duplicates,return=minimal\r\n"));
    }

    #[test]
    fn turn_stale_nonce_challenge_parsed_for_refresh_and_permission() {
        for err_code in [TURN_REFRESH_ERR, TURN_CREATE_PERM_ERR] {
            let mut pkt = Vec::new();
            pkt.extend_from_slice(&err_code.to_be_bytes());
            pkt.extend_from_slice(&0u16.to_be_bytes());
            pkt.extend_from_slice(&TURN_COOKIE);
            pkt.extend_from_slice(b"STALE_NONCE_");
            push_stun_attr(&mut pkt, ATTR_REALM, b"metered.ca");
            push_stun_attr(&mut pkt, ATTR_NONCE, b"fresh_nonce_42");
            push_stun_attr(&mut pkt, ATTR_ERROR_CODE, &[0, 0, 4, 38]);
            let total_len = (pkt.len() - 20) as u16;
            pkt[2..4].copy_from_slice(&total_len.to_be_bytes());

            match parse_turn_message(&pkt) {
                Some(TurnMessage::AuthChallenge {
                    tx_id,
                    msg_type,
                    code,
                    realm,
                    nonce,
                }) => {
                    assert_eq!(&tx_id, b"STALE_NONCE_");
                    assert_eq!(msg_type, err_code);
                    assert_eq!(code, 438);
                    assert_eq!(realm, "metered.ca");
                    assert_eq!(nonce, "fresh_nonce_42");
                }
                other => panic!("Expected AuthChallenge for 0x{err_code:04x}, got {other:?}"),
            }
        }
    }

    #[test]
    fn stun_binding_request_and_response_round_trip() {
        let tx = *b"PING_1234567";
        let mut pkt = build_stun_binding_request(tx);
        assert_eq!(&pkt[0..2], &[0x00, 0x01]);
        assert_eq!(&pkt[4..8], &TURN_COOKIE);
        assert_eq!(&pkt[8..20], &tx);

        // Simulate STUN Binding Response (0x0101)
        pkt[0] = 0x01;
        pkt[1] = 0x01;
        assert_eq!(
            parse_turn_message(&pkt),
            Some(TurnMessage::BindingOk {
                tx_id: tx,
                mapped_addr: None
            })
        );
    }

    #[test]
    fn hwid_discriminator_is_deterministic_and_in_range() {
        let d1 = generate_discriminator_from_hwid("a1b2c3d4-1111-2222-3333-444455556666");
        let d2 = generate_discriminator_from_hwid("a1b2c3d4-1111-2222-3333-444455556666");
        let d3 = generate_discriminator_from_hwid("ffffffff-9999-8888-7777-666655554444");
        assert_eq!(d1, d2);
        assert!((1000..=9999).contains(&d1));
        assert!((1000..=9999).contains(&d3));
    }

    #[test]
    fn turn_create_perm_ok_and_error_code_parsed() {
        let tx_ok = *b"TRNP_OK_1234";
        let mut ok_pkt = Vec::new();
        ok_pkt.extend_from_slice(&TURN_CREATE_PERM_RESP.to_be_bytes());
        ok_pkt.extend_from_slice(&0u16.to_be_bytes());
        ok_pkt.extend_from_slice(&TURN_COOKIE);
        ok_pkt.extend_from_slice(&tx_ok);
        assert_eq!(
            parse_turn_message(&ok_pkt),
            Some(TurnMessage::CreatePermOk { tx_id: tx_ok })
        );

        let mut err_pkt = Vec::new();
        err_pkt.extend_from_slice(&TURN_REFRESH_ERR.to_be_bytes());
        err_pkt.extend_from_slice(&0u16.to_be_bytes());
        err_pkt.extend_from_slice(&TURN_COOKIE);
        err_pkt.extend_from_slice(b"TRNR_ERR_437");
        // Error code 437: class=4 (400), number=37
        push_stun_attr(&mut err_pkt, ATTR_ERROR_CODE, &[0, 0, 4, 37, b'M', b'i', b's', b'm']);
        let total_len = (err_pkt.len() - 20) as u16;
        err_pkt[2..4].copy_from_slice(&total_len.to_be_bytes());
        assert_eq!(
            parse_turn_message(&err_pkt),
            Some(TurnMessage::Error {
                tx_id: *b"TRNR_ERR_437",
                msg_type: TURN_REFRESH_ERR,
                code: 437
            })
        );

        let peer: SocketAddr = "51.158.147.206:45000".parse().unwrap();
        let mut alloc_ok = Vec::new();
        alloc_ok.extend_from_slice(&TURN_ALLOCATE_RESP.to_be_bytes());
        alloc_ok.extend_from_slice(&0u16.to_be_bytes());
        alloc_ok.extend_from_slice(&TURN_COOKIE);
        alloc_ok.extend_from_slice(b"ALLOC_OK_123");
        push_stun_attr(&mut alloc_ok, ATTR_XOR_RELAYED_ADDR, &encode_xor_ipv4(peer).unwrap());
        push_stun_attr(&mut alloc_ok, ATTR_LIFETIME, &240u32.to_be_bytes());
        let alloc_len = (alloc_ok.len() - 20) as u16;
        alloc_ok[2..4].copy_from_slice(&alloc_len.to_be_bytes());
        assert_eq!(
            parse_turn_message(&alloc_ok),
            Some(TurnMessage::AllocateOk {
                tx_id: *b"ALLOC_OK_123",
                relayed_addr: peer,
                lifetime_secs: 240,
            })
        );

        let mut ref_ok = Vec::new();
        ref_ok.extend_from_slice(&TURN_REFRESH_RESP.to_be_bytes());
        ref_ok.extend_from_slice(&0u16.to_be_bytes());
        ref_ok.extend_from_slice(&TURN_COOKIE);
        ref_ok.extend_from_slice(b"REFR_OK_1234");
        push_stun_attr(&mut ref_ok, ATTR_LIFETIME, &240u32.to_be_bytes());
        let ref_len = (ref_ok.len() - 20) as u16;
        ref_ok[2..4].copy_from_slice(&ref_len.to_be_bytes());
        assert_eq!(
            parse_turn_message(&ref_ok),
            Some(TurnMessage::RefreshOk {
                tx_id: *b"REFR_OK_1234",
                lifetime_secs: 240
            })
        );
    }

    #[test]
    fn voice_dsp_normal_speech_opens_vad_with_noise_suppression() {
        let mut dsp = VoiceDspProcessor::new();
        let cfg = VoiceConfig {
            noise_suppression: NoiseSuppressionLevel::High,
            high_pass_filter: true,
            echo_cancellation: false,
            auto_gain_control: true,
            vad_threshold_db: -48.0,
            ..Default::default()
        };

        // Prime room noise (~-52 dB)
        for _ in 0..20 {
            let mut quiet = vec![80i16; 480];
            dsp.process_frame(&mut quiet, &cfg, 0.0, false, 24_000);
        }

        // Normal speech (~-32 dB sine wave) should cleanly open VAD gate
        let mut speech: Vec<i16> = (0..480)
            .map(|i| {
                let p = 2.0 * std::f32::consts::PI * 280.0 * (i as f32 / 24_000.0);
                (p.sin() * 1150.0) as i16
            })
            .collect();
        let stats = dsp.process_frame(&mut speech, &cfg, 0.0, false, 24_000);
        assert!(stats.gate_open, "Expected gate_open for normal speech, stats={stats:?}");
        assert!(stats.transmitting, "Expected transmitting for normal speech");
    }

    #[test]
    fn voice_dsp_sustained_soft_speech_does_not_chop() {
        let mut dsp = VoiceDspProcessor::new();
        let cfg = VoiceConfig {
            noise_suppression: NoiseSuppressionLevel::Medium,
            high_pass_filter: true,
            echo_cancellation: false,
            auto_gain_control: true,
            vad_threshold_db: -48.0,
            ..Default::default()
        };

        // ~0.011 RMS (~ -39 dBFS) sustained soft speech should never be swallowed as stationary hum
        for f in 0..40 {
            let mut soft: Vec<i16> = (0..480)
                .map(|i| {
                    let p = 2.0 * std::f32::consts::PI * 220.0 * (i as f32 / 24_000.0);
                    (p.sin() * 515.0) as i16
                })
                .collect();
            let stats = dsp.process_frame(&mut soft, &cfg, 0.0, false, 24_000);
            assert!(
                stats.transmitting,
                "Soft speech chopped on frame {f}: stats={stats:?}"
            );
        }
    }

    #[test]
    fn voice_dsp_hangover_survives_short_word_pauses() {
        let mut dsp = VoiceDspProcessor::new();
        let cfg = VoiceConfig {
            noise_suppression: NoiseSuppressionLevel::Medium,
            high_pass_filter: true,
            echo_cancellation: false,
            auto_gain_control: false,
            vad_threshold_db: -48.0,
            ..Default::default()
        };

        let mut speech: Vec<i16> = (0..480)
            .map(|i| {
                let p = 2.0 * std::f32::consts::PI * 300.0 * (i as f32 / 24_000.0);
                (p.sin() * 1400.0) as i16
            })
            .collect();
        let open_stats = dsp.process_frame(&mut speech, &cfg, 0.0, false, 24_000);
        assert!(open_stats.gate_open && open_stats.transmitting);

        // 12 frames = 240 ms short pause between words: hangover (400 ms / 20 frames) must hold open
        for f in 0..12 {
            let mut silence = vec![0i16; 480];
            let stats = dsp.process_frame(&mut silence, &cfg, 0.0, false, 24_000);
            assert!(
                stats.gate_open && stats.transmitting,
                "Hangover dropped too early at silence frame {f}: {stats:?}"
            );
        }
    }

    #[test]
    fn tags_eq_handles_unicode_accents_and_case() {
        assert!(tags_eq("João#1234", "joão#1234"));
        assert!(tags_eq("ÁGUA#9999", "água#9999"));
        assert!(!tags_eq("João#1234", "João#1235"));
    }

    fn make_test_shared() -> SpeakeShared {
        SpeakeShared {
            persist: SpeakePersistState::default(),
            supabase_connected: false,
            supabase_latency_ms: None,
            supabase_error: None,
            supabase_reconnect_gen: 1,
            presence_dirty: false,
            turn_ready: false,
            turn_perm_confirmed: false,
            turn_relay_addr: Some("51.158.147.206:40000".into()),
            turn_latency_ms: None,
            turn_status: String::new(),
            turn_reconnect_gen: 1,
            turn_permission_target: None,
            call_state: CallState::Idle,
            mic_test_active: false,
            meter_active: false,
            local_mic_db: -60.0,
            local_speaking: false,
            remote_speaking: false,
            remote_level_db: -60.0,
            remote_rms: 0.0,
            remote_last_audio: None,
            gate_open: false,
            noise_floor_db: -60.0,
            packets_sent: 0,
            packets_recv: 0,
            next_msg_id: 1,
            voice_seq: 1,
            last_played_seq: None,
            peer_relay_signal_at: None,
            input_devices: Vec::new(),
            output_devices: Vec::new(),
            playback_queue: VecDeque::new(),
            outgoing_cloud: VecDeque::new(),
            outgoing_voice_turn: VecDeque::new(),
        }
    }

    #[test]
    fn friend_requests_enforce_consent_and_handle_accept_decline_mutual() {
        let mut g = make_test_shared();

        // 1. Incoming FRIEND_REQ goes to friend_requests, NOT friends
        apply_friend_signal(&mut g, "Alice#1234", "Alice", "FRIEND_REQ", "");
        assert!(g.persist.friends.is_empty());
        assert_eq!(g.persist.friend_requests.len(), 1);
        assert!(g.persist.friend_requests[0].incoming);
        assert_eq!(g.persist.friend_requests[0].tag, "Alice#1234");

        // 2. FRIEND_DECLINE removes pending request
        apply_friend_signal(&mut g, "alice#1234", "Alice", "FRIEND_CANCEL", "");
        assert!(g.persist.friend_requests.is_empty());
        assert!(g.persist.friends.is_empty());

        // 2b. Unsolicited FRIEND_ACCEPT (and FRIEND_ACCEPT matching only an incoming request) must be ignored
        apply_friend_signal(&mut g, "Evil#6666", "Evil", "FRIEND_ACCEPT", "");
        assert!(g.persist.friends.is_empty());
        apply_friend_signal(&mut g, "PendingIn#1111", "PendingIn", "FRIEND_REQ", "");
        apply_friend_signal(&mut g, "PendingIn#1111", "PendingIn", "FRIEND_ACCEPT", "");
        assert!(g.persist.friends.is_empty());
        g.persist.friend_requests.retain(|r| r.tag != "PendingIn#1111");

        // 3. Outgoing request accepted by peer moves to friends
        g.persist.friend_requests.push(FriendRequest {
            tag: "Bob#5555".into(),
            name: "Bob".into(),
            incoming: false,
            created_ms: 1,
        });
        apply_friend_signal(&mut g, "bob#5555", "Bobby", "FRIEND_ACCEPT", "51.158.147.206:55555");
        assert!(g.persist.friend_requests.is_empty());
        assert_eq!(g.persist.friends.len(), 1);
        assert_eq!(g.persist.friends[0].tag, "Bob#5555");
        assert_eq!(g.persist.friends[0].name, "Bobby");

        // 4. Mutual simultaneous FRIEND_REQ auto-accepts and queues FRIEND_ACCEPT
        g.persist.friend_requests.push(FriendRequest {
            tag: "Carol#7777".into(),
            name: "Carol".into(),
            incoming: false,
            created_ms: 2,
        });
        apply_friend_signal(&mut g, "carol#7777", "Carol", "FRIEND_REQ", "");
        assert!(g.persist.friend_requests.is_empty());
        assert_eq!(g.persist.friends.len(), 2);
        assert!(matches!(
            g.outgoing_cloud.pop_back(),
            Some(OutgoingCloudAction::Signal { kind, .. }) if kind == "FRIEND_ACCEPT"
        ));
    }

    #[test]
    fn parse_cloudflare_turn_response_extracts_udp_server_and_creds() {
        let json = r#"{
            "iceServers": [
                { "urls": ["stun:stun.cloudflare.com:3478"] },
                {
                    "urls": [
                        "turn:turn.cloudflare.com:3478?transport=udp",
                        "turn:turn.cloudflare.com:3478?transport=tcp"
                    ],
                    "username": "cf_user_123",
                    "credential": "cf_pass_456"
                }
            ]
        }"#;
        let (srv, user, pass) = parse_cloudflare_turn_response(json).unwrap();
        assert_eq!(srv, "turn.cloudflare.com:3478");
        assert_eq!(user, "cf_user_123");
        assert_eq!(pass, "cf_pass_456");

        let single_obj = r#"{
            "iceServers": {
                "urls": ["turn:global.turn.cloudflare.com:3478?transport=udp"],
                "username": "u2",
                "credential": "p2"
            }
        }"#;
        let (s2, u2, p2) = parse_cloudflare_turn_response(single_obj).unwrap();
        assert_eq!(s2, "global.turn.cloudflare.com:3478");
        assert_eq!(u2, "u2");
        assert_eq!(p2, "p2");
    }

    #[test]
    fn turn_channel_bind_and_channel_data_round_trip() {
        let peer: SocketAddr = "172.64.10.20:40001".parse().unwrap();
        let req = build_turn_channel_bind(
            *b"TRNC_BIND_01",
            VOICE_CHANNEL_NUM,
            peer,
            "u",
            "p",
            "cloudflare",
            "n",
        )
        .unwrap();
        assert_eq!(u16::from_be_bytes([req[0], req[1]]), TURN_CHANNEL_BIND_REQ);

        let payload = encode_voice_payload_fec(55, 24, 480, &[1, 2, 3], Some(&[4, 5, 6]));
        let cdata = build_turn_channel_data(VOICE_CHANNEL_NUM, &payload);
        assert_eq!(
            parse_turn_message(&cdata),
            Some(TurnMessage::ChannelData {
                channel_num: VOICE_CHANNEL_NUM,
                data: payload,
            })
        );
    }

    #[test]
    fn voice_payload_v2_fec_round_trip_and_v1_compat() {
        let v1 = encode_voice_payload(10, 16, 320, &[9, 8, 7]);
        let (seq1, sr1, cnt1, cur1, prev1) = decode_voice_payload_fec(&v1).unwrap();
        assert_eq!((seq1, sr1, cnt1, cur1, prev1), (10, 16, 320, &[9u8, 8, 7][..], None));

        let v2 = encode_voice_payload_fec(11, 24, 480, &[1, 2, 3, 4], Some(&[5, 6, 7]));
        let (seq2, sr2, cnt2, cur2, prev2) = decode_voice_payload_fec(&v2).unwrap();
        assert_eq!(seq2, 11);
        assert_eq!(sr2, 24);
        assert_eq!(cnt2, 480);
        assert_eq!(cur2, &[1u8, 2, 3, 4]);
        assert_eq!(prev2, Some(&[5u8, 6, 7][..]));
    }
}
