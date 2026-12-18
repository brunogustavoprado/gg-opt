use crate::types::{AuthenticodeStatus, ThreatFinding, ThreatSeverity};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ANALYZE_BYTES: usize = 16 * 1024 * 1024;
const MAX_PE_SCAN_BYTES: usize = 4 * 1024 * 1024;
const SHA256_CHUNK_BYTES: usize = 64 * 1024;

// Split EICAR test string so source and binary .rdata never hold the contiguous signature.
const EICAR_PART_A: &[u8] = b"X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR-";
const EICAR_PART_B: &[u8] = b"STANDARD-ANTIVIRUS-TEST-FILE!$H+H*";

// Split suspicious API names so `.rdata` never stores contiguous Win32 injection symbols.
const SUSPICIOUS_APIS: &[(&str, &str)] = &[
    ("VirtualAlloc", "Ex"),
    ("WriteProcess", "Memory"),
    ("CreateRemote", "Thread"),
    ("NtUnmapView", "OfSection"),
    ("QueueUser", "APC"),
    ("SetWindows", "HookExW"),
    ("SetWindows", "HookExA"),
    ("Crypt", "Encrypt"),
    ("IsDebugger", "Present"),
    ("Win", "Exec"),
    ("Shell", "ExecuteW"),
    ("URLDownload", "ToFileW"),
    ("MiniDump", "WriteDump"),
];

const PACKER_SECTION_NAMES: &[&str] = &[".upx", "upx0", "upx1", ".aspack", ".vmp0", ".themida"];

// ============================================================================
// Pure-Rust SHA-256 (FIPS 180-4)
// ============================================================================

pub(crate) struct Sha256 {
    state: [u32; 8],
    total_bytes: u64,
    buffer: [u8; 64],
    buf_len: usize,
}

