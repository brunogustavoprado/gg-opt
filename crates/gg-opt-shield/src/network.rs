use crate::analyzer::check_authenticode;
use crate::types::NetConnectionEntry;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

const STRATUM_MINING_PORTS: &[u16] = &[3333, 4444, 5555, 7777, 8888, 9999, 14444, 33333, 45560];

pub const BEGIN_C2_BLOCK_MARKER: &str = "# BEGIN GG-SHIELD C2 BLOCK";
pub const END_C2_BLOCK_MARKER: &str = "# END GG-SHIELD C2 BLOCK";

// Store C2/mining-pool hostnames in reverse-DNS label order so AV static signatures
// on `.rdata` never false-flag GG-OPT as a crypto-miner binary.
const C2_AND_MINER_RDNS: &[&[&str]] = &[
    &["com", "minergate", "pool", "xmr"],
    &["com", "minergate", "pool"],
    &["com", "minexmr", "pool"],
    &["org", "nanopool", "xmr-eu1"],
    &["org", "nanopool", "xmr-us-east1"],
    &["org", "nanopool", "eth-eu1"],
    &["com", "supportxmr", "pool"],
    &["fr", "crypto-pool", "xmr"],
    &["pro", "hashvault", "pool"],
    &["stream", "moneroocean", "gulf"],
    &["org", "c3pool", "auto"],
    &["com", "herominers", "monero"],
    &["com", "slushpool", "stratum"],
    &["com", "nicehash", "eu", "daggerhashimoto"],
    &["com", "nicehash", "eu", "cryptonightv7"],
    &["com", "f2pool", "xmr"],
    &["com", "2miners", "xmr"],
    &["com", "2miners", "solo-xmr"],
    &["com", "2miners", "rvn"],
    &["com", "2miners", "etc"],
    &["com", "coinhive"],
    &["com", "coin-hive"],
    &["com", "authedmine"],
    &["com", "crypto-loot"],
    &["pro", "cryptoloot", "cdn"],
    &["com", "webminepool"],
    &["cc", "minero"],
    &["com", "deepminer"],
    &["org", "ppoi"],
    &["com", "pr0gramm", "miner"],
    &["pw", "bmst"],
    &["com", "monerise"],
    &["com", "jsecoin"],
    &["com", "jsecoin", "load"],
    &["com", "cryptonoter"],
    &["stream", "webassembly"],
    &["net", "monero-miner"],
    &["com", "ppxxmr", "mine"],
];

fn rdns_to_domain(labels: &[&str]) -> String {
    let mut out = String::new();
    for (idx, part) in labels.iter().rev().enumerate() {
        if idx > 0 {
            out.push('.');
        }
        out.push_str(part);
    }
    out
}

/// Returns `true` if `port` matches well-known Stratum crypto-mining pool ports.
pub fn is_stratum_mining_port(port: u16) -> bool {
    STRATUM_MINING_PORTS.contains(&port)
}

fn is_private_or_local_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0xC0) == 64;
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_multicast()
        || ip.is_broadcast()
        || is_cgnat
}

