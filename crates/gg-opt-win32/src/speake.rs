use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// ============================================================================
// Core Data Models & Persistence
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
            vad_threshold_db: -42.0,
            ptt_key: PttKey::V,
            ptt_release_delay_ms: 180,
            noise_suppression: NoiseSuppressionLevel::High,
            high_pass_filter: true,
            echo_cancellation: true,
            auto_gain_control: true,
            compressor_limiter: true,
            quality: VoiceQuality::Balanced24k,
            jitter_buffer_ms: 40,
            call_sounds: true,
            muted: false,
            deafened: false,
        }
    }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakeFriend {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default = "default_friend_vol")]
    pub volume_pct: f32,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
    #[serde(skip)]
    pub unread: u32,
    #[serde(skip)]
    pub online: bool,
    #[serde(skip)]
    pub via_relay: bool,
    #[serde(skip)]
    pub ping_ms: Option<u32>,
    #[serde(skip)]
    pub last_seen: Option<Instant>,
}

fn default_friend_vol() -> f32 {
    100.0
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallState {
    Idle,
    OutgoingRing {
        friend_id: String,
    },
    IncomingRing {
        friend_id: String,
        friend_name: String,
        addr: String,
    },
    Active {
        friend_id: String,
        friend_name: String,
        addr: String,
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
    pub listen_port: u16,
    pub server_addr: String,
    pub friends: Vec<SpeakeFriend>,
    pub voice_cfg: VoiceConfig,
}

fn generate_discriminator(seed_name: &str) -> u16 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ unix_ms_now();
    for b in seed_name.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (1000 + (h % 9000)) as u16
}

fn make_user_tag(prefix: &str, existing_tag: &str) -> String {
    let clean_prefix: String = prefix
        .trim()
        .chars()
        .filter(|c| !matches!(c, '#' | '@' | '/' | '\\'))
        .take(24)
        .collect();
    let base = if clean_prefix.is_empty() {
        "Player".to_string()
    } else {
        clean_prefix
    };
    let disc = existing_tag
        .rsplit_once('#')
        .and_then(|(_, d)| d.trim().parse::<u16>().ok())
        .filter(|&d| (1000..=9999).contains(&d))
        .unwrap_or_else(|| generate_discriminator(&base));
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
            listen_port: 47890,
            server_addr: String::new(),
            friends: Vec::new(),
            voice_cfg: VoiceConfig::default(),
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
        let mut st = match std::fs::read_to_string(Self::path()) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        if st.user_tag.trim().is_empty() || !st.user_tag.contains('#') {
            st.user_tag = make_user_tag(&st.display_name, "");
            let _ = st.save();
        }
        st
    }

    pub fn save(&self) -> std::io::Result<()> {
        let p = Self::path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(p, json)
    }
}

#[derive(Debug, Clone)]
pub struct SpeakeSnapshot {
    pub display_name: String,
    pub user_tag: String,
    pub local_address: String,
    pub public_address: Option<String>,
    pub invite_code: String,
    pub bound_port: u16,
    pub server_addr: String,
    pub server_online: bool,
    pub server_ping_ms: Option<u32>,
    pub stun_status: String,
    pub friends: Vec<SpeakeFriend>,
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
// Pure-Rust IMA-ADPCM Codec (4:1 Compression, Loss-Resilient Per-Packet Block)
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
    let mut step_index = 0usize;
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
    let mut out = Vec::with_capacity(expected_samples);
    out.push(predictor as i16);