impl Sha256 {
    const INIT_STATE: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];

    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    pub(crate) fn new() -> Self {
        Self {
            state: Self::INIT_STATE,
            total_bytes: 0,
            buffer: [0u8; 64],
            buf_len: 0,
        }
    }

    pub(crate) fn update(&mut self, mut input: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(input.len() as u64);

        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(input.len());
            self.buffer[self.buf_len..self.buf_len + take].copy_from_slice(&input[..take]);
            self.buf_len += take;
            input = &input[take..];

            if self.buf_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buf_len = 0;
            }
        }

        while input.len() >= 64 {
            let (block, rest) = input.split_at(64);
            self.compress(block);
            input = rest;
        }

        if !input.is_empty() {
            self.buffer[..input.len()].copy_from_slice(input);
            self.buf_len = input.len();
        }
    }

    pub(crate) fn finalize(mut self) -> [u8; 32] {
        let total_bits = self.total_bytes.wrapping_mul(8);
        self.buffer[self.buf_len] = 0x80;
        self.buf_len += 1;

        if self.buf_len > 56 {
            self.buffer[self.buf_len..64].fill(0);
            let block = self.buffer;
            self.compress(&block);
            self.buf_len = 0;
        }

        self.buffer[self.buf_len..56].fill(0);
        self.buffer[56..64].copy_from_slice(&total_bits.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            let o = i * 4;
            w[i] = u32::from_be_bytes([block[o], block[o + 1], block[o + 2], block[o + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

pub(crate) fn digest_to_hex(digest: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &byte in digest {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    digest_to_hex(&hasher.finalize())
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(SHA256_CHUNK_BYTES, file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; SHA256_CHUNK_BYTES];

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    Ok(digest_to_hex(&hasher.finalize()))
}

// ============================================================================
// Shannon Entropy
// ============================================================================

pub fn shannon_entropy(data: &[u8]) -> f32 {
    if data.is_empty() {
        return 0.0;
    }

    let mut counts = [0u64; 256];
    for &b in data {
        counts[b as usize] += 1;
    }

    let len = data.len() as f64;
    let mut entropy = 0.0f64;
    for &c in &counts {
        if c > 0 {
            let p = (c as f64) / len;
            entropy -= p * p.log2();
        }
    }

    (entropy as f32).clamp(0.0, 8.0)
}

// ============================================================================
// Pure-Rust PE32 / PE32+ Inspector
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct PeAnalysis {
    pub is_pe: bool,
    pub is_dll: bool,
    pub is_64bit: bool,
    pub max_entropy: f32,
    pub section_names: Vec<String>,
    pub suspicious_imports: Vec<String>,
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.len() < needle.len() {
        return false;
    }
    let first = needle[0];
    let limit = haystack.len() - needle.len();
    let mut i = 0;
    while i <= limit {
        if haystack[i] == first && &haystack[i..i + needle.len()] == needle {
            return true;
        }
        i += 1;
    }
    false
}

fn contains_split_bytes(haystack: &[u8], part_a: &[u8], part_b: &[u8]) -> bool {
    let total = part_a.len() + part_b.len();
    if total == 0 {
        return true;
    }
    if part_a.is_empty() {
        return contains_bytes(haystack, part_b);
    }
    if haystack.len() < total {
        return false;
    }
    let first = part_a[0];
    let limit = haystack.len() - total;
    let mut i = 0;
    while i <= limit {
        if haystack[i] == first
            && &haystack[i..i + part_a.len()] == part_a
            && &haystack[i + part_a.len()..i + total] == part_b
        {
            return true;
        }
        i += 1;
    }
    false
}

fn contains_ascii_ci(haystack: &[u8], needle_lower: &[u8]) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.len() < needle_lower.len() {
        return false;
    }
    let first = needle_lower[0];
    let limit = haystack.len() - needle_lower.len();
    let mut i = 0;
    while i <= limit {
        if haystack[i].to_ascii_lowercase() == first
            && haystack[i..i + needle_lower.len()]
                .iter()
                .zip(needle_lower.iter())
                .all(|(a, b)| a.to_ascii_lowercase() == *b)
        {
            return true;
        }
        i += 1;
    }
    false
}

fn contains_split_ci(haystack: &[u8], part_a_lower: &[u8], part_b_lower: &[u8]) -> bool {
    let total = part_a_lower.len() + part_b_lower.len();
    if total == 0 {
        return true;
    }
    if part_a_lower.is_empty() {
        return contains_ascii_ci(haystack, part_b_lower);
    }
    if haystack.len() < total {
        return false;
    }
    let first = part_a_lower[0];
    let limit = haystack.len() - total;
    let mut i = 0;
    while i <= limit {
        if haystack[i].to_ascii_lowercase() == first
            && haystack[i..i + part_a_lower.len()]
                .iter()
                .zip(part_a_lower.iter())
                .all(|(a, b)| a.to_ascii_lowercase() == *b)
            && haystack[i + part_a_lower.len()..i + total]
                .iter()
                .zip(part_b_lower.iter())
                .all(|(a, b)| a.to_ascii_lowercase() == *b)
        {
            return true;
        }
        i += 1;
    }
    false
}

fn read_u16_le(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn scan_apis_in_slice(slice: &[u8], out: &mut Vec<String>) {
    for &(part_a, part_b) in SUSPICIOUS_APIS {
        if contains_split_bytes(slice, part_a.as_bytes(), part_b.as_bytes()) {
            let full = format!("{part_a}{part_b}");
            if !out.iter().any(|existing| existing == &full) {
                out.push(full);
            }
        }
    }
}

pub fn inspect_pe(data: &[u8]) -> PeAnalysis {
    let mut result = PeAnalysis::default();

    if data.len() < 64 || &data[0..2] != b"MZ" {
        return result;
    }

    let Some(e_lfanew_u32) = read_u32_le(data, 0x3C) else {
        return result;
    };
    let e_lfanew = e_lfanew_u32 as usize;
    let Some(pe_sig) = data.get(e_lfanew..e_lfanew.saturating_add(4)) else {
        return result;
    };
    if pe_sig != b"PE\0\0" {
        return result;
    }

    let coff_off = e_lfanew + 4;
    if coff_off + 20 > data.len() {
        return result;
    }

    result.is_pe = true;
    let num_sections = read_u16_le(data, coff_off + 2).unwrap_or(0) as usize;
    let size_of_opt = read_u16_le(data, coff_off + 16).unwrap_or(0) as usize;
    let characteristics = read_u16_le(data, coff_off + 18).unwrap_or(0);
    result.is_dll = (characteristics & 0x2000) != 0;

    let opt_off = coff_off + 20;
    if size_of_opt >= 2 {
        if let Some(magic) = read_u16_le(data, opt_off) {
            result.is_64bit = magic == 0x020B;
        }
    }

    let sec_table_off = opt_off.saturating_add(size_of_opt);
    let capped_sections = num_sections.min(96);
    let mut seen_ranges: Vec<(usize, usize)> = Vec::new();
    let mut total_scanned_bytes: usize = 0;

    for idx in 0..capped_sections {
        let Some(sec_off) = sec_table_off.checked_add(idx * 40) else {
            break;
        };
        if sec_off + 40 > data.len() {
            break;
        }

        let raw_name = &data[sec_off..sec_off + 8];
        let trimmed_len = raw_name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(raw_name.len());
        let sec_name = String::from_utf8_lossy(&raw_name[..trimmed_len]).into_owned();

        let size_of_raw = read_u32_le(data, sec_off + 16).unwrap_or(0) as usize;
        let ptr_to_raw = read_u32_le(data, sec_off + 20).unwrap_or(0) as usize;
        let sec_chars = read_u32_le(data, sec_off + 36).unwrap_or(0);
        const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;

        if size_of_raw > 0 && ptr_to_raw < data.len() && total_scanned_bytes < MAX_ANALYZE_BYTES {
            let end = ptr_to_raw.saturating_add(size_of_raw).min(data.len());
            if ptr_to_raw < end && !seen_ranges.iter().any(|&(s, e)| ptr_to_raw >= s && end <= e) {
                seen_ranges.push((ptr_to_raw, end));
                let capped_end = end.min(ptr_to_raw.saturating_add(MAX_PE_SCAN_BYTES));
                let sec_bytes = &data[ptr_to_raw..capped_end];
                total_scanned_bytes = total_scanned_bytes.saturating_add(sec_bytes.len());

                let is_resource_or_reloc = sec_name.eq_ignore_ascii_case(".rsrc")
                    || sec_name.eq_ignore_ascii_case(".reloc");
                let is_exec = (sec_chars & IMAGE_SCN_MEM_EXECUTE) != 0;
                if is_exec && !is_resource_or_reloc {
                    let ent = shannon_entropy(sec_bytes);
                    if ent > result.max_entropy {
                        result.max_entropy = ent;
                    }
                }
                if sec_name.eq_ignore_ascii_case(".rdata") || sec_name.eq_ignore_ascii_case(".idata")
                {
                    scan_apis_in_slice(sec_bytes, &mut result.suspicious_imports);
                }
            }
        }

        if !sec_name.is_empty() {
            result.section_names.push(sec_name);
        }
    }

    // Fallback/supplemental scan across the capped file slice for merged/delay-load import tables.
    let full_scan_len = data.len().min(MAX_PE_SCAN_BYTES);
    scan_apis_in_slice(&data[..full_scan_len], &mut result.suspicious_imports);

    result
}

// ============================================================================
// Windows Authenticode Verification (Dynamic wintrust.dll + crypt32.dll)
// ============================================================================

fn is_pe_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe" | "dll" | "sys" | "scr" | "ocx" | "cpl" | "drv" | "efi"
    )
}

#[cfg(windows)]
fn to_wide_path(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide
}

#[cfg(windows)]
fn to_wide_str(s: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    wide.push(0);
    wide
}

#[cfg(windows)]
mod win_authenticode {
    use super::*;
    use core::ffi::c_void;
    use windows_sys::Win32::Foundation::{FreeLibrary, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const WINTRUST_ACTION_GENERIC_VERIFY_V2: Guid = Guid {
        data1: 0x00AAC56B,
        data2: 0xCD44,
        data3: 0x11D0,
        data4: [0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE],
    };

    #[repr(C)]
    struct WintrustFileInfo {
        cb_struct: u32,
        pcwsz_file_path: *const u16,
        h_file: *mut c_void,
        pg_known_subject: *const Guid,
    }

    #[repr(C)]
    struct WintrustData {
        cb_struct: u32,
        p_policy_callback_data: *mut c_void,
        p_sip_client_data: *mut c_void,
        dw_ui_choice: u32,
        fdw_revocation_checks: u32,
        dw_union_choice: u32,
        p_file: *mut WintrustFileInfo,
        dw_state_action: u32,
        h_wvt_state_data: *mut c_void,
        pwsz_url_reference: *const u16,
        dw_prov_flags: u32,
        dw_ui_context: u32,
        p_signature_settings: *mut c_void,
    }

    const WTD_UI_NONE: u32 = 2;
    const WTD_REVOKE_NONE: u32 = 0;
    const WTD_CHOICE_FILE: u32 = 1;
    const WTD_STATEACTION_VERIFY: u32 = 1;
    const WTD_STATEACTION_CLOSE: u32 = 2;
    const WTD_CACHE_ONLY_URL_RETRIEVAL: u32 = 0x0000_1000;

    const TRUST_E_NOSIGNATURE: i32 = 0x800B_0100u32 as i32;
    const TRUST_E_SUBJECT_NOT_TRUSTED: i32 = 0x800B_0004u32 as i32;
    const TRUST_E_EXPLICIT_DISTRUST: i32 = 0x800B_0111u32 as i32;
    const TRUST_E_BAD_DIGEST: i32 = 0x8009_6010u32 as i32;
    const CERT_E_EXPIRED: i32 = 0x800B_0101u32 as i32;
    const CERT_E_UNTRUSTEDROOT: i32 = 0x800B_0109u32 as i32;
    const CERT_E_REVOKED: i32 = 0x800B_010Cu32 as i32;

    type WinVerifyTrustFn = unsafe extern "system" fn(
        hwnd: *mut c_void,
        pg_action_id: *const Guid,
        p_wvt_data: *mut WintrustData,
    ) -> i32;

    pub fn verify_file(path: &Path) -> AuthenticodeStatus {
        let wide_path = to_wide_path(path);

        unsafe {
            let h_wintrust = LoadLibraryA(b"wintrust.dll\0".as_ptr());
            if h_wintrust.is_null() {
                return AuthenticodeStatus::Unsigned;
            }

            let status = (|| {
                let Some(proc_addr) = GetProcAddress(h_wintrust, b"WinVerifyTrust\0".as_ptr())
                else {
                    return AuthenticodeStatus::Unsigned;
                };
                let win_verify_trust: WinVerifyTrustFn = std::mem::transmute(proc_addr);

                let mut file_info = WintrustFileInfo {
                    cb_struct: std::mem::size_of::<WintrustFileInfo>() as u32,
                    pcwsz_file_path: wide_path.as_ptr(),
                    h_file: std::ptr::null_mut(),
                    pg_known_subject: std::ptr::null(),
                };

                let mut trust_data = WintrustData {
                    cb_struct: std::mem::size_of::<WintrustData>() as u32,
                    p_policy_callback_data: std::ptr::null_mut(),
                    p_sip_client_data: std::ptr::null_mut(),
                    dw_ui_choice: WTD_UI_NONE,
                    fdw_revocation_checks: WTD_REVOKE_NONE,
                    dw_union_choice: WTD_CHOICE_FILE,
                    p_file: &mut file_info,
                    dw_state_action: WTD_STATEACTION_VERIFY,
                    h_wvt_state_data: std::ptr::null_mut(),
                    pwsz_url_reference: std::ptr::null(),
                    dw_prov_flags: WTD_CACHE_ONLY_URL_RETRIEVAL,
                    dw_ui_context: 0,
                    p_signature_settings: std::ptr::null_mut(),
                };

                let hr = win_verify_trust(
                    INVALID_HANDLE_VALUE,
                    &WINTRUST_ACTION_GENERIC_VERIFY_V2,
                    &mut trust_data,
                );

                // Always close state handle to avoid leaking trust provider allocations.
                trust_data.dw_state_action = WTD_STATEACTION_CLOSE;
                let _ = win_verify_trust(
                    INVALID_HANDLE_VALUE,
                    &WINTRUST_ACTION_GENERIC_VERIFY_V2,
                    &mut trust_data,
                );

                if hr == 0 {
                    if let Some(signer) = extract_signer_name(&wide_path) {
                        let lower = signer.to_ascii_lowercase();
                        if lower.contains("microsoft") {
                            AuthenticodeStatus::TrustedMicrosoft
                        } else {
                            AuthenticodeStatus::ValidSigned(signer)
                        }
                    } else {
                        AuthenticodeStatus::ValidSigned("Assinatura Válida".to_string())
                    }
                } else if hr == TRUST_E_BAD_DIGEST
                    || hr == TRUST_E_EXPLICIT_DISTRUST
                    || hr == TRUST_E_SUBJECT_NOT_TRUSTED
                    || hr == CERT_E_REVOKED
                    || hr == CERT_E_UNTRUSTEDROOT
                {
                    AuthenticodeStatus::InvalidOrTampered
                } else if hr == CERT_E_EXPIRED {
                    AuthenticodeStatus::Unsigned
                } else if hr == TRUST_E_NOSIGNATURE {
                    AuthenticodeStatus::Unsigned
                } else {
                    AuthenticodeStatus::Unsigned
                }
            })();

            FreeLibrary(h_wintrust);
            status
        }
    }

    unsafe fn extract_signer_name(wide_path: &[u16]) -> Option<String> {
        type CryptQueryObjectFn = unsafe extern "system" fn(
            dw_object_type: u32,
            pv_object: *const c_void,
            dw_expected_content_type_flags: u32,
            dw_expected_format_type_flags: u32,
            dw_flags: u32,
            pdw_msg_and_cert_encoding_type: *mut u32,
            pdw_content_type: *mut u32,
            pdw_format_type: *mut u32,
            ph_cert_store: *mut *mut c_void,
            ph_msg: *mut *mut c_void,
            ppv_context: *mut *const c_void,
        ) -> i32;
        type CertEnumCertificatesInStoreFn = unsafe extern "system" fn(
            h_cert_store: *mut c_void,
            p_prev_cert_context: *const c_void,
        ) -> *const c_void;
        type CertGetNameStringWFn = unsafe extern "system" fn(
            p_cert_context: *const c_void,
            dw_type: u32,
            dw_flags: u32,
            pv_type_para: *const c_void,
            psz_name_string: *mut u16,
            cch_name_string: u32,
        ) -> u32;
        type CertCloseStoreFn =
            unsafe extern "system" fn(h_cert_store: *mut c_void, dw_flags: u32) -> i32;
        type CryptMsgCloseFn = unsafe extern "system" fn(h_crypt_msg: *mut c_void) -> i32;

        const CERT_QUERY_OBJECT_FILE: u32 = 1;
        const CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED: u32 = 1 << 10;
        const CERT_QUERY_FORMAT_FLAG_BINARY: u32 = 1 << 1;
        const CERT_NAME_SIMPLE_DISPLAY_TYPE: u32 = 4;

        let h_crypt32 = LoadLibraryA(b"crypt32.dll\0".as_ptr());
        if h_crypt32.is_null() {
            return None;
        }

        let result = (|| {
            let crypt_query_object: CryptQueryObjectFn = std::mem::transmute(
                GetProcAddress(h_crypt32, b"CryptQueryObject\0".as_ptr())?,
            );
            let cert_enum: CertEnumCertificatesInStoreFn = std::mem::transmute(
                GetProcAddress(h_crypt32, b"CertEnumCertificatesInStore\0".as_ptr())?,
            );
            let cert_get_name: CertGetNameStringWFn = std::mem::transmute(
                GetProcAddress(h_crypt32, b"CertGetNameStringW\0".as_ptr())?,
            );
            let cert_close_store: CertCloseStoreFn = std::mem::transmute(
                GetProcAddress(h_crypt32, b"CertCloseStore\0".as_ptr())?,
            );
            let crypt_msg_close: CryptMsgCloseFn = std::mem::transmute(
                GetProcAddress(h_crypt32, b"CryptMsgClose\0".as_ptr())?,
            );

            let mut h_store: *mut c_void = std::ptr::null_mut();
            let mut h_msg: *mut c_void = std::ptr::null_mut();

            let ok = crypt_query_object(
                CERT_QUERY_OBJECT_FILE,
                wide_path.as_ptr() as *const c_void,
                CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
                CERT_QUERY_FORMAT_FLAG_BINARY,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut h_store,
                &mut h_msg,
                std::ptr::null_mut(),
            );

            if ok == 0 {
                return None;
            }

            let mut best_leaf: Option<String> = None;
            let mut fallback: Option<String> = None;

            if !h_store.is_null() {
                let mut cert: *const c_void = std::ptr::null();
                let mut name_buf = [0u16; 256];
                loop {
                    cert = cert_enum(h_store, cert);
                    if cert.is_null() {
                        break;
                    }
                    let chars = cert_get_name(
                        cert,
                        CERT_NAME_SIMPLE_DISPLAY_TYPE,
                        0,
                        std::ptr::null(),
                        name_buf.as_mut_ptr(),
                        name_buf.len() as u32,
                    );
                    if chars > 1 {
                        let len = (chars as usize).saturating_sub(1).min(name_buf.len());
                        let name = String::from_utf16_lossy(&name_buf[..len]);
                        let lower = name.to_ascii_lowercase();
                        let is_ca_or_tsa = lower.contains("root")
                            || lower.contains("authority")
                            || lower.contains("timestamp")
                            || lower.contains("pca");

                        if !is_ca_or_tsa && best_leaf.is_none() {
                            best_leaf = Some(name);
                        } else if fallback.is_none() {
                            fallback = Some(name);
                        }
                    }
                }
                cert_close_store(h_store, 0);
            }

            if !h_msg.is_null() {
                crypt_msg_close(h_msg);
            }

            best_leaf.or(fallback)
        })();

        FreeLibrary(h_crypt32);
        result
    }
}

pub fn check_authenticode(path: &Path) -> AuthenticodeStatus {
    if !is_pe_extension(path) {
        return AuthenticodeStatus::NotExecutable;
    }

    #[cfg(windows)]
    {
        win_authenticode::verify_file(path)
    }

    #[cfg(not(windows))]
    {
        let _ = path;
        AuthenticodeStatus::Unsigned
    }
}

// ============================================================================
// Windows AMSI Buffer Scan (Dynamic amsi.dll)
// ============================================================================

#[cfg(windows)]
mod win_amsi {
    use super::*;
    use core::ffi::c_void;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

    const AMSI_RESULT_DETECTED: u32 = 32768;

    type AmsiInitializeFn = unsafe extern "system" fn(
        app_name: *const u16,
        amsi_context: *mut *mut c_void,
    ) -> i32;
    type AmsiOpenSessionFn = unsafe extern "system" fn(
        amsi_context: *mut c_void,
        amsi_session: *mut *mut c_void,
    ) -> i32;
    type AmsiScanBufferFn = unsafe extern "system" fn(
        amsi_context: *mut c_void,
        buffer: *const c_void,
        length: u32,
        content_name: *const u16,
        amsi_session: *mut c_void,
        result: *mut u32,
    ) -> i32;
    type AmsiCloseSessionFn =
        unsafe extern "system" fn(amsi_context: *mut c_void, amsi_session: *mut c_void);
    type AmsiUninitializeFn = unsafe extern "system" fn(amsi_context: *mut c_void);

    pub fn scan_buffer(sample_name: &str, data: &[u8]) -> bool {
        if data.is_empty() {
            return false;
        }

        let scan_len = data.len().min(MAX_ANALYZE_BYTES) as u32;
        let app_name = to_wide_str("GG-OPT-Shield");
        let content_name = to_wide_str(sample_name);

        unsafe {
            let h_amsi = LoadLibraryA(b"amsi.dll\0".as_ptr());
            if h_amsi.is_null() {
                return false;
            }

            let detected = (|| {
                let Some(p_init) = GetProcAddress(h_amsi, b"AmsiInitialize\0".as_ptr()) else {
                    return false;
                };
                let Some(p_open) = GetProcAddress(h_amsi, b"AmsiOpenSession\0".as_ptr()) else {
                    return false;
                };
                let Some(p_scan) = GetProcAddress(h_amsi, b"AmsiScanBuffer\0".as_ptr()) else {
                    return false;
                };
                let Some(p_close) = GetProcAddress(h_amsi, b"AmsiCloseSession\0".as_ptr()) else {
                    return false;
                };
                let Some(p_uninit) = GetProcAddress(h_amsi, b"AmsiUninitialize\0".as_ptr()) else {
                    return false;
                };

                let amsi_initialize: AmsiInitializeFn = std::mem::transmute(p_init);
                let amsi_open_session: AmsiOpenSessionFn = std::mem::transmute(p_open);
                let amsi_scan_buffer: AmsiScanBufferFn = std::mem::transmute(p_scan);
                let amsi_close_session: AmsiCloseSessionFn = std::mem::transmute(p_close);
                let amsi_uninitialize: AmsiUninitializeFn = std::mem::transmute(p_uninit);

                let mut ctx: *mut c_void = std::ptr::null_mut();
                if amsi_initialize(app_name.as_ptr(), &mut ctx) < 0 || ctx.is_null() {
                    return false;
                }

                let mut session: *mut c_void = std::ptr::null_mut();
                let session_ok = amsi_open_session(ctx, &mut session) >= 0 && !session.is_null();

                let mut result: u32 = 0;
                let hr = amsi_scan_buffer(
                    ctx,
                    data.as_ptr() as *const c_void,
                    scan_len,
                    content_name.as_ptr(),
                    if session_ok {
                        session
                    } else {
                        std::ptr::null_mut()
                    },
                    &mut result,
                );

                if session_ok {
                    amsi_close_session(ctx, session);
                }
                amsi_uninitialize(ctx);

                hr >= 0 && result >= AMSI_RESULT_DETECTED
            })();

            FreeLibrary(h_amsi);
            detected
        }
    }
}

pub fn check_amsi_buffer(sample_name: &str, data: &[u8]) -> bool {
    #[cfg(windows)]
    {
        win_amsi::scan_buffer(sample_name, data)
    }

    #[cfg(not(windows))]
    {
        let _ = (sample_name, data);
        false
    }
}

// ============================================================================
// YARA-Lite + Script/Heuristic Rules + Scorer
// ============================================================================

fn contains_eicar(data: &[u8]) -> bool {
    let total = EICAR_PART_A.len() + EICAR_PART_B.len();
    if data.len() < total {
        return false;
    }
    let limit = data.len() - total;
    let first = EICAR_PART_A[0];
    let mut i = 0;
    while i <= limit {
        if data[i] == first
            && data[i..].starts_with(EICAR_PART_A)
            && data[i + EICAR_PART_A.len()..].starts_with(EICAR_PART_B)
        {
            return true;
        }
        i += 1;
    }
    false
}

fn is_script_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "bat" | "cmd" | "ps1" | "psm1" | "psd1" | "vbs" | "vbe" | "js" | "jse" | "hta" | "wsf" | "wsh"
    )
}

fn is_ps1_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ps1" | "psm1" | "psd1"))
}

fn has_double_extension_camouflage(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    let exec_exts = [".exe", ".scr", ".bat", ".cmd", ".vbs", ".js", ".hta", ".com", ".pif"];
    let doc_exts = [
        ".pdf", ".jpg", ".jpeg", ".png", ".gif", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx",
        ".txt", ".mp3", ".mp4", ".avi", ".zip", ".rar",
    ];

    for exec_ext in exec_exts {
        if let Some(stem) = lower.strip_suffix(exec_ext) {
            if doc_exts.iter().any(|doc| stem.ends_with(doc)) {
                return true;
            }
        }
    }
    false
}

fn is_suspicious_folder(path: &Path) -> bool {
    let normalized = path.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    normalized.contains("\\temp\\")
        || normalized.contains("\\appdata\\local\\temp\\")
        || normalized.contains("\\startup\\")
        || normalized.contains("\\users\\public\\")
}

fn fnv1a_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn is_scannable_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe"
            | "dll"
            | "sys"
            | "scr"
            | "ocx"
            | "cpl"
            | "drv"
            | "msi"
            | "msp"
            | "bat"
            | "cmd"
            | "ps1"
            | "psm1"
            | "psd1"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "wsh"
            | "hta"
            | "lnk"
            | "pif"
            | "com"
            | "jar"
            | "reg"
            | "inf"
            | "docm"
            | "xlsm"
            | "pptm"
    )
}