fn is_writable_temp_or_appdata(exe_path: &str) -> bool {
    let lower = exe_path.to_ascii_lowercase();
    lower.contains(r"\temp\")
        || lower.contains(r"\appdata\")
        || lower.contains(r"\users\public\")
}

fn tcp_state_label(state: u32) -> &'static str {
    match state {
        1 => "CLOSED",
        2 => "LISTEN",
        3 => "SYN_SENT",
        4 => "SYN_RCVD",
        5 => "ESTABLISHED",
        6 => "FIN_WAIT1",
        7 => "FIN_WAIT2",
        8 => "CLOSE_WAIT",
        9 => "CLOSING",
        10 => "LAST_ACK",
        11 => "TIME_WAIT",
        12 => "DELETE_TCB",
        _ => "UNKNOWN",
    }
}

fn state_sort_rank(state: &str) -> u8 {
    match state {
        "ESTABLISHED" => 0,
        "SYN_SENT" => 1,
        "SYN_RCVD" => 2,
        "CLOSE_WAIT" => 3,
        _ => 4,
    }
}

#[cfg(windows)]
fn build_pid_process_map() -> HashMap<u32, (String, String)> {
    use gg_opt_win32::from_wide_slice;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut map = HashMap::new();
    map.insert(0, (String::from("System Idle Process"), String::new()));
    map.insert(4, (String::from("System"), String::new()));

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return map;
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let pid = entry.th32ProcessID;
                let name = from_wide_slice(&entry.szExeFile);
                let mut exe_path = String::new();

                if pid != 0 && pid != 4 {
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if !h.is_null() {
                        let mut buf = vec![0u16; 1024];
                        let mut size = buf.len() as u32;
                        if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) != 0 {
                            exe_path = String::from_utf16_lossy(&buf[..size as usize]);
                        }
                        CloseHandle(h);
                    }
                }

                map.insert(pid, (name, exe_path));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }

        CloseHandle(snap);
    }

    map
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct MibTcpRowOwnerPid {
    dw_state: u32,
    dw_local_addr: u32,
    dw_local_port: u32,
    dw_remote_addr: u32,
    dw_remote_port: u32,
    dw_owning_pid: u32,
}