    for &byte in &data[4..] {
        for shift in [0u8, 4u8] {
            if out.len() >= expected_samples {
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
    agc_gain: f32,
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
            prev_rms: 0.004,
            noise_floor_rms: 0.004,
            ns_gain: 1.0,
            agc_gain: 1.0,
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

        // 1. High-Pass Filter (~100 Hz) + Input Gain
        const HP_ALPHA: f32 = 0.965;
        for &s in samples.iter() {
            let x = (s as f32 / 32768.0) * in_gain;
            let y = if cfg.high_pass_filter {
                let hp = HP_ALPHA * (self.hp_prev_y + x - self.hp_prev_x);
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

        // 2. Adaptive Stationary Noise Floor Estimator
        let stationary_hum = pre_rms < 0.04 && (pre_rms - self.prev_rms).abs() <= pre_rms * 0.18;
        self.prev_rms = pre_rms;
        if pre_rms < self.noise_floor_rms {
            self.noise_floor_rms = self.noise_floor_rms * 0.85 + pre_rms * 0.15;
        } else if stationary_hum {
            self.noise_floor_rms = self.noise_floor_rms * 0.90 + pre_rms * 0.10;
        } else if pre_rms < self.noise_floor_rms * 1.45 {
            self.noise_floor_rms = self.noise_floor_rms * 0.992 + pre_rms * 0.008;
        }
        self.noise_floor_rms = self.noise_floor_rms.clamp(0.0005, 0.25);

        // 3. Adaptive Noise Suppressor (smooth SNR expander envelope)
        let target_ns_gain = match cfg.noise_suppression {
            NoiseSuppressionLevel::Off => 1.0,
            lvl => {
                let (min_gain, knee_snr) = match lvl {
                    NoiseSuppressionLevel::Off => (1.0, 1.0),
                    NoiseSuppressionLevel::Low => (0.25, 1.7),    // -12 dB
                    NoiseSuppressionLevel::Medium => (0.08, 2.2), // -22 dB
                    NoiseSuppressionLevel::High => (0.016, 2.8),  // -36 dB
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
        let coeff = if target_ns_gain > self.ns_gain {
            0.45 // fast open for voice onset
        } else {
            0.14 // smooth release to avoid choppy tails
        };
        self.ns_gain = self.ns_gain * (1.0 - coeff) + target_ns_gain * coeff;

        // 4. Echo Ducking (AEC) when remote party is speaking strongly
        let aec_gain = if cfg.echo_cancellation && remote_rms > 0.02 {
            (1.0 - (remote_rms - 0.02) * 3.0).clamp(0.125, 1.0)
        } else {
            1.0
        };

        let post_ns_rms = pre_rms * self.ns_gain * aec_gain;
        let level_db = rms_to_db(post_ns_rms);
        let noise_floor_db = rms_to_db(self.noise_floor_rms);

        // 5. VAD Noise Gate & Push-to-Talk logic (20ms frames)
        let vad_open = level_db >= cfg.vad_threshold_db;
        if vad_open {
            self.gate_hold_frames = 11; // ~220ms hold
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

        // 6. Auto Gain Control (AGC) when voice gate is open
        if cfg.auto_gain_control && gate_open && post_ns_rms > 0.005 {
            let desired = (0.14 / post_ns_rms).clamp(0.5, 2.5);
            self.agc_gain = self.agc_gain * 0.96 + desired * 0.04;
        } else if !cfg.auto_gain_control {
            self.agc_gain = 1.0;
        }

        let total_gain = self.ns_gain * aec_gain * self.agc_gain;

        // 7. Apply combined gain + Soft-Knee Compressor/Limiter (or zero when muted/gated)
        if want_tx {
            for (dst, &s) in samples.iter_mut().zip(work.iter()) {
                let mut v = s * total_gain;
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
        } else {
            samples.fill(0);
        }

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
// Binary UDP P2P Protocol ("GGSP" + version 1 + type byte)
// ============================================================================

const PROTO_MAGIC: &[u8; 4] = b"GGSP";
const PROTO_VERSION: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeakePacket {
    Ping {
        ts_ms: u64,
        name: String,
    },
    Pong {
        ts_ms: u64,
        name: String,
    },
    Chat {
        msg_id: u64,
        name: String,
        text: String,
    },
    ChatAck {
        msg_id: u64,
    },
    CallRing {
        name: String,
    },
    CallAccept {
        name: String,
    },
    CallHangup,
    VoiceFrame {
        seq: u32,
        sample_rate_khz: u8,
        sample_count: u16,
        adpcm: Vec<u8>,
    },
    ServerRegister {
        tag: String,
        name: String,
        lan_addr: String,
        ts_ms: u64,
    },
    ServerRegisterAck {
        public_addr: String,
        ts_ms: u64,
    },
    ServerResolve {
        requester_tag: String,
        target_tag: String,
    },
    ServerPeerInfo {
        target_tag: String,
        name: String,
        public_addr: String,
        lan_addr: String,
    },
    ServerPunchNotify {
        from_tag: String,
        from_name: String,
        public_addr: String,
        lan_addr: String,
    },
    ServerRelaySend {
        from_tag: String,
        target_tag: String,
        payload: Vec<u8>,
    },
    ServerRelayRecv {
        from_tag: String,
        payload: Vec<u8>,
    },
}

// ============================================================================
// Pure-Rust RFC 5389 STUN Client (NAT Public IP:Port Discovery)
// ============================================================================

pub fn build_stun_binding_request(tx_id: [u8; 12]) -> [u8; 20] {
    let mut req = [0u8; 20];
    req[0] = 0x00;
    req[1] = 0x01; // Binding Request
    req[2] = 0x00;
    req[3] = 0x00; // Length = 0
    req[4] = 0x21;
    req[5] = 0x12;
    req[6] = 0xA4;
    req[7] = 0x42; // RFC 5389 Magic Cookie
    req[8..20].copy_from_slice(&tx_id);
    req
}

pub fn parse_stun_binding_response(buf: &[u8]) -> Option<SocketAddr> {
    if buf.len() < 20 || buf[0] != 0x01 || buf[1] != 0x01 {
        return None;
    }
    if buf[4..8] != [0x21, 0x12, 0xA4, 0x42] {
        return None;
    }
    let msg_len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
    let end = (20 + msg_len).min(buf.len());
    let mut pos = 20usize;
    let mut fallback_mapped: Option<SocketAddr> = None;

    while pos + 4 <= end {
        let attr_type = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
        let attr_len = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]) as usize;
        pos += 4;
        if pos + attr_len > end {
            break;
        }
        let val = &buf[pos..pos + attr_len];
        if attr_type == 0x0020 && val.len() >= 8 && val[1] == 0x01 {
            let port = u16::from_be_bytes([val[2], val[3]]) ^ 0x2112;
            let ip = Ipv4Addr::new(
                val[4] ^ 0x21,
                val[5] ^ 0x12,
                val[6] ^ 0xA4,
                val[7] ^ 0x42,
            );
            return Some(SocketAddr::from((ip, port)));
        } else if attr_type == 0x0001 && val.len() >= 8 && val[1] == 0x01 {
            let port = u16::from_be_bytes([val[2], val[3]]);
            let ip = Ipv4Addr::new(val[4], val[5], val[6], val[7]);
            fallback_mapped = Some(SocketAddr::from((ip, port)));
        }
        let padded = (attr_len + 3) & !3;
        pos += padded;
    }
    fallback_mapped
}

pub fn parse_friend_input(name_hint: &str, raw_input: &str) -> Result<(String, Option<String>, String), String> {
    let input = raw_input.trim();
    if input.is_empty() {
        return Err("Informe o @Tag (ex: Gabriel#7392), Código de Convite ou IP:Porta.".into());
    }

    if let Some(rest) = input.strip_prefix("speake://") {
        let (tag_part, addr_part) = rest
            .split_once('@')
            .ok_or_else(|| "Convite inválido. Esperado: speake://Nome#1234@IP:Porta".to_string())?;
        let tag_clean = tag_part.trim();
        let addr_norm = if addr_part.trim().contains(':') {
            addr_part.trim().to_string()
        } else {
            format!("{}:47890", addr_part.trim())
        };
        let sa: SocketAddr = addr_norm
            .parse()
            .map_err(|_| "IP:Porta inválido no código de convite.".to_string())?;
        let derived_name = tag_clean
            .split_once('#')
            .map(|(n, _)| n.trim())
            .unwrap_or(tag_clean);
        let final_name = if name_hint.trim().is_empty() {
            derived_name.to_string()
        } else {
            name_hint.trim().to_string()
        };
        if final_name.is_empty() {
            return Err("Nome inválido no convite.".into());
        }
        let tag_opt = if tag_clean.contains('#') {
            Some(tag_clean.to_string())
        } else {
            None
        };
        return Ok((final_name, tag_opt, sa.to_string()));
    }

    if input.contains('#') && !input.contains(':') {
        let (base, disc) = input
            .split_once('#')
            .ok_or_else(|| "Tag inválida. Use Nome#1234".to_string())?;
        if base.trim().is_empty() || disc.trim().is_empty() {
            return Err("Tag inválida. Use Nome#1234".to_string());
        }
        let tag_clean = format!("{}#{}", base.trim(), disc.trim());
        let final_name = if name_hint.trim().is_empty() {
            base.trim().to_string()
        } else {
            name_hint.trim().to_string()
        };
        return Ok((final_name, Some(tag_clean), String::new()));
    }

    let final_name = name_hint.trim();
    if final_name.is_empty() {
        return Err("Informe o apelido do amigo (ou use Nome#1234 / speake://...).".into());
    }
    let normalized_addr = if input.contains(':') {
        input.to_string()
    } else {
        format!("{input}:47890")
    };
    let parsed: SocketAddr = normalized_addr
        .parse()
        .map_err(|_| "Endereço inválido. Use Nome#1234, speake://... ou IP:Porta.".to_string())?;
    Ok((final_name.to_string(), None, parsed.to_string()))
}

fn push_len_str(out: &mut Vec<u8>, s: &str, max_bytes: usize) {
    let bytes = s.as_bytes();
    let mut end = bytes.len().min(max_bytes);
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let slice = &bytes[..end];
    out.extend_from_slice(&(slice.len() as u16).to_le_bytes());
    out.extend_from_slice(slice);
}

fn read_len_str(buf: &[u8], pos: &mut usize) -> Option<String> {
    if *pos + 2 > buf.len() {
        return None;
    }
    let len = u16::from_le_bytes([buf[*pos], buf[*pos + 1]]) as usize;
    *pos += 2;
    if *pos + len > buf.len() {
        return None;
    }
    let s = String::from_utf8_lossy(&buf[*pos..*pos + len]).into_owned();
    *pos += len;
    Some(s)
}

pub fn encode_packet(pkt: &SpeakePacket) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(PROTO_MAGIC);
    out.push(PROTO_VERSION);
    match pkt {
        SpeakePacket::Ping { ts_ms, name } => {
            out.push(0x01);
            out.extend_from_slice(&ts_ms.to_le_bytes());
            push_len_str(&mut out, name, 64);
        }
        SpeakePacket::Pong { ts_ms, name } => {
            out.push(0x02);
            out.extend_from_slice(&ts_ms.to_le_bytes());
            push_len_str(&mut out, name, 64);
        }
        SpeakePacket::Chat { msg_id, name, text } => {
            out.push(0x03);
            out.extend_from_slice(&msg_id.to_le_bytes());
            push_len_str(&mut out, name, 64);
            push_len_str(&mut out, text, 1024);
        }
        SpeakePacket::ChatAck { msg_id } => {
            out.push(0x04);
            out.extend_from_slice(&msg_id.to_le_bytes());
        }
        SpeakePacket::CallRing { name } => {
            out.push(0x05);
            push_len_str(&mut out, name, 64);
        }
        SpeakePacket::CallAccept { name } => {
            out.push(0x06);
            push_len_str(&mut out, name, 64);
        }
        SpeakePacket::CallHangup => {
            out.push(0x07);
        }
        SpeakePacket::VoiceFrame {
            seq,
            sample_rate_khz,
            sample_count,
            adpcm,
        } => {
            out.push(0x08);
            out.extend_from_slice(&seq.to_le_bytes());
            out.push(*sample_rate_khz);
            out.extend_from_slice(&sample_count.to_le_bytes());
            out.extend_from_slice(adpcm);
        }
        SpeakePacket::ServerRegister {
            tag,
            name,
            lan_addr,
            ts_ms,
        } => {
            out.push(0x10);
            push_len_str(&mut out, tag, 64);
            push_len_str(&mut out, name, 64);
            push_len_str(&mut out, lan_addr, 64);
            out.extend_from_slice(&ts_ms.to_le_bytes());
        }
        SpeakePacket::ServerRegisterAck { public_addr, ts_ms } => {
            out.push(0x11);
            push_len_str(&mut out, public_addr, 64);
            out.extend_from_slice(&ts_ms.to_le_bytes());
        }
        SpeakePacket::ServerResolve {
            requester_tag,
            target_tag,
        } => {
            out.push(0x12);
            push_len_str(&mut out, requester_tag, 64);
            push_len_str(&mut out, target_tag, 64);
        }
        SpeakePacket::ServerPeerInfo {
            target_tag,
            name,
            public_addr,
            lan_addr,
        } => {
            out.push(0x13);
            push_len_str(&mut out, target_tag, 64);
            push_len_str(&mut out, name, 64);
            push_len_str(&mut out, public_addr, 64);
            push_len_str(&mut out, lan_addr, 64);
        }
        SpeakePacket::ServerPunchNotify {
            from_tag,
            from_name,
            public_addr,
            lan_addr,
        } => {
            out.push(0x14);
            push_len_str(&mut out, from_tag, 64);
            push_len_str(&mut out, from_name, 64);
            push_len_str(&mut out, public_addr, 64);
            push_len_str(&mut out, lan_addr, 64);
        }
        SpeakePacket::ServerRelaySend {
            from_tag,
            target_tag,
            payload,
        } => {
            out.push(0x15);
            push_len_str(&mut out, from_tag, 64);
            push_len_str(&mut out, target_tag, 64);
            out.extend_from_slice(&(payload.len().min(2048) as u16).to_le_bytes());
            out.extend_from_slice(&payload[..payload.len().min(2048)]);
        }
        SpeakePacket::ServerRelayRecv { from_tag, payload } => {
            out.push(0x16);
            push_len_str(&mut out, from_tag, 64);
            out.extend_from_slice(&(payload.len().min(2048) as u16).to_le_bytes());
            out.extend_from_slice(&payload[..payload.len().min(2048)]);
        }
    }
    out
}

pub fn decode_packet(buf: &[u8]) -> Option<SpeakePacket> {
    if buf.len() < 6 || &buf[0..4] != PROTO_MAGIC || buf[4] != PROTO_VERSION {
        return None;
    }
    let kind = buf[5];
    let mut pos = 6usize;
    match kind {
        0x01 => {
            if pos + 8 > buf.len() {
                return None;
            }
            let ts_ms = u64::from_le_bytes(buf[pos..pos + 8].try_into().ok()?);
            pos += 8;
            let name = read_len_str(buf, &mut pos)?;
            Some(SpeakePacket::Ping { ts_ms, name })
        }
        0x02 => {
            if pos + 8 > buf.len() {
                return None;
            }
            let ts_ms = u64::from_le_bytes(buf[pos..pos + 8].try_into().ok()?);
            pos += 8;
            let name = read_len_str(buf, &mut pos)?;
            Some(SpeakePacket::Pong { ts_ms, name })
        }
        0x03 => {
            if pos + 8 > buf.len() {
                return None;
            }
            let msg_id = u64::from_le_bytes(buf[pos..pos + 8].try_into().ok()?);
            pos += 8;
            let name = read_len_str(buf, &mut pos)?;
            let text = read_len_str(buf, &mut pos)?;
            Some(SpeakePacket::Chat { msg_id, name, text })
        }
        0x04 => {
            if pos + 8 > buf.len() {
                return None;
            }
            let msg_id = u64::from_le_bytes(buf[pos..pos + 8].try_into().ok()?);
            Some(SpeakePacket::ChatAck { msg_id })
        }
        0x05 => {
            let name = read_len_str(buf, &mut pos)?;
            Some(SpeakePacket::CallRing { name })
        }
        0x06 => {
            let name = read_len_str(buf, &mut pos)?;
            Some(SpeakePacket::CallAccept { name })
        }
        0x07 => Some(SpeakePacket::CallHangup),
        0x08 => {
            if pos + 7 > buf.len() {
                return None;
            }
            let seq = u32::from_le_bytes(buf[pos..pos + 4].try_into().ok()?);
            let sample_rate_khz = buf[pos + 4];
            let sample_count = u16::from_le_bytes([buf[pos + 5], buf[pos + 6]]);
            pos += 7;
            Some(SpeakePacket::VoiceFrame {
                seq,
                sample_rate_khz,
                sample_count,
                adpcm: buf[pos..].to_vec(),
            })
        }
        0x10 => {
            let tag = read_len_str(buf, &mut pos)?;
            let name = read_len_str(buf, &mut pos)?;
            let lan_addr = read_len_str(buf, &mut pos)?;
            if pos + 8 > buf.len() {
                return None;
            }
            let ts_ms = u64::from_le_bytes(buf[pos..pos + 8].try_into().ok()?);
            Some(SpeakePacket::ServerRegister {
                tag,
                name,
                lan_addr,
                ts_ms,
            })
        }
        0x11 => {
            let public_addr = read_len_str(buf, &mut pos)?;
            if pos + 8 > buf.len() {
                return None;
            }
            let ts_ms = u64::from_le_bytes(buf[pos..pos + 8].try_into().ok()?);
            Some(SpeakePacket::ServerRegisterAck { public_addr, ts_ms })
        }
        0x12 => {
            let requester_tag = read_len_str(buf, &mut pos)?;
            let target_tag = read_len_str(buf, &mut pos)?;
            Some(SpeakePacket::ServerResolve {
                requester_tag,
                target_tag,
            })
        }
        0x13 => {
            let target_tag = read_len_str(buf, &mut pos)?;
            let name = read_len_str(buf, &mut pos)?;
            let public_addr = read_len_str(buf, &mut pos)?;
            let lan_addr = read_len_str(buf, &mut pos)?;
            Some(SpeakePacket::ServerPeerInfo {
                target_tag,
                name,
                public_addr,
                lan_addr,
            })
        }
        0x14 => {
            let from_tag = read_len_str(buf, &mut pos)?;
            let from_name = read_len_str(buf, &mut pos)?;
            let public_addr = read_len_str(buf, &mut pos)?;
            let lan_addr = read_len_str(buf, &mut pos)?;
            Some(SpeakePacket::ServerPunchNotify {
                from_tag,
                from_name,
                public_addr,
                lan_addr,
            })
        }
        0x15 => {
            let from_tag = read_len_str(buf, &mut pos)?;
            let target_tag = read_len_str(buf, &mut pos)?;
            if pos + 2 > buf.len() {
                return None;
            }
            let plen = u16::from_le_bytes([buf[pos], buf[pos + 1]]) as usize;
            pos += 2;
            if pos + plen > buf.len() {
                return None;
            }
            Some(SpeakePacket::ServerRelaySend {
                from_tag,
                target_tag,
                payload: buf[pos..pos + plen].to_vec(),
            })
        }
        0x16 => {
            let from_tag = read_len_str(buf, &mut pos)?;
            if pos + 2 > buf.len() {
                return None;
            }
            let plen = u16::from_le_bytes([buf[pos], buf[pos + 1]]) as usize;
            pos += 2;
            if pos + plen > buf.len() {
                return None;
            }
            Some(SpeakePacket::ServerRelayRecv {
                from_tag,
                payload: buf[pos..pos + plen].to_vec(),
            })
        }
        _ => None,
    }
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

    pub const WAVE_MAPPER: usize = u32::MAX as usize;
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
        usize,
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
        usize,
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

pub fn detect_lan_ip() -> String {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
        return "127.0.0.1".into();
    };
    if sock.connect("8.8.8.8:80").is_ok() {
        if let Ok(addr) = sock.local_addr() {
            return addr.ip().to_string();
        }
    }
    "127.0.0.1".into()
}

// ============================================================================
// Runtime Service State & Worker Threads
// ============================================================================

struct PlaybackFrame {
    sample_rate: u32,
    samples: Vec<i16>,
    chime: bool,
}

struct SpeakeShared {
    persist: SpeakePersistState,
    bound_port: u16,
    local_ip: String,
    public_address: Option<String>,
    stun_status: String,
    stun_refresh_requested: bool,
    stun_endpoints: Vec<SocketAddr>,
    server_resolved_addr: Option<SocketAddr>,
    server_online: bool,
    server_ping_ms: Option<u32>,
    server_last_ack: Option<Instant>,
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
    input_devices: Vec<AudioDeviceInfo>,
    output_devices: Vec<AudioDeviceInfo>,
    playback_queue: VecDeque<PlaybackFrame>,
    outgoing_udp: VecDeque<(SocketAddr, Vec<u8>)>,
}

pub struct SpeakeService {
    shared: Arc<Mutex<SpeakeShared>>,
    stop_flag: Arc<AtomicBool>,
}

fn spawn_dns_resolver(shared: Arc<Mutex<SpeakeShared>>, server_addr: String, resolve_stun: bool) {
    std::thread::spawn(move || {
        let mut stun_ips = Vec::new();
        if resolve_stun {
            for host in ["stun.l.google.com:19302", "stun.cloudflare.com:3478"] {
                if let Ok(mut iter) = host.to_socket_addrs() {
                    if let Some(sa) = iter.find(|a| a.is_ipv4()) {
                        stun_ips.push(sa);
                    }
                }
            }
        }
        let srv_sa = if server_addr.trim().is_empty() {
            None
        } else {
            let norm = if server_addr.trim().contains(':') {
                server_addr.trim().to_string()
            } else {
                format!("{}:47891", server_addr.trim())
            };
            norm.to_socket_addrs()
                .ok()
                .and_then(|mut it| it.find(|a| a.is_ipv4()))
        };
        if let Ok(mut g) = shared.lock() {
            if resolve_stun && !stun_ips.is_empty() {
                g.stun_endpoints = stun_ips;
                g.stun_refresh_requested = true;
            }
            g.server_resolved_addr = srv_sa;
            g.server_online = false;
            g.server_ping_ms = None;
            g.server_last_ack = None;
        }
    });
}

fn send_to_friend_inner(g: &mut SpeakeShared, friend_id: &str, pkt: &SpeakePacket) {
    let Some(friend) = g.persist.friends.iter().find(|f| f.id == friend_id) else {
        return;
    };
    let direct_sa = friend.address.parse::<SocketAddr>().ok();
    let use_relay = friend.via_relay || direct_sa.is_none();

    if !use_relay {
        if let Some(sa) = direct_sa {
            g.outgoing_udp.push_back((sa, encode_packet(pkt)));
            return;
        }
    }

    if let (Some(target_tag), Some(srv_sa)) = (&friend.tag, g.server_resolved_addr) {
        if g.server_online {
            let relay_pkt = SpeakePacket::ServerRelaySend {
                from_tag: g.persist.user_tag.clone(),
                target_tag: target_tag.clone(),
                payload: encode_packet(pkt),
            };
            g.outgoing_udp.push_back((srv_sa, encode_packet(&relay_pkt)));
            return;
        }
    }

    if let Some(sa) = direct_sa {
        g.outgoing_udp.push_back((sa, encode_packet(pkt)));
    }
}

impl SpeakeService {
    pub fn start(wake: Box<dyn Fn() + Send + Sync>) -> Self {
        let mut persist = SpeakePersistState::load();
        for f in &mut persist.friends {
            f.unread = 0;
            f.online = false;
            f.via_relay = false;
            f.ping_ms = None;
            f.last_seen = None;
        }
        let (input_devices, output_devices) = enumerate_audio_devices();
        let local_ip = detect_lan_ip();
        let server_addr_init = persist.server_addr.clone();

        // Try binding requested port (default 47890), fallback to OS ephemeral port
        let requested_port = persist.listen_port;
        let sock = UdpSocket::bind(("0.0.0.0", requested_port))
            .or_else(|_| UdpSocket::bind("0.0.0.0:0"))
            .ok();
        let bound_port = sock
            .as_ref()
            .and_then(|s| s.local_addr().ok())
            .map(|a| a.port())
            .unwrap_or(requested_port);
        if let Some(ref s) = sock {
            let _ = s.set_read_timeout(Some(Duration::from_millis(20)));
        }

        let next_msg_id = unix_ms_now().max(1);
        let shared = Arc::new(Mutex::new(SpeakeShared {
            persist,
            bound_port,
            local_ip,
            public_address: None,
            stun_status: "Consultando STUN...".into(),
            stun_refresh_requested: true,
            stun_endpoints: Vec::new(),
            server_resolved_addr: None,
            server_online: false,
            server_ping_ms: None,
            server_last_ack: None,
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
            input_devices,
            output_devices,
            playback_queue: VecDeque::with_capacity(32),
            outgoing_udp: VecDeque::with_capacity(64),
        }));

        spawn_dns_resolver(Arc::clone(&shared), server_addr_init, true);

        let stop_flag = Arc::new(AtomicBool::new(false));
        let wake_arc: Arc<dyn Fn() + Send + Sync> = Arc::from(wake);

        if let Some(udp_sock) = sock {
            let st_net = Arc::clone(&shared);
            let stop_net = Arc::clone(&stop_flag);
            let wake_net = Arc::clone(&wake_arc);
            std::thread::spawn(move || run_network_loop(udp_sock, st_net, stop_net, wake_net));
        }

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

    pub fn snapshot(&self) -> SpeakeSnapshot {
        let g = self.shared.lock().expect("speake mutex");
        let remote_alive = g
            .remote_last_audio
            .map(|t| t.elapsed() <= Duration::from_millis(260))
            .unwrap_or(false);
        let local_address = format!("{}:{}", g.local_ip, g.bound_port);
        let best_addr = g
            .public_address
            .as_deref()
            .unwrap_or(&local_address);
        let invite_code = format!("speake://{}@{best_addr}", g.persist.user_tag);
        SpeakeSnapshot {
            display_name: g.persist.display_name.clone(),
            user_tag: g.persist.user_tag.clone(),
            local_address,
            public_address: g.public_address.clone(),
            invite_code,
            bound_port: g.bound_port,
            server_addr: g.persist.server_addr.clone(),
            server_online: g.server_online,
            server_ping_ms: g.server_ping_ms,
            stun_status: g.stun_status.clone(),
            friends: g.persist.friends.clone(),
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

    pub fn refresh_stun(&self) {
        if let Ok(mut g) = self.shared.lock() {
            g.stun_status = "Consultando STUN...".into();
            g.stun_refresh_requested = true;
        }
        spawn_dns_resolver(Arc::clone(&self.shared), String::new(), true);
    }

    pub fn set_server_addr(&self, addr: &str) {
        let trimmed = addr.trim().to_string();
        if let Ok(mut g) = self.shared.lock() {
            g.persist.server_addr = trimmed.clone();
            g.server_online = false;
            g.server_ping_ms = None;
            g.server_last_ack = None;
            let _ = g.persist.save();
        }
        spawn_dns_resolver(Arc::clone(&self.shared), trimmed, false);
    }

    pub fn set_display_name(&self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(mut g) = self.shared.lock() {
            g.persist.display_name = trimmed.to_string();
            g.persist.user_tag = make_user_tag(trimmed, &g.persist.user_tag);
            let _ = g.persist.save();
        }
    }

    pub fn update_voice_cfg(&self, f: impl FnOnce(&mut VoiceConfig)) {
        if let Ok(mut g) = self.shared.lock() {
            f(&mut g.persist.voice_cfg);
            let _ = g.persist.save();
        }
    }

    pub fn toggle_mic_test(&self) {
        if let Ok(mut g) = self.shared.lock() {
            g.mic_test_active = !g.mic_test_active;
            if !g.mic_test_active {
                g.playback_queue.clear();
            }
        }
    }

    pub fn add_friend(&self, name: &str, input: &str) -> Result<String, String> {
        let (friend_name, tag_opt, parsed_addr) = parse_friend_input(name, input)?;

        let mut g = self.shared.lock().map_err(|_| "Erro interno".to_string())?;
        let id = format!(
            "f_{}",
            unix_ms_now().saturating_add(g.persist.friends.len() as u64 + 1)
        );
        let friend = SpeakeFriend {
            id: id.clone(),
            name: friend_name,
            address: parsed_addr.clone(),
            tag: tag_opt.clone(),
            volume_pct: 100.0,
            messages: Vec::new(),
            unread: 0,
            online: false,
            via_relay: parsed_addr.is_empty() && tag_opt.is_some(),
            ping_ms: None,
            last_seen: None,
        };
        if let Ok(sa) = parsed_addr.parse::<SocketAddr>() {
            let ping_pkt = encode_packet(&SpeakePacket::Ping {
                ts_ms: unix_ms_now(),
                name: g.persist.display_name.clone(),
            });
            g.outgoing_udp.push_back((sa, ping_pkt));
        }
        if let (Some(target_tag), Some(srv_sa)) = (&tag_opt, g.server_resolved_addr) {
            let resolve_pkt = encode_packet(&SpeakePacket::ServerResolve {
                requester_tag: g.persist.user_tag.clone(),
                target_tag: target_tag.clone(),
            });
            g.outgoing_udp.push_back((srv_sa, resolve_pkt));
        }
        g.persist.friends.push(friend);
        let _ = g.persist.save();
        Ok(id)
    }

    pub fn remove_friend(&self, friend_id: &str) {
        if let Ok(mut g) = self.shared.lock() {
            let in_call = matches!(
                &g.call_state,
                CallState::Active { friend_id: fid, .. }
                    | CallState::IncomingRing { friend_id: fid, .. }
                    | CallState::OutgoingRing { friend_id: fid } if fid == friend_id
            );
            if in_call {
                send_to_friend_inner(&mut g, friend_id, &SpeakePacket::CallHangup);
                g.call_state = CallState::Idle;
            }
            g.persist.friends.retain(|f| f.id != friend_id);
            let _ = g.persist.save();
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
        if let Ok(mut g) = self.shared.lock() {
            if let Some(f) = g.persist.friends.iter_mut().find(|f| f.id == friend_id) {
                f.volume_pct = vol_pct.clamp(0.0, 200.0);
                let _ = g.persist.save();
            }
        }
    }

    pub fn send_chat(&self, friend_id: &str, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(mut g) = self.shared.lock() {
            let my_name = g.persist.display_name.clone();
            g.next_msg_id = g.next_msg_id.wrapping_add(1);
            let msg_id = g.next_msg_id;
            if let Some(f) = g.persist.friends.iter_mut().find(|f| f.id == friend_id) {
                f.messages.push(ChatMessage {
                    id: msg_id,
                    outgoing: true,
                    sender: my_name.clone(),
                    text: trimmed.to_string(),
                    timestamp: current_hhmm(),
                    delivered: false,
                });
                if f.messages.len() > 250 {
                    let drop_n = f.messages.len() - 250;
                    f.messages.drain(0..drop_n);
                }
            }
            send_to_friend_inner(
                &mut g,
                friend_id,
                &SpeakePacket::Chat {
                    msg_id,
                    name: my_name,
                    text: trimmed.to_string(),
                },
            );
            let _ = g.persist.save();
        }
    }

    pub fn start_call(&self, friend_id: &str) {
        if let Ok(mut g) = self.shared.lock() {
            let Some(friend) = g.persist.friends.iter().find(|f| f.id == friend_id).cloned() else {
                return;
            };
            if friend.address.parse::<SocketAddr>().is_err()
                && !(friend.tag.is_some() && g.server_online)
            {
                return;
            }
            let my_name = g.persist.display_name.clone();
            g.call_state = CallState::OutgoingRing {
                friend_id: friend.id.clone(),
            };
            send_to_friend_inner(&mut g, &friend.id, &SpeakePacket::CallRing { name: my_name });
        }
    }

    pub fn accept_call(&self) {
        if let Ok(mut g) = self.shared.lock() {
            if let CallState::IncomingRing {
                friend_id,
                friend_name,
                addr,
            } = g.call_state.clone()
            {
                let my_name = g.persist.display_name.clone();
                send_to_friend_inner(
                    &mut g,
                    &friend_id,
                    &SpeakePacket::CallAccept { name: my_name },
                );
                g.playback_queue.clear();
                if g.persist.voice_cfg.call_sounds {
                    let sr = g.persist.voice_cfg.quality.sample_rate();
                    push_chime(&mut g.playback_queue, sr, 523.25, 659.25);
                }
                g.call_state = CallState::Active {
                    friend_id,
                    friend_name,
                    addr,
                    started_at: Instant::now(),
                };
            }
        }
    }

    pub fn hangup_call(&self) {
        if let Ok(mut g) = self.shared.lock() {
            let target_fid = match &g.call_state {
                CallState::OutgoingRing { friend_id }
                | CallState::IncomingRing { friend_id, .. }
                | CallState::Active { friend_id, .. } => Some(friend_id.clone()),
                CallState::Idle => None,
            };
            if let Some(fid) = target_fid {
                send_to_friend_inner(&mut g, &fid, &SpeakePacket::CallHangup);
            }
            if g.persist.voice_cfg.call_sounds && matches!(g.call_state, CallState::Active { .. }) {
                let sr = g.persist.voice_cfg.quality.sample_rate();
                push_chime(&mut g.playback_queue, sr, 440.0, 329.63);
            }
            g.call_state = CallState::Idle;
            g.remote_speaking = false;
            g.remote_level_db = -60.0;
        }
    }
}

impl Drop for SpeakeService {
    fn drop(&mut self) {
        self.hangup_call();
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn push_chime(queue: &mut VecDeque<PlaybackFrame>, sample_rate: u32, freq_a: f32, freq_b: f32) {
    let n = (sample_rate / 12) as usize; // ~83ms per tone
    for (idx, freq) in [freq_a, freq_b].iter().enumerate() {
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            let env = ((i as f32 / n as f32) * std::f32::consts::PI).sin();
            let phase = 2.0 * std::f32::consts::PI * *freq * (i as f32 / sample_rate as f32);
            samples.push((phase.sin() * env * 3600.0) as i16);
        }
        let _ = idx;
        queue.push_back(PlaybackFrame {
            sample_rate,
            samples,
            chime: true,
        });
    }
}

// ============================================================================
// UDP P2P Networking Loop
// ============================================================================

fn upsert_incoming_friend(
    g: &mut SpeakeShared,
    src_addr: &str,
    peer_name: &str,
    via_relay_tag: Option<&str>,
    ping_ms: Option<u32>,
) -> String {
    if let Some(tag) = via_relay_tag {
        if let Some(f) = g
            .persist
            .friends
            .iter_mut()
            .find(|f| f.tag.as_deref().map(|t| t.eq_ignore_ascii_case(tag)).unwrap_or(false))
        {
            f.online = true;
            f.via_relay = true;
            f.last_seen = Some(Instant::now());
            if ping_ms.is_some() {
                f.ping_ms = ping_ms;
            }
            return f.id.clone();
        }
    }
    if let Some(f) = g.persist.friends.iter_mut().find(|f| !f.address.is_empty() && f.address == src_addr) {
        f.online = true;
        f.via_relay = false;
        f.last_seen = Some(Instant::now());
        if ping_ms.is_some() {
            f.ping_ms = ping_ms;
        }
        return f.id.clone();
    }
    let id = format!(
        "f_{}",
        unix_ms_now().saturating_add(g.persist.friends.len() as u64 + 1)
    );
    let display = if peer_name.trim().is_empty() {
        via_relay_tag.unwrap_or(src_addr).to_string()
    } else {
        peer_name.trim().to_string()
    };
    let addr_val = if via_relay_tag.is_some() {
        String::new()
    } else {
        src_addr.to_string()
    };
    g.persist.friends.push(SpeakeFriend {
        id: id.clone(),
        name: display,
        address: addr_val,
        tag: via_relay_tag.map(|s| s.to_string()),
        volume_pct: 100.0,
        messages: Vec::new(),
        unread: 0,
        online: true,
        via_relay: via_relay_tag.is_some(),
        ping_ms,
        last_seen: Some(Instant::now()),
    });
    let _ = g.persist.save();
    id
}

fn pick_best_peer_addr(my_public: Option<&str>, peer_public: &str, peer_lan: &str) -> String {
    let same_nat_ip = my_public
        .and_then(|mp| mp.split_once(':').map(|(ip, _)| ip))
        .zip(peer_public.split_once(':').map(|(ip, _)| ip))
        .map(|(a, b)| a == b)
        .unwrap_or(false);
    if same_nat_ip && !peer_lan.trim().is_empty() {
        peer_lan.to_string()
    } else if !peer_public.trim().is_empty() {
        peer_public.to_string()
    } else {
        peer_lan.to_string()
    }
}

fn handle_peer_packet(
    g: &mut SpeakeShared,
    src: SocketAddr,
    pkt: SpeakePacket,
    via_relay_tag: Option<&str>,
    should_wake: &mut bool,
) {
    let src_str = src.to_string();
    match pkt {
        SpeakePacket::Ping { ts_ms, name } => {
            let fid = upsert_incoming_friend(g, &src_str, &name, via_relay_tag, None);
            let pong = SpeakePacket::Pong {
                ts_ms,
                name: g.persist.display_name.clone(),
            };
            send_to_friend_inner(g, &fid, &pong);
        }
        SpeakePacket::Pong { ts_ms, name } => {
            let rtt = unix_ms_now().saturating_sub(ts_ms).min(9999) as u32;
            upsert_incoming_friend(g, &src_str, &name, via_relay_tag, Some(rtt));
        }
        SpeakePacket::Chat { msg_id, name, text } => {
            let fid = upsert_incoming_friend(g, &src_str, &name, via_relay_tag, None);
            if let Some(f) = g.persist.friends.iter_mut().find(|f| f.id == fid) {
                let duplicate = f
                    .messages
                    .iter()
                    .rev()
                    .take(12)
                    .any(|m| !m.outgoing && m.id == msg_id && m.text == text);
                if !duplicate {
                    f.messages.push(ChatMessage {
                        id: msg_id,
                        outgoing: false,
                        sender: f.name.clone(),
                        text,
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
            let _ = g.persist.save();
            send_to_friend_inner(g, &fid, &SpeakePacket::ChatAck { msg_id });
            *should_wake = true;
        }
        SpeakePacket::ChatAck { msg_id } => {
            let matched = if let Some(tag) = via_relay_tag {
                g.persist
                    .friends
                    .iter_mut()
                    .find(|f| f.tag.as_deref().map(|t| t.eq_ignore_ascii_case(tag)).unwrap_or(false))
            } else {
                g.persist.friends.iter_mut().find(|f| f.address == src_str)
            };
            if let Some(f) = matched {
                for m in f.messages.iter_mut().rev().take(16) {
                    if m.outgoing && m.id == msg_id {
                        m.delivered = true;
                        break;
                    }
                }
                let _ = g.persist.save();
            }
            *should_wake = true;
        }
        SpeakePacket::CallRing { name } => {
            let fid = upsert_incoming_friend(g, &src_str, &name, via_relay_tag, None);
            let (fname, faddr) = g
                .persist
                .friends
                .iter()
                .find(|f| f.id == fid)
                .map(|f| (f.name.clone(), f.address.clone()))
                .unwrap_or((name, src_str));
            if matches!(g.call_state, CallState::Idle) {
                g.call_state = CallState::IncomingRing {
                    friend_id: fid,
                    friend_name: fname,
                    addr: if faddr.is_empty() {
                        via_relay_tag.unwrap_or_default().to_string()
                    } else {
                        faddr
                    },
                };
                *should_wake = true;
            }
        }
        SpeakePacket::CallAccept { name } => {
            let fid = upsert_incoming_friend(g, &src_str, &name, via_relay_tag, None);
            let peer_addr = g
                .persist
                .friends
                .iter()
                .find(|f| f.id == fid)
                .map(|f| f.address.clone())
                .unwrap_or_default();
            if let CallState::OutgoingRing { friend_id } = &g.call_state {
                if *friend_id == fid {
                    g.playback_queue.clear();
                    if g.persist.voice_cfg.call_sounds {
                        let sr = g.persist.voice_cfg.quality.sample_rate();
                        push_chime(&mut g.playback_queue, sr, 523.25, 659.25);
                    }
                    g.call_state = CallState::Active {
                        friend_id: fid,
                        friend_name: name,
                        addr: if peer_addr.is_empty() { src_str } else { peer_addr },
                        started_at: Instant::now(),
                    };
                    *should_wake = true;
                }
            }
        }
        SpeakePacket::CallHangup => {
            let matching = match &g.call_state {
                CallState::Active { friend_id, .. }
                | CallState::IncomingRing { friend_id, .. }
                | CallState::OutgoingRing { friend_id } => g.persist.friends.iter().any(|f| {
                    &f.id == friend_id
                        && (via_relay_tag
                            .map(|t| f.tag.as_deref().map(|ft| ft.eq_ignore_ascii_case(t)).unwrap_or(false))
                            .unwrap_or_else(|| f.address == src_str))
                }),
                CallState::Idle => false,
            };
            if matching {
                g.call_state = CallState::Idle;
                g.remote_speaking = false;
                g.remote_level_db = -60.0;
                *should_wake = true;
            }
        }
        SpeakePacket::VoiceFrame {
            seq: _,
            sample_rate_khz,
            sample_count,
            adpcm,
        } => {
            if let CallState::Active { friend_id, .. } = &g.call_state {
                let valid_sender = g.persist.friends.iter().any(|f| {
                    &f.id == friend_id
                        && (via_relay_tag
                            .map(|t| f.tag.as_deref().map(|ft| ft.eq_ignore_ascii_case(t)).unwrap_or(false))
                            .unwrap_or_else(|| f.address == src_str))
                });
                if valid_sender && g.playback_queue.len() < 48 {
                    let sr = (sample_rate_khz as u32 * 1000).clamp(8_000, 48_000);
                    let samples = decode_adpcm(&adpcm, sample_count as usize);
                    if !samples.is_empty() {
                        g.playback_queue.push_back(PlaybackFrame {
                            sample_rate: sr,
                            samples,
                            chime: false,
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

fn run_network_loop(
    sock: UdpSocket,
    shared: Arc<Mutex<SpeakeShared>>,
    stop_flag: Arc<AtomicBool>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let mut recv_buf = [0u8; 4096];
    let mut last_ping_sweep = Instant::now() - Duration::from_secs(5);
    let mut last_stun_sweep = Instant::now() - Duration::from_secs(30);
    let mut last_srv_reg = Instant::now() - Duration::from_secs(10);

    while !stop_flag.load(Ordering::Relaxed) {
        // 0. STUN NAT discovery (every 25s or when requested)
        let need_stun = shared
            .lock()
            .ok()
            .map(|g| {
                !g.stun_endpoints.is_empty()
                    && (g.stun_refresh_requested || last_stun_sweep.elapsed() >= Duration::from_secs(25))
            })
            .unwrap_or(false);
        if need_stun {
            last_stun_sweep = Instant::now();
            let endpoints = if let Ok(mut g) = shared.lock() {
                g.stun_refresh_requested = false;
                g.stun_endpoints.clone()
            } else {
                Vec::new()
            };
            let ts = unix_ms_now().to_le_bytes();
            let mut tx = [0u8; 12];
            tx[0..8].copy_from_slice(&ts);
            tx[8..12].copy_from_slice(b"GGSP");
            let req = build_stun_binding_request(tx);
            for sa in endpoints {
                let _ = sock.send_to(&req, sa);
            }
        }

        // 0b. Signaling / Relay Server registration (every 4s when configured)
        if last_srv_reg.elapsed() >= Duration::from_secs(4) {
            last_srv_reg = Instant::now();
            let reg_info = if let Ok(mut g) = shared.lock() {
                if let Some(la) = g.server_last_ack {
                    if la.elapsed() > Duration::from_secs(12) {
                        g.server_online = false;
                        g.server_ping_ms = None;
                    }
                }
                g.server_resolved_addr.map(|srv_sa| {
                    let pkt = encode_packet(&SpeakePacket::ServerRegister {
                        tag: g.persist.user_tag.clone(),
                        name: g.persist.display_name.clone(),
                        lan_addr: format!("{}:{}", g.local_ip, g.bound_port),
                        ts_ms: unix_ms_now(),
                    });
                    (srv_sa, pkt)
                })
            } else {
                None
            };
            if let Some((srv_sa, pkt)) = reg_info {
                let _ = sock.send_to(&pkt, srv_sa);
            }
        }

        // 1. Periodic Friend Ping, Offline Sweep & Automatic Relay Failover (every 3s)
        if last_ping_sweep.elapsed() >= Duration::from_secs(3) {
            last_ping_sweep = Instant::now();
            if let Ok(mut g) = shared.lock() {
                let my_name = g.persist.display_name.clone();
                let my_tag = g.persist.user_tag.clone();
                let srv_sa_opt = if g.server_online {
                    g.server_resolved_addr
                } else {
                    None
                };
                let ts_ms = unix_ms_now();
                let ping_pkt = SpeakePacket::Ping {
                    ts_ms,
                    name: my_name,
                };
                let fids: Vec<String> = g.persist.friends.iter().map(|f| f.id.clone()).collect();
                for fid in fids {
                    let (offline_or_empty, tag_opt, sa_opt, should_relay) = {
                        let Some(f) = g.persist.friends.iter_mut().find(|f| f.id == fid) else {
                            continue;
                        };
                        if let Some(ls) = f.last_seen {
                            if ls.elapsed() > Duration::from_secs(10) {
                                f.online = false;
                                f.ping_ms = None;
                                // If direct P2P timed out and friend has tag + server online, enable relay failover
                                if f.tag.is_some() && srv_sa_opt.is_some() {
                                    f.via_relay = true;
                                }
                            }
                        }
                        let off = !f.online || f.address.is_empty();
                        (off, f.tag.clone(), f.address.parse::<SocketAddr>().ok(), f.via_relay)
                    };
                    if offline_or_empty {
                        if let (Some(target_tag), Some(srv_sa)) = (tag_opt, srv_sa_opt) {
                            let res = encode_packet(&SpeakePacket::ServerResolve {
                                requester_tag: my_tag.clone(),
                                target_tag,
                            });
                            g.outgoing_udp.push_back((srv_sa, res));
                        }
                    }
                    if let Some(sa) = sa_opt {
                        g.outgoing_udp.push_back((sa, encode_packet(&ping_pkt)));
                    }
                    if should_relay {
                        send_to_friend_inner(&mut g, &fid, &ping_pkt);
                    }
                }
            }
        }

        // 2. Drain queued outgoing UDP packets
        loop {
            let next_pkt = shared.lock().ok().and_then(|mut g| g.outgoing_udp.pop_front());
            let Some((sa, bytes)) = next_pkt else {
                break;
            };
            if sock.send_to(&bytes, sa).is_ok() {
                if let Ok(mut g) = shared.lock() {
                    g.packets_sent = g.packets_sent.saturating_add(1);
                }
            }
        }

        // 3. Receive incoming UDP packets (20ms read timeout)
        if let Ok((n, src)) = sock.recv_from(&mut recv_buf) {
            let slice = &recv_buf[..n];
            // Check STUN binding response first
            if let Some(ext_addr) = parse_stun_binding_response(slice) {
                if let Ok(mut g) = shared.lock() {
                    g.public_address = Some(ext_addr.to_string());
                    g.stun_status = "NAT Atravessável (STUN OK)".into();
                }
                (wake)();
                continue;
            }

            let Some(pkt) = decode_packet(slice) else {
                continue;
            };
            let mut should_wake = false;

            if let Ok(mut g) = shared.lock() {
                g.packets_recv = g.packets_recv.saturating_add(1);
                match pkt {
                    SpeakePacket::ServerRegisterAck { public_addr, ts_ms } => {
                        let rtt = unix_ms_now().saturating_sub(ts_ms).min(9999) as u32;
                        g.server_online = true;
                        g.server_ping_ms = Some(rtt);
                        g.server_last_ack = Some(Instant::now());
                        if !public_addr.trim().is_empty() && g.public_address.is_none() {
                            g.public_address = Some(public_addr);
                            g.stun_status = "IP Público via Servidor Speake".into();
                        }
                        should_wake = true;
                    }
                    SpeakePacket::ServerPeerInfo {
                        target_tag,
                        name,
                        public_addr,
                        lan_addr,
                    } => {
                        let best = pick_best_peer_addr(
                            g.public_address.as_deref(),
                            &public_addr,
                            &lan_addr,
                        );
                        let ping_pkt = encode_packet(&SpeakePacket::Ping {
                            ts_ms: unix_ms_now(),
                            name: g.persist.display_name.clone(),
                        });
                        if let Some(f) = g.persist.friends.iter_mut().find(|f| {
                            f.tag
                                .as_deref()
                                .map(|t| t.eq_ignore_ascii_case(&target_tag))
                                .unwrap_or(false)
                        }) {
                            if !best.is_empty() {
                                f.address = best.clone();
                            }
                            if f.name.is_empty() && !name.is_empty() {
                                f.name = name;
                            }
                            let _ = g.persist.save();
                        }
                        if let Ok(sa) = best.parse::<SocketAddr>() {
                            // 3-packet UDP hole-punch burst
                            for _ in 0..3 {
                                g.outgoing_udp.push_back((sa, ping_pkt.clone()));
                            }
                        }
                    }
                    SpeakePacket::ServerPunchNotify {
                        from_tag,
                        from_name,
                        public_addr,
                        lan_addr,
                    } => {
                        let best = pick_best_peer_addr(
                            g.public_address.as_deref(),
                            &public_addr,
                            &lan_addr,
                        );
                        if !best.is_empty() {
                            if let Some(f) = g.persist.friends.iter_mut().find(|f| {
                                f.tag
                                    .as_deref()
                                    .map(|t| t.eq_ignore_ascii_case(&from_tag))
                                    .unwrap_or(false)
                            }) {
                                f.address = best.clone();
                            } else {
                                let new_id = format!(
                                    "f_{}",
                                    unix_ms_now().saturating_add(g.persist.friends.len() as u64 + 1)
                                );
                                g.persist.friends.push(SpeakeFriend {
                                    id: new_id,
                                    name: if from_name.is_empty() {
                                        from_tag.clone()
                                    } else {
                                        from_name
                                    },
                                    address: best.clone(),
                                    tag: Some(from_tag),
                                    volume_pct: 100.0,
                                    messages: Vec::new(),
                                    unread: 0,
                                    online: false,
                                    via_relay: false,
                                    ping_ms: None,
                                    last_seen: None,
                                });
                            }
                            let _ = g.persist.save();
                            if let Ok(sa) = best.parse::<SocketAddr>() {
                                let ping_pkt = encode_packet(&SpeakePacket::Ping {
                                    ts_ms: unix_ms_now(),
                                    name: g.persist.display_name.clone(),
                                });
                                for _ in 0..3 {
                                    g.outgoing_udp.push_back((sa, ping_pkt.clone()));
                                }
                            }
                        }
                    }
                    SpeakePacket::ServerRelayRecv { from_tag, payload } => {
                        if let Some(inner) = decode_packet(&payload) {
                            handle_peer_packet(&mut g, src, inner, Some(&from_tag), &mut should_wake);
                        }
                    }
                    other => {
                        handle_peer_packet(&mut g, src, other, None, &mut should_wake);
                    }
                }
            }
            if should_wake {
                (wake)();
            }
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
    let mut dsp = VoiceDspProcessor::new();

    struct OpenCapture {
        hwi: *mut c_void,
        ev: *mut c_void,
        dev_id: Option<u32>,
        sample_rate: u32,
        headers: Vec<Box<WaveHdr>>,
        buffers: Vec<Vec<i16>>,
    }

    impl OpenCapture {
        unsafe fn close(mut self, m: &win_audio::WinmmApi) {
            let _ = (m.wave_in_reset)(self.hwi);
            for hdr in &mut self.headers {
                if (hdr.dw_flags & win_audio::WHDR_PREPARED) != 0 {
                    let _ = (m.wave_in_unprepare)(
                        self.hwi,
                        hdr.as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    );
                }
            }
            let _ = (m.wave_in_close)(self.hwi);
            let _ = CloseHandle(self.ev);
        }
    }

    let mut open_cap: Option<OpenCapture> = None;

    while !stop_flag.load(Ordering::Relaxed) {
        let (need_capture, cfg, is_active_call, mic_test, remote_rms) =
            if let Ok(g) = shared.lock() {
                let active = matches!(g.call_state, CallState::Active { .. });
                let need = active || g.mic_test_active || g.meter_active;
                (
                    need,
                    g.persist.voice_cfg.clone(),
                    active,
                    g.mic_test_active,
                    g.remote_rms,
                )
            } else {
                (false, VoiceConfig::default(), false, false, 0.0)
            };

        if !need_capture {
            if let Some(cap) = open_cap.take() {
                unsafe { cap.close(m) };
                dsp.reset();
            }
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
            if cap.dev_id != desired_dev || cap.sample_rate != desired_sr {
                if let Some(old) = open_cap.take() {
                    unsafe { old.close(m) };
                }
                dsp.reset();
            }
        }

        if open_cap.is_none() {
            unsafe {
                let ev = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
                if ev.is_null() {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                let wfx = win_audio::pcm_format(desired_sr);
                let mut hwi: *mut c_void = std::ptr::null_mut();
                let dev_arg = desired_dev.map(|d| d as usize).unwrap_or(win_audio::WAVE_MAPPER);
                let rc = (m.wave_in_open)(
                    &mut hwi,
                    dev_arg,
                    &wfx,
                    ev as usize,
                    0,
                    win_audio::CALLBACK_EVENT,
                );
                if rc != 0 || hwi.is_null() {
                    let _ = CloseHandle(ev);
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }

                let frame_samples = (desired_sr / 50) as usize; // 20ms mono PCM
                let mut buffers = Vec::with_capacity(4);
                let mut headers = Vec::with_capacity(4);
                for _ in 0..4 {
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
                    let _ = (m.wave_in_prepare)(
                        hwi,
                        hdr.as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    );
                    let _ = (m.wave_in_add)(
                        hwi,
                        hdr.as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    );
                    buffers.push(buf);
                    headers.push(hdr);
                }
                let _ = (m.wave_in_start)(hwi);
                open_cap = Some(OpenCapture {
                    hwi,
                    ev,
                    dev_id: desired_dev,
                    sample_rate: desired_sr,
                    headers,
                    buffers,
                });
            }
        }

        if let Some(ref mut cap) = open_cap {
            unsafe {
                WaitForSingleObject(cap.ev, 25);
                let ptt_down = cfg.input_mode == VoiceInputMode::PushToTalk
                    && win_audio::is_ptt_key_down(cfg.ptt_key);

                for i in 0..cap.headers.len() {
                    if (cap.headers[i].dw_flags & win_audio::WHDR_DONE) != 0 {
                        let rec_samples =
                            ((cap.headers[i].dw_bytes_recorded as usize) / 2).min(cap.buffers[i].len());
                        if rec_samples > 0 {
                            let mut frame = cap.buffers[i][..rec_samples].to_vec();
                            let stats =
                                dsp.process_frame(&mut frame, &cfg, remote_rms, ptt_down);

                            if let Ok(mut g) = shared.lock() {
                                g.local_mic_db = stats.level_db;
                                g.noise_floor_db = stats.noise_floor_db;
                                g.gate_open = stats.gate_open;
                                g.local_speaking = stats.transmitting && stats.gate_open;

                                if mic_test && g.playback_queue.len() < 16 {
                                    g.playback_queue.push_back(PlaybackFrame {
                                        sample_rate: cap.sample_rate,
                                        samples: frame.clone(),
                                        chime: false,
                                    });
                                }

                                if is_active_call && stats.transmitting {
                                    if let CallState::Active { friend_id, .. } = g.call_state.clone()
                                    {
                                        let seq = g.voice_seq;
                                        g.voice_seq = g.voice_seq.wrapping_add(1);
                                        let adpcm = encode_adpcm(&frame);
                                        let vpkt = SpeakePacket::VoiceFrame {
                                            seq,
                                            sample_rate_khz: (cap.sample_rate / 1000) as u8,
                                            sample_count: frame.len() as u16,
                                            adpcm,
                                        };
                                        send_to_friend_inner(&mut g, &friend_id, &vpkt);
                                    }
                                }
                            }
                        }

                        cap.headers[i].dw_bytes_recorded = 0;
                        let _ = (m.wave_in_add)(
                            cap.hwi,
                            cap.headers[i].as_mut(),
                            std::mem::size_of::<WaveHdr>() as u32,
                        );
                    }
                }
            }
        }
    }

    if let Some(cap) = open_cap.take() {
        unsafe { cap.close(m) };
    }
}

#[cfg(windows)]
fn run_playback_loop(shared: Arc<Mutex<SpeakeShared>>, stop_flag: Arc<AtomicBool>) {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    let Some(m) = win_audio::api() else {
        return;
    };

    struct OpenPlayback {
        hwo: *mut c_void,
        ev: *mut c_void,
        dev_id: Option<u32>,
        sample_rate: u32,
        headers: Vec<Box<WaveHdr>>,
        buffers: Vec<Vec<i16>>,
    }

    impl OpenPlayback {
        unsafe fn close(mut self, m: &win_audio::WinmmApi) {
            let _ = (m.wave_out_reset)(self.hwo);
            for hdr in &mut self.headers {
                if (hdr.dw_flags & win_audio::WHDR_PREPARED) != 0 {
                    let _ = (m.wave_out_unprepare)(
                        self.hwo,
                        hdr.as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    );
                }
            }
            let _ = (m.wave_out_close)(self.hwo);
            let _ = CloseHandle(self.ev);
        }
    }

    let mut open_out: Option<OpenPlayback> = None;
    let mut jitter_primed = false;
    let mut last_frame_at = Instant::now() - Duration::from_secs(1);

    while !stop_flag.load(Ordering::Relaxed) {
        let (cfg, friend_vol, queue_len, active_or_test) = if let Ok(g) = shared.lock() {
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
            let active = matches!(g.call_state, CallState::Active { .. }) || g.mic_test_active;
            (
                g.persist.voice_cfg.clone(),
                friend_vol,
                g.playback_queue.len(),
                active || !g.playback_queue.is_empty(),
            )
        } else {
            (VoiceConfig::default(), 1.0, 0, false)
        };

        if !active_or_test {
            if let Some(out) = open_out.take() {
                unsafe { out.close(m) };
            }
            jitter_primed = false;
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }

        if last_frame_at.elapsed() > Duration::from_millis(160) {
            jitter_primed = false;
        }
        let target_jitter_frames = (cfg.jitter_buffer_ms / 20).clamp(1, 6) as usize;
        if !jitter_primed && queue_len > 0 && queue_len < target_jitter_frames {
            // Wait up to jitter_buffer_ms before draining first talkspurt frame unless queue holds a chime
            let has_chime = shared
                .lock()
                .ok()
                .and_then(|g| g.playback_queue.front().map(|f| f.chime))
                .unwrap_or(false);
            if !has_chime {
                std::thread::sleep(Duration::from_millis(12));
                continue;
            }
        }
        if queue_len > 0 {
            jitter_primed = true;
        }

        let pop_frame = shared
            .lock()
            .ok()
            .and_then(|mut g| g.playback_queue.pop_front());
        let Some(frame) = pop_frame else {
            if let Some(ref out) = open_out {
                unsafe { WaitForSingleObject(out.ev, 16) };
            } else {
                std::thread::sleep(Duration::from_millis(16));
            }
            continue;
        };

        let desired_sr = frame.sample_rate.clamp(8_000, 48_000);
        let desired_dev = cfg.output_device_id;
        if let Some(ref out) = open_out {
            if out.dev_id != desired_dev || out.sample_rate != desired_sr {
                if let Some(old) = open_out.take() {
                    unsafe { old.close(m) };
                }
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
                let dev_arg = desired_dev.map(|d| d as usize).unwrap_or(win_audio::WAVE_MAPPER);
                let rc = (m.wave_out_open)(
                    &mut hwo,
                    dev_arg,
                    &wfx,
                    ev as usize,
                    0,
                    win_audio::CALLBACK_EVENT,
                );
                if rc != 0 || hwo.is_null() {
                    let _ = CloseHandle(ev);
                    std::thread::sleep(Duration::from_millis(150));
                    continue;
                }
                let max_samples = (48_000 / 50) * 2;
                let mut buffers = Vec::with_capacity(6);
                let mut headers = Vec::with_capacity(6);
                for _ in 0..6 {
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
                    hwo,
                    ev,
                    dev_id: desired_dev,
                    sample_rate: desired_sr,
                    headers,
                    buffers,
                });
            }
        }

        if let Some(ref mut out) = open_out {
            unsafe {
                // Find a finished/unused ring slot
                let mut slot = None;
                for attempt in 0..4 {
                    for idx in 0..out.headers.len() {
                        let fl = out.headers[idx].dw_flags;
                        if (fl & win_audio::WHDR_PREPARED) == 0 || (fl & win_audio::WHDR_DONE) != 0
                        {
                            slot = Some(idx);
                            break;
                        }
                    }
                    if slot.is_some() || attempt == 3 {
                        break;
                    }
                    WaitForSingleObject(out.ev, 15);
                }
                let Some(idx) = slot else {
                    continue;
                };

                if (out.headers[idx].dw_flags & win_audio::WHDR_PREPARED) != 0 {
                    let _ = (m.wave_out_unprepare)(
                        out.hwo,
                        out.headers[idx].as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    );
                }

                let gain = if frame.chime {
                    1.0
                } else if cfg.deafened {
                    0.0
                } else {
                    ((cfg.output_volume_pct / 100.0) * friend_vol).clamp(0.0, 2.5)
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

                if !frame.chime {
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
                ) == 0
                {
                    let _ = (m.wave_out_write)(
                        out.hwo,
                        out.headers[idx].as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    );
                }
            }
        }
    }

    if let Some(out) = open_out.take() {
        unsafe { out.close(m) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adpcm_round_trip_preserves_sine_wave() {
        let mut src = Vec::with_capacity(480);
        for i in 0..480 {
            let phase = 2.0 * std::f32::consts::PI * 440.0 * (i as f32 / 24_000.0);
            src.push((phase.sin() * 14_000.0) as i16);
        }
        let enc = encode_adpcm(&src);
        assert!(enc.len() < src.len()); // ~4x smaller than PCM16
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
            vad_threshold_db: -60.0, // Keep gate open so we measure suppressor gain directly
            ..Default::default()
        };

        // Feed steady low-level fan hum frames so noise floor converges and attenuates
        let mut last_stats = None;
        let mut last_rms = 0.0_f32;
        for _ in 0..35 {
            let mut buf: Vec<i16> = (0..480)
                .map(|i| ((i as f32 * 0.17).sin() * 420.0) as i16)
                .collect();
            last_stats = Some(dsp.process_frame(&mut buf, &cfg, 0.0, false));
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
            frame.fill(8000); // Pure DC offset
            dsp.process_frame(&mut frame, &cfg, 0.0, false);
        }
        let max_residual = frame.iter().map(|x| x.abs()).max().unwrap_or(0);
        assert!(max_residual < 400, "Expected HPF to settle DC offset near 0, got {max_residual}");
    }

    #[test]
    fn speake_packet_round_trip_chat_and_voice() {
        let chat = SpeakePacket::Chat {
            msg_id: 99_123,
            name: "Bruno".into(),
            text: "Bora CS2!".into(),
        };
        let bytes = encode_packet(&chat);
        assert_eq!(decode_packet(&bytes), Some(chat));

        let voice = SpeakePacket::VoiceFrame {
            seq: 42,
            sample_rate_khz: 24,
            sample_count: 480,
            adpcm: vec![1, 2, 3, 4, 5],
        };
        let vbytes = encode_packet(&voice);
        assert_eq!(decode_packet(&vbytes), Some(voice));
    }

    #[test]
    fn winmm_struct_sizes_match_win32() {
        assert_eq!(std::mem::size_of::<WaveFormatEx>(), 18);
        assert_eq!(std::mem::size_of::<WaveInCapsW>(), 80);
        assert_eq!(std::mem::size_of::<WaveOutCapsW>(), 84);
        assert_eq!(std::mem::size_of::<WaveHdr>(), 48);
    }

    #[test]
    fn stun_xor_mapped_address_parses_ipv4_and_port() {
        let req = build_stun_binding_request(*b"123456789012");
        assert_eq!(&req[0..2], &[0x00, 0x01]);
        assert_eq!(&req[4..8], &[0x21, 0x12, 0xA4, 0x42]);

        // Synthetic STUN Binding Success Response with XOR-MAPPED-ADDRESS (203.0.113.45:51234)
        let mut resp = Vec::new();
        resp.extend_from_slice(&[0x01, 0x01]); // Binding Response
        resp.extend_from_slice(&12u16.to_be_bytes()); // Body length = 12 bytes
        resp.extend_from_slice(&[0x21, 0x12, 0xA4, 0x42]); // Cookie
        resp.extend_from_slice(b"123456789012"); // Tx ID
        resp.extend_from_slice(&0x0020u16.to_be_bytes()); // XOR-MAPPED-ADDRESS
        resp.extend_from_slice(&8u16.to_be_bytes()); // Attr len = 8
        resp.push(0x00);
        resp.push(0x01); // IPv4
        let xport = 51234u16 ^ 0x2112;
        resp.extend_from_slice(&xport.to_be_bytes());
        resp.extend_from_slice(&[203 ^ 0x21, 0 ^ 0x12, 113 ^ 0xA4, 45 ^ 0x42]);

        let parsed = parse_stun_binding_response(&resp).expect("STUN parse");
        assert_eq!(parsed, "203.0.113.45:51234".parse::<SocketAddr>().unwrap());
    }

    #[test]
    fn speake_relay_and_signaling_packets_round_trip() {
        let reg = SpeakePacket::ServerRegister {
            tag: "Bruno#4821".into(),
            name: "Bruno".into(),
            lan_addr: "192.168.1.50:47890".into(),
            ts_ms: 123_456,
        };
        assert_eq!(decode_packet(&encode_packet(&reg)), Some(reg));

        let ack = SpeakePacket::ServerRegisterAck {
            public_addr: "200.1.2.3:51234".into(),
            ts_ms: 123_456,
        };
        assert_eq!(decode_packet(&encode_packet(&ack)), Some(ack));

        let res = SpeakePacket::ServerResolve {
            requester_tag: "Bruno#4821".into(),
            target_tag: "Gabriel#7392".into(),
        };
        assert_eq!(decode_packet(&encode_packet(&res)), Some(res));

        let peer = SpeakePacket::ServerPeerInfo {
            target_tag: "Gabriel#7392".into(),
            name: "Gabriel".into(),
            public_addr: "189.2.3.4:47890".into(),
            lan_addr: "192.168.0.12:47890".into(),
        };
        assert_eq!(decode_packet(&encode_packet(&peer)), Some(peer));

        let relay = SpeakePacket::ServerRelaySend {
            from_tag: "Bruno#4821".into(),
            target_tag: "Gabriel#7392".into(),
            payload: vec![1, 2, 3, 4],
        };
        assert_eq!(decode_packet(&encode_packet(&relay)), Some(relay));
    }

    #[test]
    fn parse_invite_code_and_discord_tag() {
        let (n1, t1, a1) =
            parse_friend_input("", "speake://Gabriel#7392@200.10.20.30:51234").unwrap();
        assert_eq!(n1, "Gabriel");
        assert_eq!(t1.as_deref(), Some("Gabriel#7392"));
        assert_eq!(a1, "200.10.20.30:51234");

        let (n2, t2, a2) = parse_friend_input("", "Lucas#1024").unwrap();
        assert_eq!(n2, "Lucas");
        assert_eq!(t2.as_deref(), Some("Lucas#1024"));
        assert_eq!(a2, "");

        let (n3, t3, a3) = parse_friend_input("Leo", "192.168.1.90").unwrap();
        assert_eq!(n3, "Leo");
        assert_eq!(t3, None);
        assert_eq!(a3, "192.168.1.90:47890");
    }
}