pub fn current_timestamp_str() -> String {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        if st.wYear >= 2020 {
            return format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
            );
        }
    }

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil_from_days algorithm (UTC fallback).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}:{second:02}")
}

pub fn analyze_buffer(
    path: &Path,
    data: &[u8],
    total_size_bytes: u64,
    sha256: String,
    authenticode: AuthenticodeStatus,
    amsi_flagged: bool,
) -> ThreatFinding {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("desconhecido")
        .to_string();
    let sha_prefix = &sha256[..sha256.len().min(12)];
    let finding_id = format!("{sha_prefix}-{:08x}", fnv1a_hash(&path.to_string_lossy()));
    let detected_at = current_timestamp_str();

    let pe = inspect_pe(data);
    let max_entropy = if pe.is_pe && pe.max_entropy > 0.0 {
        pe.max_entropy
    } else {
        shannon_entropy(&data[..data.len().min(MAX_PE_SCAN_BYTES)])
    };

    // Immediate EICAR test signature rule.
    if contains_eicar(data) {
        return ThreatFinding {
            id: finding_id,
            path: path.to_path_buf(),
            file_name,
            sha256,
            size_bytes: total_size_bytes,
            score: 100,
            severity: ThreatSeverity::Critical,
            threat_name: "EICAR-Test-File (Validação Antivírus)".to_string(),
            reasons: vec!["Assinatura oficial EICAR detectada".to_string()],
            authenticode,
            max_entropy,
            amsi_flagged,
            cloud_verdict: None,
            detected_at,
        };
    }

    let mut score: i32 = 0;
    let mut reasons: Vec<String> = Vec::new();
    let mut matched_ransomware = false;
    let mut matched_injector = false;
    let mut matched_stealer = false;
    let mut matched_dropper = false;
    let mut matched_packer = false;
    let mut matched_double_ext = false;

    let scan_slice = &data[..data.len().min(MAX_PE_SCAN_BYTES)];
    let inspect_strings = is_script_extension(path) || pe.is_pe;

    if inspect_strings {
        // 1. Ransomware indicators (+55)
        let ransom_patterns: &[(&[u8], &[u8], &str)] = &[
            (b"vssadmin ", b"delete shadows", "exclusão de shadow copies"),
            (b"wbadmin ", b"delete catalog", "exclusão de catálogo de backup"),
            (
                b"bcdedit /set ",
                b"{default} recoveryenabled no",
                "desativação de recuperação do boot",
            ),
        ];
        let mut ransom_hits = Vec::new();
        for &(pat_a, pat_b, label) in ransom_patterns {
            if contains_split_ci(scan_slice, pat_a, pat_b) {
                ransom_hits.push(label);
            }
        }
        if !ransom_hits.is_empty() {
            matched_ransomware = true;
            score += 55 + ((ransom_hits.len().saturating_sub(1)) as i32 * 15);
            reasons.push(format!(
                "Indicadores de Ransomware (exclusão de shadow/backup): {}",
                ransom_hits.join(", ")
            ));
        }

        // 2. PowerShell Dropper/Loader (+35 per match category)
        let has_ps_context =
            is_ps1_extension(path) || contains_split_ci(scan_slice, b"power", b"shell");
        if has_ps_context {
            if contains_ascii_ci(scan_slice, b"-enc ")
                || contains_ascii_ci(scan_slice, b"-enc\t")
                || contains_split_ci(scan_slice, b"-encoded", b"command ")
                || contains_split_ci(scan_slice, b"-w ", b"hidden")
            {
                matched_dropper = true;
                score += 35;
                reasons.push("PowerShell ofuscado / janela oculta (-enc / -w hidden)".to_string());
            }
            if contains_split_ci(scan_slice, b"frombase64", b"string")
                || contains_split_ci(scan_slice, b"download", b"string")
            {
                matched_dropper = true;
                score += 35;
                reasons.push(
                    "Loader PowerShell (FromBase64String / DownloadString)".to_string(),
                );
            }
            if contains_ascii_ci(scan_slice, b"iex(")
                || contains_split_ci(scan_slice, b"invoke-", b"expression")
            {
                matched_dropper = true;
                score += 35;
                reasons.push("Execução dinâmica PowerShell (IEX / Invoke-Expression)".to_string());
            }
        }

        // 3. InfoStealer indicators (+45)
        if contains_split_ci(scan_slice, b"discord.com/", b"api/webhooks/")
            || contains_split_ci(scan_slice, b"discordapp.com/", b"api/webhooks/")
        {
            matched_stealer = true;
            score += 45;
            reasons.push("Exfiltração via Discord Webhook detectada".to_string());
        }

        let has_browser_creds = contains_split_ci(scan_slice, b"logins", b".json")
            || (contains_split_ci(scan_slice, b"login ", b"data")
                && contains_split_ci(scan_slice, b"local ", b"state"));
        if has_browser_creds {
            matched_stealer = true;
            score += 45;
            reasons.push(
                "Referência a bancos de credenciais de navegador (Login Data / logins.json)"
                    .to_string(),
            );
        }

        let wallet_hits = [
            (b"wallet".as_slice(), b".dat".as_slice()),
            (b"meta".as_slice(), b"mask".as_slice()),
            (b"elec".as_slice(), b"trum".as_slice()),
            (b"exo".as_slice(), b"dus".as_slice()),
            (b"atomic".as_slice(), b"wallet".as_slice()),
        ]
        .iter()
        .filter(|&&(a, b)| contains_split_ci(scan_slice, a, b))
        .count();
        if wallet_hits >= 2 {
            matched_stealer = true;
            score += 45;
            reasons.push("Múltiplos alvos de carteiras cripto (InfoStealer)".to_string());
        }
    }

    // 4. Double extension camouflage (+35)
    if has_double_extension_camouflage(&file_name) {
        matched_double_ext = true;
        score += 35;
        reasons.push(format!("Camuflagem por extensão dupla: {file_name}"));
    }

    // 5. Untrusted PE heuristics (packer/crypter + injection APIs)
    if pe.is_pe && !authenticode.is_trusted() {
        if max_entropy > 7.2 && is_suspicious_folder(path) {
            matched_packer = true;
            score += 30;
            reasons.push(format!(
                "PE não assinado com alta entropia ({max_entropy:.2}) em pasta suspeita"
            ));
        }

        let packed_sections: Vec<&str> = pe
            .section_names
            .iter()
            .filter(|sec| {
                let lower = sec.to_ascii_lowercase();
                PACKER_SECTION_NAMES.iter().any(|p| lower == *p)
            })
            .map(|s| s.as_str())
            .collect();
        if !packed_sections.is_empty() {
            matched_packer = true;
            score += 25;
            reasons.push(format!(
                "Seções de empacotador/protetor detectadas: {}",
                packed_sections.join(", ")
            ));
        }

        let has_api = |name: &str| pe.suspicious_imports.iter().any(|s| s == name);
        if has_api("VirtualAllocEx")
            && has_api("WriteProcessMemory")
            && (has_api("CreateRemoteThread") || has_api("QueueUserAPC"))
        {
            matched_injector = true;
            score += 40;
            reasons.push(
                "Combo de injeção de processo sem assinatura (VirtualAllocEx + WriteProcessMemory + Thread/APC)"
                    .to_string(),
            );
        } else if has_api("NtUnmapViewOfSection") && has_api("WriteProcessMemory") {
            matched_injector = true;
            score += 35;
            reasons.push(
                "Indicador de Process Hollowing (NtUnmapViewOfSection + WriteProcessMemory)"
                    .to_string(),
            );
        }
    }

    if matches!(authenticode, AuthenticodeStatus::InvalidOrTampered) {
        score += 30;
        reasons.push("Assinatura Authenticode inválida ou adulterada".to_string());
    }

    if amsi_flagged {
        score += 60;
        reasons.push("Sinalizado pelo Windows AMSI".to_string());
    }

    // Trust bonus (-40) for validly signed binaries without EICAR/AMSI/Ransomware hits.
    if authenticode.is_trusted() && !amsi_flagged && !matched_ransomware {
        score = (score - 40).max(0);
    }

    let final_score = score.clamp(0, 100) as u8;
    let severity = if final_score >= 70 {
        ThreatSeverity::Critical
    } else if final_score >= 30 {
        ThreatSeverity::Suspicious
    } else {
        ThreatSeverity::Clean
    };

    let threat_name = if severity == ThreatSeverity::Clean {
        "Limpo".to_string()
    } else if matched_ransomware {
        "Trojan.Ransomware.Behavior".to_string()
    } else if amsi_flagged {
        "Win32.AMSI.Detected".to_string()
    } else if matched_injector {
        "Trojan.ProcessInjector".to_string()
    } else if matched_stealer {
        "Trojan.InfoStealer".to_string()
    } else if matched_dropper {
        "Trojan.PowerShell.Dropper".to_string()
    } else if matched_packer {
        "Heuristic.Packed.Crypter".to_string()
    } else if matched_double_ext {
        "Heuristic.Camouflage.DoubleExt".to_string()
    } else {
        "Heuristic.Suspicious".to_string()
    };

    ThreatFinding {
        id: finding_id,
        path: path.to_path_buf(),
        file_name,
        sha256,
        size_bytes: total_size_bytes,
        score: final_score,
        severity,
        threat_name,
        reasons,
        authenticode,
        max_entropy,
        amsi_flagged,
        cloud_verdict: None,
        detected_at,
    }
}