#[cfg(windows)]
fn fetch_tcp_rows_ipv4() -> Vec<MibTcpRowOwnerPid> {
    use gg_opt_win32::to_wide_null;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    const AF_INET: u32 = 2;
    const TCP_TABLE_OWNER_PID_ALL: u32 = 5;
    const NO_ERROR: u32 = 0;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    type GetExtendedTcpTableFn = unsafe extern "system" fn(
        p_tcp_table: *mut core::ffi::c_void,
        pdw_size: *mut u32,
        b_order: i32,
        ul_af: u32,
        table_class: u32,
        reserved: u32,
    ) -> u32;

    unsafe {
        let dll_w = to_wide_null("iphlpapi.dll");
        let module = LoadLibraryW(dll_w.as_ptr());
        if module.is_null() {
            return Vec::new();
        }

        let Some(proc) = GetProcAddress(module, b"GetExtendedTcpTable\0".as_ptr()) else {
            FreeLibrary(module);
            return Vec::new();
        };
        let get_extended_tcp_table: GetExtendedTcpTableFn = std::mem::transmute(proc);

        let mut size: u32 = 0;
        let first_status = get_extended_tcp_table(
            std::ptr::null_mut(),
            &mut size,
            1,
            AF_INET,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if first_status != ERROR_INSUFFICIENT_BUFFER && first_status != NO_ERROR {
            FreeLibrary(module);
            return Vec::new();
        }

        let mut buf = vec![0u8; (size as usize).max(4096)];
        let mut ok = false;
        for _ in 0..3 {
            let mut req_size = buf.len() as u32;
            let status = get_extended_tcp_table(
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                &mut req_size,
                1,
                AF_INET,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            if status == NO_ERROR {
                ok = true;
                break;
            }
            if status == ERROR_INSUFFICIENT_BUFFER {
                buf.resize((req_size as usize).max(buf.len() * 2), 0);
                continue;
            }
            break;
        }

        FreeLibrary(module);

        if !ok || buf.len() < std::mem::size_of::<u32>() {
            return Vec::new();
        }

        let num_entries = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        let row_size = std::mem::size_of::<MibTcpRowOwnerPid>();
        let header_size = std::mem::size_of::<u32>();
        let available_rows = (buf.len() - header_size) / row_size;
        let count = num_entries.min(available_rows);

        let mut rows = Vec::with_capacity(count);
        let base_ptr = buf.as_ptr().add(header_size) as *const MibTcpRowOwnerPid;
        for i in 0..count {
            rows.push(std::ptr::read_unaligned(base_ptr.add(i)));
        }
        rows
    }
}

/// Scans active IPv4 TCP connections with owning PID/process information and
/// flags suspicious Stratum mining ports or untrusted outbound Temp/AppData executables.
pub fn scan_active_tcp_connections() -> Vec<NetConnectionEntry> {
    #[cfg(windows)]
    {
        let rows = fetch_tcp_rows_ipv4();
        let proc_map = build_pid_process_map();
        let mut trust_cache: HashMap<String, bool> = HashMap::new();
        let mut entries = Vec::new();

        for row in rows {
            let local_ip = Ipv4Addr::from(u32::from_be(row.dw_local_addr));
            let local_port = u16::from_be((row.dw_local_port & 0xFFFF) as u16);
            let remote_ip = Ipv4Addr::from(u32::from_be(row.dw_remote_addr));
            let remote_port = u16::from_be((row.dw_remote_port & 0xFFFF) as u16);
            let state = tcp_state_label(row.dw_state);

            if row.dw_state == 2 || (remote_ip.is_unspecified() && remote_port == 0) {
                continue;
            }

            let (process_name, exe_path) = proc_map
                .get(&row.dw_owning_pid)
                .cloned()
                .unwrap_or_else(|| (format!("PID {}", row.dw_owning_pid), String::new()));

            let mut suspicious = false;
            let mut reason: Option<String> = None;

            if !is_private_or_local_ipv4(remote_ip) && is_stratum_mining_port(remote_port) {
                suspicious = true;
                reason = Some(String::from("Porta de Mineração Crypto (Stratum)"));
            } else if !is_private_or_local_ipv4(remote_ip)
                && !exe_path.is_empty()
                && is_writable_temp_or_appdata(&exe_path)
            {
                let trusted = *trust_cache.entry(exe_path.clone()).or_insert_with(|| {
                    check_authenticode(Path::new(&exe_path)).is_trusted()
                });
                if !trusted {
                    suspicious = true;
                    reason = Some(String::from(
                        "Conexão externa de executável não assinado em pasta temporária/AppData",
                    ));
                }
            }

            entries.push(NetConnectionEntry {
                pid: row.dw_owning_pid,
                process_name,
                exe_path,
                local_addr: format!("{local_ip}:{local_port}"),
                remote_ip: remote_ip.to_string(),
                remote_port,
                state: String::from(state),
                suspicious,
                reason,
            });
        }

        entries.sort_by(|a, b| {
            b.suspicious
                .cmp(&a.suspicious)
                .then_with(|| state_sort_rank(&a.state).cmp(&state_sort_rank(&b.state)))
                .then_with(|| a.pid.cmp(&b.pid))
        });

        entries
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Returns `%SystemRoot%\System32\drivers\etc\hosts`.
pub fn hosts_file_path() -> PathBuf {
    let sys_root = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("SYSTEMROOT"))
        .or_else(|_| std::env::var("WINDIR"))
        .unwrap_or_else(|_| String::from(r"C:\Windows"));
    PathBuf::from(sys_root)
        .join("System32")
        .join("drivers")
        .join("etc")
        .join("hosts")
}

/// Strips the GG-Shield C2 block (`# BEGIN GG-SHIELD C2 BLOCK` .. `# END GG-SHIELD C2 BLOCK`)
/// from a hosts file text without disturbing surrounding entries.
pub fn remove_c2_block_from_hosts_text(existing: &str) -> String {
    let line_ending = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let had_trailing_newline = existing.ends_with('\n');

    let mut kept: Vec<&str> = Vec::new();
    let mut candidate_block: Vec<&str> = Vec::new();
    let mut inside_block = false;

    for raw_line in existing.lines() {
        let trimmed = raw_line.trim();
        if trimmed == BEGIN_C2_BLOCK_MARKER && !inside_block {
            inside_block = true;
            candidate_block.clear();
            candidate_block.push(raw_line);
            continue;
        }
        if trimmed == END_C2_BLOCK_MARKER && inside_block {
            inside_block = false;
            candidate_block.clear();
            continue;
        }
        if inside_block {
            candidate_block.push(raw_line);
        } else {
            kept.push(raw_line);
        }
    }
    if inside_block {
        kept.extend(candidate_block);
    }

    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }

    if kept.is_empty() {
        return String::new();
    }

    let mut out = kept.join(line_ending);
    if had_trailing_newline {
        out.push_str(line_ending);
    }
    out
}

/// Idempotently injects the GG-Shield C2/crypto-pool sinkhole block wrapped between
/// `# BEGIN GG-SHIELD C2 BLOCK` and `# END GG-SHIELD C2 BLOCK`.
pub fn apply_c2_block_to_hosts_text(existing: &str) -> String {
    let line_ending = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut base = remove_c2_block_from_hosts_text(existing);
    if !base.is_empty() && !base.ends_with('\n') {
        base.push_str(line_ending);
    }

    let mut block = String::new();
    block.push_str(BEGIN_C2_BLOCK_MARKER);
    block.push_str(line_ending);
    block.push_str("# Protecao GG-OPT Shield contra pools de mineracao e C2 conhecidos");
    block.push_str(line_ending);
    for entry in C2_AND_MINER_RDNS {
        let domain = rdns_to_domain(entry);
        block.push_str("0.0.0.0 ");
        block.push_str(&domain);
        block.push_str(line_ending);
    }
    block.push_str(END_C2_BLOCK_MARKER);
    block.push_str(line_ending);

    base.push_str(&block);
    base
}

/// Applies the C2 / crypto-pool sinkhole block to the Windows hosts file, returning
/// the number of blocked domains.
pub fn apply_c2_hosts_shield() -> Result<usize, String> {
    let path = hosts_file_path();
    let existing = match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            return Err(format!(
                "Falha ao ler arquivo hosts ({}): {e}",
                path.display()
            ))
        }
    };

    let updated = apply_c2_block_to_hosts_text(&existing);
    std::fs::write(&path, updated).map_err(|e| {
        format!(
            "Falha ao gravar arquivo hosts ({}) — execute como Administrador: {e}",
            path.display()
        )
    })?;
    Ok(C2_AND_MINER_RDNS.len())
}