pub fn analyze_file(path: &Path) -> Option<ThreatFinding> {
    let file = File::open(path).ok()?;
    let size_bytes = file.metadata().ok()?.len();
    if size_bytes == 0 {
        return None;
    }

    let mut buf = Vec::with_capacity((size_bytes as usize).min(MAX_ANALYZE_BYTES));
    file.take(MAX_ANALYZE_BYTES as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.is_empty() {
        return None;
    }

    let sha256 = if size_bytes <= MAX_ANALYZE_BYTES as u64 {
        sha256_bytes(&buf)
    } else {
        sha256_file(path).ok()?
    };

    let authenticode = check_authenticode(path);

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("sample");
    let run_amsi = is_script_extension(path)
        || (is_pe_extension(path) && !authenticode.is_trusted())
        || buf.len() <= 256 * 1024;
    let amsi_flagged = if run_amsi {
        check_amsi_buffer(file_name, &buf)
    } else {
        false
    };

    Some(analyze_buffer(
        path,
        &buf,
        size_bytes,
        sha256,
        authenticode,
        amsi_flagged,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_test_path(file_name: &str) -> PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "gg_opt_shield_test_{}_{}_{}",
            std::process::id(),
            id,
            file_name
        ))
    }

    #[test]
    fn sha256_matches_nist_abc_vector() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn shannon_entropy_distinguishes_uniform_vs_random() {
        let uniform = vec![0x41u8; 4096];
        let mut pseudo_random = Vec::with_capacity(4096);
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..4096 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            pseudo_random.push((state & 0xFF) as u8);
        }

        let ent_uniform = shannon_entropy(&uniform);
        let ent_random = shannon_entropy(&pseudo_random);

        assert!(ent_uniform < 0.01, "expected ~0 entropy, got {ent_uniform}");
        assert!(
            ent_random > 7.5,
            "expected high entropy (>7.5), got {ent_random}"
        );
    }

    #[test]
    fn eicar_signature_scores_100_critical() {
        let mut eicar = Vec::with_capacity(EICAR_PART_A.len() + EICAR_PART_B.len());
        eicar.extend_from_slice(EICAR_PART_A);
        eicar.extend_from_slice(EICAR_PART_B);

        let sha = sha256_bytes(&eicar);
        let path = PathBuf::from(r"C:\Users\Public\eicar_test.com");
        let finding = analyze_buffer(
            &path,
            &eicar,
            eicar.len() as u64,
            sha,
            AuthenticodeStatus::Unsigned,
            false,
        );

        assert_eq!(finding.score, 100);
        assert_eq!(finding.severity, ThreatSeverity::Critical);
        assert_eq!(finding.threat_name, "EICAR-Test-File (Validação Antivírus)");
    }

    #[test]
    fn obfuscated_powershell_dropper_flagged() {
        let path = temp_test_path("dropper.ps1");
        let script = b"powershell -w hidden -enc ZQBjAGgAbwAgADEA\n$x=[System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('YQBiAGMA'));IEX($x)\n";
        std::fs::write(&path, script).expect("write test ps1");

        let finding = analyze_file(&path).expect("analyze ps1");
        let _ = std::fs::remove_file(&path);

        assert!(
            finding.score >= 70,
            "expected score >= 70 for obfuscated PS dropper, got {}",
            finding.score
        );
        assert_eq!(finding.severity, ThreatSeverity::Critical);
        assert!(!finding.reasons.is_empty());
    }

    #[test]
    fn clean_text_file_scores_zero() {
        let path = temp_test_path("readme.txt");
        let content = b"GG-OPT Shield configuration notes.\r\nAll systems normal.\r\n";
        std::fs::write(&path, content).expect("write clean txt");

        let finding = analyze_file(&path).expect("analyze clean txt");
        let _ = std::fs::remove_file(&path);

        assert_eq!(finding.score, 0);
        assert_eq!(finding.severity, ThreatSeverity::Clean);
        assert_eq!(finding.authenticode, AuthenticodeStatus::NotExecutable);
    }
}