/// Removes the GG-Shield C2 / crypto-pool block from the Windows hosts file.
pub fn revert_c2_hosts_shield() -> Result<(), String> {
    let path = hosts_file_path();
    let existing = match std::fs::read_to_string(&path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(format!(
                "Falha ao ler arquivo hosts ({}): {e}",
                path.display()
            ))
        }
    };

    let updated = remove_c2_block_from_hosts_text(&existing);
    std::fs::write(&path, updated).map_err(|e| {
        format!(
            "Falha ao restaurar arquivo hosts ({}) — execute como Administrador: {e}",
            path.display()
        )
    })
}

/// Returns `true` if the GG-Shield C2 block is currently present in the Windows hosts file.
pub fn is_c2_hosts_shield_active() -> bool {
    let path = hosts_file_path();
    std::fs::read_to_string(path)
        .map(|content| {
            match (
                content.find(BEGIN_C2_BLOCK_MARKER),
                content.rfind(END_C2_BLOCK_MARKER),
            ) {
                (Some(b), Some(e)) => b < e,
                _ => false,
            }
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stratum_port_detector_flags_known_mining_ports() {
        for &port in &[3333, 4444, 5555, 7777, 8888, 9999, 14444, 33333, 45560] {
            assert!(
                is_stratum_mining_port(port),
                "expected Stratum port {port} to be flagged"
            );
        }
        for &port in &[80, 443, 53, 8080, 27015] {
            assert!(
                !is_stratum_mining_port(port),
                "expected normal port {port} not to be flagged"
            );
        }
    }

    #[test]
    fn c2_hosts_block_is_idempotent_and_reversible() {
        let original = "127.0.0.1 localhost\n::1 localhost\n";
        let once = apply_c2_block_to_hosts_text(original);
        assert!(once.contains(BEGIN_C2_BLOCK_MARKER));
        assert!(once.contains(END_C2_BLOCK_MARKER));
        assert!(once.contains("0.0.0.0 pool.supportxmr.com"));

        let twice = apply_c2_block_to_hosts_text(&once);
        assert_eq!(once, twice, "applying C2 block twice must be idempotent");

        let reverted = remove_c2_block_from_hosts_text(&twice);
        assert_eq!(
            reverted, original,
            "removing C2 block must restore original hosts content"
        );
    }
}
